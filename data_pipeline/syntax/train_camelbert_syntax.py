"""Train and export CAMeLBERT-Mix + Biaffine Arabic Dependency Parser to int8 ONNX.

Backbone: `CAMeL-Lab/bert-base-arabic-camelbert-mix` (MIT license, 109M params).
Training corpora (100% open & commercial-friendly, excluding CC-BY-NC PADT):
  - Extended Quranic Treebank (MIT / CC BY 4.0 / GPL): vowelled + plain verses,
    excluding held-out chapters {3, 12, 19, 26, 36, 40, 55, 67, 78}.
  - UD_Arabic-PUD (CC BY-SA 3.0): deterministic 80/20 split, 4x oversampled for MSA prose.

Exports:
  - dist/models/camelbert-syntax/camelbert_syntax_int8.onnx  (~110 MB int8 ONNX)
  - dist/models/camelbert-syntax/vocab.txt                   (30,000 WordPiece tokens)
  - dist/models/camelbert-syntax/labels.json                 (traditional Arabic irab:* labels)
  - data_pipeline/syntax/models/ar/camelbert_syntax_meta.json (committed metadata + SHA-256)

Usage:
    data_pipeline/.venv/bin/python -m data_pipeline.syntax.train_camelbert_syntax
"""

from __future__ import annotations

import hashlib
import json
import random
import re
import time
from pathlib import Path

import numpy as np
import onnxruntime as ort
import torch
import torch.nn as nn
from huggingface_hub import hf_hub_download
from onnxruntime.quantization import QuantType, quantize_dynamic
from transformers import AutoModel, AutoTokenizer

from data_pipeline.syntax import quranic, train_ar, treebank
from data_pipeline.syntax.conllu import ConlluSentence
from data_pipeline.vocalize import corpus as voc_corpus

BASE_MODEL = "CAMeL-Lab/bert-base-arabic-camelbert-mix"
ROOT = Path(__file__).resolve().parent.parent.parent
OUT_DIR = ROOT / "dist" / "models" / "camelbert-syntax"
META_PATH = ROOT / "data_pipeline" / "syntax" / "models" / "ar" / "camelbert_syntax_meta.json"
PUD_PATH = ROOT / "data_pipeline" / ".cache" / "ar" / "ar_pud-ud-test.conllu"
TASHKEELA_DIR = ROOT / "data_pipeline" / ".cache" / "ar" / "tashkeela-fadel"

SEED = 42
EPOCHS = 3
BATCH_SIZE = 24
LR_ENCODER = 3e-5
LR_HEAD = 1e-3
MAX_SUBWORDS = 256
MAX_WORDS = 96
MAX_TASHKEELA_TRAIN = 18000
MAX_TASHKEELA_VAL = 1500

DIACRITICS_RE = re.compile(r"[\u0610-\u061A\u064B-\u065F\u0670\u06D6-\u06ED\u0640]")
IRAB_MARK_SET = set("\u064b\u064c\u064d\u064e\u064f\u0650\u0651\u0652")

# 14 word-final iʿrāb diacritic classes predicted by the multi-task head.
IRAB_CLASSES = [
    "",  # 0: none
    "\u064e",  # 1: fatha
    "\u064f",  # 2: damma
    "\u0650",  # 3: kasra
    "\u0652",  # 4: sukun
    "\u064b",  # 5: fathatan
    "\u064c",  # 6: dammatan
    "\u064d",  # 7: kasratan
    "\u0651\u064e",  # 8: shadda + fatha
    "\u0651\u064f",  # 9: shadda + damma
    "\u0651\u0650",  # 10: shadda + kasra
    "\u0651\u064b",  # 11: shadda + fathatan
    "\u0651\u064c",  # 12: shadda + dammatan
    "\u0651\u064d",  # 13: shadda + kasratan
]
IRAB_TO_ID = {c: i for i, c in enumerate(IRAB_CLASSES)}


def extract_final_irab_id(vowelled_word: str) -> int:
    """Extract the word-final diacritic class ID from a vowelled Arabic word, or -100 if unvowelled."""
    base_chars = []
    trailing_marks: list[str] = []
    for ch in vowelled_word:
        if ch == "\u0640":
            continue
        if DIACRITICS_RE.match(ch):
            if ch in IRAB_MARK_SET and base_chars:
                trailing_marks.append(ch)
        else:
            base_chars.append(ch)
            trailing_marks = []
    if not base_chars:
        return -100
    # Canonicalize order: shadda first, then single short vowel / tanwin / sukun.
    has_shadda = "\u0651" in trailing_marks
    vowels = [m for m in trailing_marks if m != "\u0651"]
    vowel = vowels[-1] if vowels else ""
    key = (
        "\u0651" if has_shadda and vowel in "\u064e\u064f\u0650\u064b\u064c\u064d" else ""
    ) + vowel
    return IRAB_TO_ID.get(key, 0)


def strip_diacritics(text: str) -> str:
    return DIACRITICS_RE.sub("", text).replace("ٱ", "ا")


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


class BiaffineDependencyParser(nn.Module):
    """CAMeLBERT-Mix encoder + Dozat & Manning (2017) Biaffine Arc & Relation Scorer.

    Inputs:
      - input_ids:      [B, S] int64
      - attention_mask: [B, S] int64
      - word_starts:    [B, W] int64 (index 0 = [CLS]/ROOT, 1..W-1 = word subword starts)
    Outputs:
      - arc_logits:     [B, W, W] float32 (arc_logits[b, dep, head])
      - rel_logits:     [B, W, W, L] float32 (rel_logits[b, dep, head, label])
      - irab_logits:    [B, W, 14] float32 (word-final iʿrāb diacritic class logits)
    """

    def __init__(self, model_name: str, num_labels: int, arc_dim: int = 256, rel_dim: int = 128):
        super().__init__()
        self.encoder = AutoModel.from_pretrained(model_name, use_safetensors=True)
        hidden = self.encoder.config.hidden_size
        self.drop = nn.Dropout(0.15)

        self.arc_dep = nn.Sequential(nn.Linear(hidden, arc_dim), nn.GELU(), nn.Dropout(0.15))
        self.arc_head = nn.Sequential(nn.Linear(hidden, arc_dim), nn.GELU(), nn.Dropout(0.15))
        self.arc_w = nn.Parameter(torch.empty(arc_dim, arc_dim))
        self.arc_dep_bias = nn.Parameter(torch.zeros(arc_dim))
        nn.init.xavier_uniform_(self.arc_w)

        self.rel_dep = nn.Sequential(nn.Linear(hidden, rel_dim), nn.GELU(), nn.Dropout(0.15))
        self.rel_head = nn.Sequential(nn.Linear(hidden, rel_dim), nn.GELU(), nn.Dropout(0.15))
        self.rel_u = nn.Linear(rel_dim, num_labels)
        self.rel_v = nn.Linear(rel_dim, num_labels)
        # Factored bilinear interaction (rank 32) keeps ONNX compact & fast on mobile CPU.
        rank = 32
        self.rel_bilin_d = nn.Linear(rel_dim, rank, bias=False)
        self.rel_bilin_h = nn.Linear(rel_dim, rank, bias=False)
        self.rel_bilin_out = nn.Linear(rank, num_labels, bias=False)

        # Multi-task word-final iʿrāb diacritization head (~0.2 MB int8, zero extra latency).
        self.irab_head = nn.Sequential(
            nn.Linear(hidden, 256),
            nn.GELU(),
            nn.Dropout(0.15),
            nn.Linear(256, len(IRAB_CLASSES)),
        )

    def forward(
        self,
        input_ids: torch.Tensor,
        attention_mask: torch.Tensor,
        word_starts: torch.Tensor,
    ) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
        enc = self.encoder(input_ids=input_ids, attention_mask=attention_mask).last_hidden_state
        # Gather word-start representations: [B, W, H]
        idx = word_starts.unsqueeze(-1).expand(-1, -1, enc.size(-1))
        h = self.drop(torch.gather(enc, dim=1, index=idx))

        ad = self.arc_dep(h)  # [B, W, A]
        ah = self.arc_head(h)  # [B, W, A]
        # Biaffine arc score: ad W ah^T + ad b
        arc_logits = torch.matmul(torch.matmul(ad, self.arc_w), ah.transpose(1, 2))
        arc_logits = arc_logits + torch.matmul(ad, self.arc_dep_bias).unsqueeze(-1)

        rd = self.rel_dep(h)  # [B, W, R]
        rh = self.rel_head(h)  # [B, W, R]
        bd = self.rel_bilin_d(rd).unsqueeze(2)  # [B, W, 1, K]
        bh = self.rel_bilin_h(rh).unsqueeze(1)  # [B, 1, W, K]
        bilin = self.rel_bilin_out(bd * bh)  # [B, W, W, L]
        rel_logits = self.rel_u(rd).unsqueeze(2) + self.rel_v(rh).unsqueeze(1) + bilin
        irab_logits = self.irab_head(h)  # [B, W, 14]
        return arc_logits, rel_logits, irab_logits


def encode_sentence(
    sent: ConlluSentence,
    tok,
    label_to_id: dict[str, int],
    *,
    strip_marks: bool = False,
    supervise_irab: bool = False,
) -> dict | None:
    words = sent.tokens[: MAX_WORDS - 1]
    if len(words) < 2:
        return None

    ids = [tok.cls_token_id]
    starts = [0]
    heads = [-100]  # ignore ROOT position 0
    rels = [-100]
    irabs = [-100]

    for w in words:
        surf = strip_diacritics(w.form) if strip_marks else w.form.replace("ٱ", "ا")
        sub = tok.encode(surf, add_special_tokens=False)
        if not sub:
            sub = [tok.unk_token_id]
        if len(ids) + len(sub) + 1 > MAX_SUBWORDS:
            break
        starts.append(len(ids))
        ids.extend(sub)
        h = w.head if 0 <= w.head <= len(words) else 0
        heads.append(h)
        rels.append(label_to_id.get(w.dep, label_to_id["irab:other"]))
        irabs.append(extract_final_irab_id(w.form) if supervise_irab else -100)

    ids.append(tok.sep_token_id)
    n_words = len(starts)
    if n_words < 3:
        return None
    # Clamp any head pointing beyond truncated words to 0 (ROOT)
    heads = [h if h < n_words else 0 for h in heads]
    return {"input_ids": ids, "word_starts": starts, "heads": heads, "rels": rels, "irabs": irabs}


def encode_tashkeela_line(tokens: list[voc_corpus.Token], tok) -> dict | None:
    """Encode a Tashkeela vowelled line with diacritic-stripped input and word-final iʿrāb targets."""
    words = tokens[: MAX_WORDS - 1]
    if len(words) < 3:
        return None
    ids = [tok.cls_token_id]
    starts = [0]
    heads = [-100]
    rels = [-100]
    irabs = [-100]
    marked_count = 0
    for w in words:
        plain = strip_diacritics(w.marked)
        if not plain:
            continue
        sub = tok.encode(plain, add_special_tokens=False)
        if not sub:
            sub = [tok.unk_token_id]
        if len(ids) + len(sub) + 1 > MAX_SUBWORDS:
            break
        starts.append(len(ids))
        ids.extend(sub)
        heads.append(-100)
        rels.append(-100)
        if w.is_marked:
            irabs.append(extract_final_irab_id(w.marked))
            marked_count += 1
        else:
            irabs.append(-100)
    ids.append(tok.sep_token_id)
    if len(starts) < 4 or marked_count < 3:
        return None
    return {"input_ids": ids, "word_starts": starts, "heads": heads, "rels": rels, "irabs": irabs}


def collate(batch: list[dict], pad_id: int) -> dict[str, torch.Tensor]:
    max_s = max(len(x["input_ids"]) for x in batch)
    max_w = max(len(x["word_starts"]) for x in batch)
    bsz = len(batch)

    input_ids = torch.full((bsz, max_s), pad_id, dtype=torch.long)
    attn_mask = torch.zeros((bsz, max_s), dtype=torch.long)
    word_starts = torch.zeros((bsz, max_w), dtype=torch.long)
    word_mask = torch.zeros((bsz, max_w), dtype=torch.bool)
    heads = torch.full((bsz, max_w), -100, dtype=torch.long)
    rels = torch.full((bsz, max_w), -100, dtype=torch.long)
    irabs = torch.full((bsz, max_w), -100, dtype=torch.long)

    for i, x in enumerate(batch):
        s_len = len(x["input_ids"])
        w_len = len(x["word_starts"])
        input_ids[i, :s_len] = torch.tensor(x["input_ids"], dtype=torch.long)
        attn_mask[i, :s_len] = 1
        word_starts[i, :w_len] = torch.tensor(x["word_starts"], dtype=torch.long)
        word_mask[i, :w_len] = True
        heads[i, :w_len] = torch.tensor(x["heads"], dtype=torch.long)
        rels[i, :w_len] = torch.tensor(x["rels"], dtype=torch.long)
        irabs[i, :w_len] = torch.tensor(x["irabs"], dtype=torch.long)

    return {
        "input_ids": input_ids,
        "attention_mask": attn_mask,
        "word_starts": word_starts,
        "word_mask": word_mask,
        "heads": heads,
        "rels": rels,
        "irabs": irabs,
    }


@torch.no_grad()
def evaluate_split(
    model: BiaffineDependencyParser, items: list[dict], pad_id: int, device: torch.device
) -> tuple[float, float]:
    model.eval()
    total = 0
    uas_ok = 0
    las_ok = 0
    for start in range(0, len(items), 32):
        batch = collate(items[start : start + 32], pad_id)
        input_ids = batch["input_ids"].to(device)
        attn = batch["attention_mask"].to(device)
        ws = batch["word_starts"].to(device)
        wmask = batch["word_mask"].to(device)
        gold_h = batch["heads"].to(device)
        gold_r = batch["rels"].to(device)

        arc_logits, rel_logits, _ = model(input_ids, attn, ws)
        # Mask invalid head positions and self-loops
        head_valid = wmask.unsqueeze(1).expand_as(arc_logits)
        eye = torch.eye(arc_logits.size(1), device=device, dtype=torch.bool).unsqueeze(0)
        arc_logits = arc_logits.masked_fill(~head_valid | eye, -1e9)
        pred_h = arc_logits.argmax(dim=-1)

        # Gather relation logits for predicted heads
        b_idx = torch.arange(pred_h.size(0), device=device).unsqueeze(1)
        w_idx = torch.arange(pred_h.size(1), device=device).unsqueeze(0)
        pred_r = rel_logits[b_idx, w_idx, pred_h].argmax(dim=-1)

        valid = gold_h != -100
        h_match = (pred_h == gold_h) & valid
        r_match = h_match & (pred_r == gold_r)
        total += int(valid.sum().item())
        uas_ok += int(h_match.sum().item())
        las_ok += int(r_match.sum().item())
    return (100.0 * uas_ok / max(1, total), 100.0 * las_ok / max(1, total))


@torch.no_grad()
def evaluate_irab(
    model: BiaffineDependencyParser, items: list[dict], pad_id: int, device: torch.device
) -> float:
    model.eval()
    total = 0
    ok = 0
    for start in range(0, len(items), 32):
        batch = collate(items[start : start + 32], pad_id)
        input_ids = batch["input_ids"].to(device)
        attn = batch["attention_mask"].to(device)
        ws = batch["word_starts"].to(device)
        gold_i = batch["irabs"].to(device)
        _, _, irab_logits = model(input_ids, attn, ws)
        pred_i = irab_logits.argmax(dim=-1)
        valid = gold_i != -100
        total += int(valid.sum().item())
        ok += int(((pred_i == gold_i) & valid).sum().item())
    return 100.0 * ok / max(1, total)


def main() -> int:
    t0 = time.time()
    random.seed(SEED)
    np.random.seed(SEED)
    torch.manual_seed(SEED)

    device = torch.device("mps" if torch.backends.mps.is_available() else "cpu")
    print(f"[camelbert-syntax] Device: {device}", flush=True)

    tok = AutoTokenizer.from_pretrained(BASE_MODEL)
    verses, sentences = quranic.load()
    typed_verses, _ = quranic.load(typed=True)

    held = quranic.HELD_OUT
    q_train_v = [v for v in verses if v.metadata["chapter"] not in held]
    q_train_s = [s for s in sentences if s.metadata["chapter"] not in held]
    q_train_t = [v for v in typed_verses if v.metadata["chapter"] not in held]
    q_dev_v = train_ar.dev_verses(verses, held)
    q_dev_t = train_ar.dev_verses(typed_verses, held)

    pud_all = [train_ar._map_pud_sentence(s) for s in treebank.load(PUD_PATH)]
    pud_train = [s for i, s in enumerate(pud_all) if i % 5 != 0]
    pud_dev = [s for i, s in enumerate(pud_all) if i % 5 == 0]

    labels = ["root"] + sorted(
        {t.dep for s in (q_train_v + pud_train) for t in s.tokens} - {"root"}
    )
    if "irab:other" not in labels:
        labels.append("irab:other")
    label_to_id = {label: i for i, label in enumerate(labels)}

    train_items: list[dict] = []
    for s in q_train_v:
        item = encode_sentence(s, tok, label_to_id, strip_marks=False, supervise_irab=True)
        if item:
            train_items.append(item)
    for s in q_train_t:
        item = encode_sentence(s, tok, label_to_id, strip_marks=True, supervise_irab=True)
        if item:
            train_items.append(item)
    for s in q_train_s:
        item = encode_sentence(s, tok, label_to_id, strip_marks=False, supervise_irab=True)
        if item:
            train_items.append(item)
    # 4x oversample MSA PUD (diacritic-stripped)
    pud_enc = [
        e
        for s in pud_train
        if (e := encode_sentence(s, tok, label_to_id, strip_marks=True, supervise_irab=False))
    ]
    train_items.extend(pud_enc * 4)

    # Tashkeela vowelled MSA + classical Arabic sentences for multi-task word-final iʿrāb supervision
    tash_train_items: list[dict] = []
    tash_val_items: list[dict] = []
    if (TASHKEELA_DIR / "train.txt").exists():
        tash_lines = voc_corpus.read(TASHKEELA_DIR / "train.txt")
        rng = random.Random(SEED)
        rng.shuffle(tash_lines)
        for line in tash_lines:
            enc = encode_tashkeela_line(line, tok)
            if enc is not None:
                tash_train_items.append(enc)
                if len(tash_train_items) >= MAX_TASHKEELA_TRAIN:
                    break
        train_items.extend(tash_train_items)
    if (TASHKEELA_DIR / "val.txt").exists():
        for line in voc_corpus.read(TASHKEELA_DIR / "val.txt"):
            enc = encode_tashkeela_line(line, tok)
            if enc is not None:
                tash_val_items.append(enc)
                if len(tash_val_items) >= MAX_TASHKEELA_VAL:
                    break

    q_dev_items = [
        e for s in q_dev_v if (e := encode_sentence(s, tok, label_to_id, strip_marks=False))
    ] + [e for s in q_dev_t if (e := encode_sentence(s, tok, label_to_id, strip_marks=True))]
    pud_dev_items = [
        e for s in pud_dev if (e := encode_sentence(s, tok, label_to_id, strip_marks=True))
    ]

    print(
        f"[camelbert-syntax] Train={len(train_items)} ({len(pud_enc)}x4 MSA PUD, {len(tash_train_items)} Tashkeela) | "
        f"Quranic dev={len(q_dev_items)} | MSA PUD dev={len(pud_dev_items)} | Tashkeela val={len(tash_val_items)} | Labels={len(labels)}",
        flush=True,
    )

    model = BiaffineDependencyParser(BASE_MODEL, num_labels=len(labels)).to(device)
    enc_params = list(model.encoder.parameters())
    head_params = [p for n, p in model.named_parameters() if not n.startswith("encoder.")]
    opt = torch.optim.AdamW(
        [{"params": enc_params, "lr": LR_ENCODER}, {"params": head_params, "lr": LR_HEAD}],
        weight_decay=0.01,
    )
    total_steps = EPOCHS * ((len(train_items) + BATCH_SIZE - 1) // BATCH_SIZE)
    sched = torch.optim.lr_scheduler.CosineAnnealingLR(opt, T_max=total_steps, eta_min=1e-6)
    ce = nn.CrossEntropyLoss(ignore_index=-100)

    best_score = -1.0
    best_state = None
    best_metrics = {}

    for epoch in range(1, EPOCHS + 1):
        model.train()
        random.shuffle(train_items)
        # Length-bucket batches for fast MPS training
        batches = [train_items[i : i + BATCH_SIZE] for i in range(0, len(train_items), BATCH_SIZE)]
        loss_sum = 0.0
        for b in batches:
            batch = collate(b, tok.pad_token_id)
            input_ids = batch["input_ids"].to(device)
            attn = batch["attention_mask"].to(device)
            ws = batch["word_starts"].to(device)
            wmask = batch["word_mask"].to(device)
            gold_h = batch["heads"].to(device)
            gold_r = batch["rels"].to(device)
            gold_i = batch["irabs"].to(device)

            arc_logits, rel_logits, irab_logits = model(input_ids, attn, ws)
            head_valid = wmask.unsqueeze(1).expand_as(arc_logits)
            eye = torch.eye(arc_logits.size(1), device=device, dtype=torch.bool).unsqueeze(0)
            arc_logits = arc_logits.masked_fill(~head_valid | eye, -1e9)

            loss = torch.zeros((), device=device)
            if (gold_h != -100).any():
                arc_loss = ce(arc_logits.reshape(-1, arc_logits.size(-1)), gold_h.reshape(-1))
                safe_h = gold_h.clamp(min=0)
                b_idx = torch.arange(safe_h.size(0), device=device).unsqueeze(1)
                w_idx = torch.arange(safe_h.size(1), device=device).unsqueeze(0)
                gold_rel_logits = rel_logits[b_idx, w_idx, safe_h]
                rel_loss = ce(
                    gold_rel_logits.reshape(-1, gold_rel_logits.size(-1)), gold_r.reshape(-1)
                )
                loss = loss + arc_loss + rel_loss
            if (gold_i != -100).any():
                irab_loss = ce(irab_logits.reshape(-1, irab_logits.size(-1)), gold_i.reshape(-1))
                loss = loss + 0.7 * irab_loss

            opt.zero_grad()
            loss.backward()
            torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
            opt.step()
            sched.step()
            loss_sum += float(loss.item())

        q_uas, q_las = evaluate_split(model, q_dev_items, tok.pad_token_id, device)
        m_uas, m_las = evaluate_split(model, pud_dev_items, tok.pad_token_id, device)
        irab_acc = (
            evaluate_irab(model, tash_val_items, tok.pad_token_id, device)
            if tash_val_items
            else 0.0
        )
        avg = 0.4 * q_uas + 0.4 * m_uas + 0.2 * irab_acc
        print(
            f"[camelbert-syntax] epoch {epoch}/{EPOCHS}: loss={loss_sum / len(batches):.4f} | "
            f"Quranic UAS={q_uas:.2f} LAS={q_las:.2f} | MSA PUD UAS={m_uas:.2f} LAS={m_las:.2f} | "
            f"Tashkeela Irab={irab_acc:.2f}%",
            flush=True,
        )
        if avg > best_score:
            best_score = avg
            best_state = {k: v.detach().cpu().clone() for k, v in model.state_dict().items()}
            best_metrics = {
                "quranic_uas_fp32": round(q_uas, 2),
                "quranic_las_fp32": round(q_las, 2),
                "msa_pud_uas_fp32": round(m_uas, 2),
                "msa_pud_las_fp32": round(m_las, 2),
                "tashkeela_irab_acc_fp32": round(irab_acc, 2),
            }

    assert best_state is not None
    model.load_state_dict(best_state)
    model.cpu().eval()

    OUT_DIR.mkdir(parents=True, exist_ok=True)
    fp32_path = OUT_DIR / "camelbert_syntax_fp32.onnx"
    int8_path = OUT_DIR / "camelbert_syntax_int8.onnx"
    vocab_path = OUT_DIR / "vocab.txt"
    labels_path = OUT_DIR / "labels.json"

    print("[camelbert-syntax] Exporting ONNX (opset 17)...", flush=True)
    dummy_ids = torch.tensor([[2, 100, 200, 300, 3]], dtype=torch.long)
    dummy_mask = torch.ones_like(dummy_ids)
    dummy_ws = torch.tensor([[0, 1, 2, 3]], dtype=torch.long)
    torch.onnx.export(
        model,
        (dummy_ids, dummy_mask, dummy_ws),
        str(fp32_path),
        input_names=["input_ids", "attention_mask", "word_starts"],
        output_names=["arc_logits", "rel_logits", "irab_logits"],
        dynamic_axes={
            "input_ids": {0: "batch", 1: "seq"},
            "attention_mask": {0: "batch", 1: "seq"},
            "word_starts": {0: "batch", 1: "words"},
            "arc_logits": {0: "batch", 1: "words", 2: "words"},
            "rel_logits": {0: "batch", 1: "words", 2: "words"},
            "irab_logits": {0: "batch", 1: "words"},
        },
        opset_version=17,
        dynamo=False,
    )

    print("[camelbert-syntax] Quantizing to dynamic int8 ONNX...", flush=True)
    quantize_dynamic(
        model_input=str(fp32_path),
        model_output=str(int8_path),
        weight_type=QuantType.QInt8,
    )
    fp32_path.unlink(missing_ok=True)

    # Copy vocab.txt from HuggingFace cache and write labels.json
    hf_vocab = Path(hf_hub_download(BASE_MODEL, "vocab.txt"))
    vocab_path.write_bytes(hf_vocab.read_bytes())
    labels_path.write_text(
        json.dumps(labels, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )

    # Verify int8 ONNX accuracy on MSA PUD dev + Tashkeela val via ONNX Runtime
    sess = ort.InferenceSession(str(int8_path), providers=["CPUExecutionProvider"])
    tot = uas_ok = las_ok = 0
    for item in pud_dev_items:
        ids = np.array([item["input_ids"]], dtype=np.int64)
        mask = np.ones_like(ids, dtype=np.int64)
        ws = np.array([item["word_starts"]], dtype=np.int64)
        arc_l, rel_l, _ = sess.run(
            None, {"input_ids": ids, "attention_mask": mask, "word_starts": ws}
        )
        arc_l = arc_l[0]
        rel_l = rel_l[0]
        np.fill_diagonal(arc_l, -1e9)
        for i in range(1, len(item["word_starts"])):
            ph = int(arc_l[i].argmax())
            pr = int(rel_l[i, ph].argmax())
            tot += 1
            if ph == item["heads"][i]:
                uas_ok += 1
                if pr == item["rels"][i]:
                    las_ok += 1
    int8_msa_uas = round(100.0 * uas_ok / max(1, tot), 2)
    int8_msa_las = round(100.0 * las_ok / max(1, tot), 2)

    i_tot = i_ok = 0
    for item in tash_val_items[:400]:
        ids = np.array([item["input_ids"]], dtype=np.int64)
        mask = np.ones_like(ids, dtype=np.int64)
        ws = np.array([item["word_starts"]], dtype=np.int64)
        _, _, irab_l = sess.run(None, {"input_ids": ids, "attention_mask": mask, "word_starts": ws})
        irab_l = irab_l[0]
        for i in range(1, len(item["word_starts"])):
            gold_i = item["irabs"][i]
            if gold_i != -100:
                i_tot += 1
                if int(irab_l[i].argmax()) == gold_i:
                    i_ok += 1
    int8_irab_acc = round(100.0 * i_ok / max(1, i_tot), 2)
    print(
        f"[camelbert-syntax] int8 ONNX verified ({int8_path.stat().st_size / 1e6:.1f} MB): "
        f"MSA PUD UAS={int8_msa_uas:.2f} LAS={int8_msa_las:.2f} | Tashkeela Irab={int8_irab_acc:.2f}% in {time.time() - t0:.1f}s",
        flush=True,
    )

    meta = {
        "backbone": BASE_MODEL,
        "backbone_license": "MIT",
        "datasets": [
            "Extended Quranic Treebank (MIT / CC BY 4.0 / GPL)",
            "UD_Arabic-PUD (CC BY-SA 3.0)",
            "Tashkeela-Fadel (GPL / open vocalized Arabic corpus)",
        ],
        "quantization": "dynamic-int8",
        "num_labels": len(labels),
        "labels": labels,
        "irab_classes": IRAB_CLASSES,
        "metrics": {
            **best_metrics,
            "msa_pud_uas_int8": int8_msa_uas,
            "msa_pud_las_int8": int8_msa_las,
            "tashkeela_irab_acc_int8": int8_irab_acc,
        },
        "artifacts": {
            "camelbert_syntax_int8.onnx": {
                "bytes": int8_path.stat().st_size,
                "sha256": sha256_file(int8_path),
            },
            "vocab.txt": {
                "bytes": vocab_path.stat().st_size,
                "sha256": sha256_file(vocab_path),
            },
            "labels.json": {
                "bytes": labels_path.stat().st_size,
                "sha256": sha256_file(labels_path),
            },
        },
    }
    META_PATH.parent.mkdir(parents=True, exist_ok=True)
    META_PATH.write_text(json.dumps(meta, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"[camelbert-syntax] Metadata written to {META_PATH}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
