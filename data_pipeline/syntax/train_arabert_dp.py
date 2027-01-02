"""Fine-tune and export int8 quantized AraBERTv02 for Arabic DP syntactic ambiguity resolution.

Implements the neural discriminator stage of:
  Damom, Shormani et al. (2026), "A generative-informed neuro-symbolic framework for
  syntactic ambiguity resolution: Evidence from Arabic DPs", arXiv:2610.02529.

Open-source licensing compliance (AGENTS.md §3):
  - Base checkpoint: `aubmindlab/bert-base-arabertv02` (Apache-2.0 / open weights)
  - Gold MSA DP attachment corpus: Shormani et al. (2026) official GitHub benchmark (`CC BY 4.0`)
  - MSA dependency treebank: Universal Dependencies `UD_Arabic-PUD` r2.14 (`CC BY-SA 3.0`)
  - Classical Arabic dependency treebank: Extended Quranic Treebank (`MIT / CC BY 4.0 / GPL`)
  (Strictly excludes `UD_Arabic-PADT`, which carries a non-commercial CC BY-NC-SA 3.0 license.)

Input representation (arXiv:2610.02529 Eq. 1'):
    S_clean [SEP] N1: cN1_clean [SEP] N2: cN2_clean
Labels:
    0 -> N1 (High / Head / Matrix VP Attachment)
    1 -> N2 (Low / Embedded / Genitive Complement / Local NP Attachment)

Outputs (written to `dist/models/arabert-dp/`, gitignored binary + committed metadata):
    - `arabert_dp_int8.onnx` (~135 MB dynamic int8 quantized single-file ONNX)
    - `arabert_vocab.txt` (64,000-entry AraBERTv02 WordPiece vocabulary)
    - `arabert_dp_meta.json` (SHA-256 digests, byte sizes, evaluation metrics, licenses)
"""

from __future__ import annotations

import hashlib
import json
import random
import re
import time
import unicodedata
from dataclasses import dataclass
from pathlib import Path
from urllib.request import urlopen

import numpy as np
import openpyxl
import torch
from torch import nn
from torch.utils.data import DataLoader, Dataset
from transformers import AutoModelForSequenceClassification, AutoTokenizer

REPO_ROOT = Path(__file__).resolve().parents[2]
CACHE_DIR = REPO_ROOT / "data_pipeline" / ".cache" / "ar"
OUT_DIR = REPO_ROOT / "dist" / "models" / "arabert-dp"

BASE_MODEL = "aubmindlab/bert-base-arabertv02"
PUD_URL = "https://raw.githubusercontent.com/UniversalDependencies/UD_Arabic-PUD/r2.14/ar_pud-ud-test.conllu"
SHORMANI_URL = (
    "https://raw.githubusercontent.com/Shormanim/"
    "A-generative-informed-neuro-symbolic-framework-for-syntactic-ambiguity-resolution/"
    "main/test_sample.xlsx"
)

SEED = 42
MAX_LEN = 128
BATCH_SIZE = 32
EPOCHS = 4
LR = 2e-5
WEIGHT_DECAY = 0.01

_AR_DIACRITICS_RE = re.compile(
    r"[\u0640\u064B-\u065F\u0670\u06D6-\u06DC\u06DF-\u06E8\u06EA-\u06ED\u08D3-\u08FF]"
)


def clean_arabert_v02(text: str) -> str:
    """Deterministic AraBERTv02 normalization mirrored 1:1 in `morph-core` Rust."""
    s = unicodedata.normalize("NFC", str(text))
    s = _AR_DIACRITICS_RE.sub("", s)
    s = s.replace("ٱ", "ا")
    s = re.sub(r"\s+", " ", s).strip()
    return s


def format_sequence(sentence: str, head_n1: str, complement_n2: str) -> str:
    s = clean_arabert_v02(sentence)
    n1 = clean_arabert_v02(head_n1)
    n2 = clean_arabert_v02(complement_n2)
    return f"{s} [SEP] N1: {n1} [SEP] N2: {n2}"


@dataclass(frozen=True)
class DpInstance:
    sentence: str
    head_n1: str
    complement_n2: str
    label: int  # 0 = N1 (High), 1 = N2 (Low)
    source: str


def _ensure_cached(url: str, dest: Path) -> Path:
    dest.parent.mkdir(parents=True, exist_ok=True)
    if not dest.exists():
        print(f"[arabert-dp] Downloading {url} -> {dest}", flush=True)
        with urlopen(url, timeout=60) as resp:
            dest.write_bytes(resp.read())
    return dest


def load_shormani_gold() -> tuple[list[DpInstance], list[DpInstance], list[DpInstance]]:
    """Load Shormani et al. (arXiv:2610.02529, CC BY 4.0) 500 human-gold MSA instances.

    Partitioned deterministically (stratified, seed=42) into:
      - 350 train
      - 50 validation
      - 100 strictly held-out unseen evaluation instances
    """
    tmp_copy = Path("/tmp/shormani_test_sample.xlsx")
    xlsx_path = CACHE_DIR / "shormani_test_sample.xlsx"
    if tmp_copy.exists() and not xlsx_path.exists():
        xlsx_path.parent.mkdir(parents=True, exist_ok=True)
        xlsx_path.write_bytes(tmp_copy.read_bytes())
    else:
        _ensure_cached(SHORMANI_URL, xlsx_path)

    wb = openpyxl.load_workbook(xlsx_path, read_only=True)
    ws = wb.active
    rows = list(ws.iter_rows(values_only=True))
    header = [str(c).strip() for c in rows[0]]
    idx_s = header.index("sentence")
    idx_n1 = header.index("head_N1")
    idx_n2 = header.index("complement_N2")
    idx_lbl = (
        header.index("human_gold_attachment")
        if "human_gold_attachment" in header
        else header.index("attachment")
    )

    by_class: dict[int, list[DpInstance]] = {0: [], 1: []}
    for row in rows[1:]:
        if not row or row[idx_s] is None:
            continue
        raw_lbl = str(row[idx_lbl]).strip().upper()
        if raw_lbl not in ("N1", "N2"):
            continue
        lbl = 0 if raw_lbl == "N1" else 1
        by_class[lbl].append(
            DpInstance(
                sentence=str(row[idx_s]),
                head_n1=str(row[idx_n1]),
                complement_n2=str(row[idx_n2]),
                label=lbl,
                source="shormani_cc_by_4",
            )
        )

    rng = random.Random(SEED)
    train, val, test = [], [], []
    for lbl, items in by_class.items():
        items = list(items)
        rng.shuffle(items)
        n = len(items)
        n_test = round(n * 0.20)
        n_val = round(n * 0.10)
        test.extend(items[:n_test])
        val.extend(items[n_test : n_test + n_val])
        train.extend(items[n_test + n_val :])
    rng.shuffle(train)
    rng.shuffle(val)
    rng.shuffle(test)
    return train, val, test


def _parse_pud_words(conllu_path: Path) -> list[tuple[str, list[dict]]]:
    """Parse UD CoNLL-U into word-level tokens carrying fused surface forms & head indices."""
    out: list[tuple[str, list[dict]]] = []
    sent_text = ""
    raw_tokens: list[dict] = []
    fused_ranges: list[tuple[int, int, str]] = []

    def flush() -> None:
        nonlocal sent_text, raw_tokens, fused_ranges
        if not raw_tokens:
            return
        # Map sub-tokens of multi-word tokens to written words while preserving dependency arcs.
        id_to_word: dict[int, int] = {}
        words: list[dict] = []
        fused_map = {start: (end, surf) for start, end, surf in fused_ranges}
        i = 0
        while i < len(raw_tokens):
            tok = raw_tokens[i]
            tid = tok["id"]
            if tid in fused_map:
                end_id, surf = fused_map[tid]
                group = [t for t in raw_tokens if tid <= t["id"] <= end_id]
                # Choose primary content subtoken in fused word
                content = [
                    t
                    for t in group
                    if t["upos"] not in {"ADP", "CCONJ", "SCONJ", "PART", "DET", "PRON"}
                ]
                main = content[0] if content else group[0]
                w_idx = len(words)
                for t in group:
                    id_to_word[t["id"]] = w_idx
                words.append(
                    {
                        "surface": surf,
                        "upos": main["upos"],
                        "deprel": main["deprel"],
                        "orig_head": main["head"],
                        "orig_ids": {t["id"] for t in group},
                    }
                )
                i += len(group)
            else:
                if tok["upos"] == "PUNCT":
                    i += 1
                    continue
                w_idx = len(words)
                id_to_word[tid] = w_idx
                words.append(
                    {
                        "surface": tok["form"],
                        "upos": tok["upos"],
                        "deprel": tok["deprel"],
                        "orig_head": tok["head"],
                        "orig_ids": {tid},
                    }
                )
                i += 1
        for idx, w in enumerate(words):
            oh = w["orig_head"]
            if oh == 0 or oh in w["orig_ids"]:
                w["head"] = idx
            else:
                w["head"] = id_to_word.get(oh, idx)
        text = sent_text or " ".join(w["surface"] for w in words)
        if len(words) >= 3:
            out.append((text, words))
        sent_text = ""
        raw_tokens = []
        fused_ranges = []

    for line in conllu_path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line:
            flush()
            continue
        if line.startswith("# text = "):
            sent_text = line[len("# text = ") :].strip()
            continue
        if line.startswith("#"):
            continue
        cols = line.split("\t")
        if "-" in cols[0]:
            a, b = cols[0].split("-")
            fused_ranges.append((int(a), int(b), cols[1]))
            continue
        if "." in cols[0]:
            continue
        raw_tokens.append(
            {
                "id": int(cols[0]),
                "form": cols[1],
                "upos": cols[3],
                "head": int(cols[6]),
                "deprel": cols[7].split(":")[0],
            }
        )
    flush()
    return out


def extract_pud_dp_instances() -> tuple[list[DpInstance], list[DpInstance]]:
    """Extract construct-state, coordinated-DP, and VP/NP attachment instances from UD Arabic-PUD (CC BY-SA 3.0)."""
    pud_path = _ensure_cached(PUD_URL, CACHE_DIR / "ar_pud-ud-test.conllu")
    parsed = _parse_pud_words(pud_path)
    NOMINAL = {"NOUN", "PROPN"}
    MOD_RELS = {"amod", "nmod", "acl", "appos", "obl", "advcl", "ccomp", "xcomp"}

    instances: list[DpInstance] = []
    for sent_idx, (text, words) in enumerate(parsed):
        n = len(words)
        seen_pairs: set[tuple[int, int]] = set()
        for i in range(n):
            w1 = words[i]
            # Find N2 > i directly governed by N1 (i) as nmod (construct), conj (coord), or nsubj/obj (VP-NP)
            for j in range(i + 1, min(i + 5, n)):
                w2 = words[j]
                if w2["head"] != i:
                    continue
                valid_pair = (
                    w1["upos"] in NOMINAL
                    and w2["upos"] in NOMINAL
                    and w2["deprel"] in {"nmod", "conj", "appos"}
                ) or (
                    w1["upos"] == "VERB"
                    and w2["upos"] in NOMINAL
                    and w2["deprel"] in {"nsubj", "obj", "obl"}
                )
                if not valid_pair:
                    continue
                # Look for post-N2 modifier/complement M at k > j whose gold head is either i (N1 -> 0) or j (N2 -> 1)
                for k in range(j + 1, min(j + 6, n)):
                    wm = words[k]
                    if wm["deprel"] not in MOD_RELS:
                        continue
                    if wm["head"] == i and (i, j) not in seen_pairs:
                        seen_pairs.add((i, j))
                        instances.append(
                            DpInstance(
                                sentence=text,
                                head_n1=w1["surface"],
                                complement_n2=w2["surface"],
                                label=0,
                                source="ud_ar_pud_cc_by_sa_3",
                            )
                        )
                        break
                    if wm["head"] == j and (i, j) not in seen_pairs:
                        seen_pairs.add((i, j))
                        instances.append(
                            DpInstance(
                                sentence=text,
                                head_n1=w1["surface"],
                                complement_n2=w2["surface"],
                                label=1,
                                source="ud_ar_pud_cc_by_sa_3",
                            )
                        )
                        break

    rng = random.Random(SEED)
    rng.shuffle(instances)
    val_cut = max(40, len(instances) // 10)
    return instances[val_cut:], instances[:val_cut]


def extract_quranic_dp_instances(max_items: int = 3200) -> list[DpInstance]:
    """Extract construct-state, coordinated-DP, and VP/NP attachment instances from Extended Quranic Treebank."""
    from data_pipeline.syntax import quranic

    verses, _ = quranic.load(typed=True)
    NOMINAL = {"NOUN", "PROPN", "ADJ"}
    instances: list[DpInstance] = []

    for verse in verses:
        if verse.metadata.get("chapter") in quranic.HELD_OUT:
            continue
        toks = verse.tokens
        n = len(toks)
        if n < 4 or n > 60:
            continue
        text = " ".join(t.form for t in toks)
        seen_pairs: set[tuple[int, int]] = set()
        for i in range(n):
            t1 = toks[i]
            for j in range(i + 1, min(i + 4, n)):
                t2 = toks[j]
                if t2.head != i + 1:  # 1-based head in ConlluToken
                    continue
                valid_pair = (
                    t1.upos in NOMINAL
                    and t2.upos in NOMINAL
                    and t2.dep in {"irab:poss", "irab:conj", "irab:app"}
                ) or (
                    t1.upos == "VERB"
                    and t2.upos in NOMINAL
                    and t2.dep in {"irab:subj", "irab:obj", "irab:pass"}
                )
                if not valid_pair:
                    continue
                for k in range(j + 1, min(j + 5, n)):
                    tm = toks[k]
                    if tm.head == i + 1 and (i, j) not in seen_pairs:
                        seen_pairs.add((i, j))
                        instances.append(
                            DpInstance(
                                sentence=text,
                                head_n1=t1.form,
                                complement_n2=t2.form,
                                label=0,
                                source="eqt_cc_by_4",
                            )
                        )
                        break
                    if tm.head == j + 1 and (i, j) not in seen_pairs:
                        seen_pairs.add((i, j))
                        instances.append(
                            DpInstance(
                                sentence=text,
                                head_n1=t1.form,
                                complement_n2=t2.form,
                                label=1,
                                source="eqt_cc_by_4",
                            )
                        )
                        break

    rng = random.Random(SEED)
    rng.shuffle(instances)
    # Balance N1 and N2 from Quranic supplement so embedded N2 recall stays sharp
    n1s = [x for x in instances if x.label == 0][: max_items // 2]
    n2s = [x for x in instances if x.label == 1][: max_items // 2]
    combined = n1s + n2s
    rng.shuffle(combined)
    return combined


class DpTorchDataset(Dataset):
    def __init__(self, items: list[DpInstance], tokenizer) -> None:
        texts = [format_sequence(x.sentence, x.head_n1, x.complement_n2) for x in items]
        self.enc = tokenizer(
            texts,
            truncation=True,
            padding="max_length",
            max_length=MAX_LEN,
            return_tensors="pt",
        )
        self.labels = torch.tensor([x.label for x in items], dtype=torch.long)

    def __len__(self) -> int:
        return len(self.labels)

    def __getitem__(self, idx: int) -> dict[str, torch.Tensor]:
        return {
            "input_ids": self.enc["input_ids"][idx],
            "attention_mask": self.enc["attention_mask"][idx],
            "token_type_ids": self.enc["token_type_ids"][idx],
            "labels": self.labels[idx],
        }


def compute_metrics(y_true: list[int], y_pred: list[int]) -> dict[str, float]:
    tp1 = sum(1 for t, p in zip(y_true, y_pred) if t == 1 and p == 1)
    fp1 = sum(1 for t, p in zip(y_true, y_pred) if t == 0 and p == 1)
    fn1 = sum(1 for t, p in zip(y_true, y_pred) if t == 1 and p == 0)
    tp0 = sum(1 for t, p in zip(y_true, y_pred) if t == 0 and p == 0)
    fp0 = sum(1 for t, p in zip(y_true, y_pred) if t == 1 and p == 0)
    fn0 = sum(1 for t, p in zip(y_true, y_pred) if t == 0 and p == 1)

    n = max(1, len(y_true))
    acc = (tp0 + tp1) / n

    p0 = tp0 / max(1, tp0 + fp0)
    r0 = tp0 / max(1, tp0 + fn0)
    f0 = 2 * p0 * r0 / max(1e-9, p0 + r0)

    p1 = tp1 / max(1, tp1 + fp1)
    r1 = tp1 / max(1, tp1 + fn1)
    f1_bin = 2 * p1 * r1 / max(1e-9, p1 + r1)

    macro_f1 = 0.5 * (f0 + f1_bin)
    n0 = sum(1 for t in y_true if t == 0)
    n1 = sum(1 for t in y_true if t == 1)
    weighted_f1 = (n0 * f0 + n1 * f1_bin) / n

    return {
        "accuracy": round(acc, 4),
        "macro_f1": round(macro_f1, 4),
        "weighted_f1": round(weighted_f1, 4),
        "binary_f1_n2": round(f1_bin, 4),
        "n1_precision": round(p0, 4),
        "n1_recall": round(r0, 4),
        "n2_precision": round(p1, 4),
        "n2_recall": round(r1, 4),
        "count": n,
    }


@torch.no_grad()
def evaluate_model(model, loader: DataLoader, device: torch.device) -> dict[str, float]:
    model.eval()
    y_true: list[int] = []
    y_pred: list[int] = []
    for batch in loader:
        logits = model(
            input_ids=batch["input_ids"].to(device),
            attention_mask=batch["attention_mask"].to(device),
            token_type_ids=batch["token_type_ids"].to(device),
        ).logits
        preds = logits.argmax(dim=-1).cpu().tolist()
        y_pred.extend(preds)
        y_true.extend(batch["labels"].tolist())
    return compute_metrics(y_true, y_pred)


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while chunk := f.read(1024 * 1024):
            h.update(chunk)
    return h.hexdigest()


def main() -> int:
    random.seed(SEED)
    np.random.seed(SEED)
    torch.manual_seed(SEED)

    device = torch.device("mps" if torch.backends.mps.is_available() else "cpu")
    print(f"[arabert-dp] Device: {device}", flush=True)

    sh_train, sh_val, sh_test = load_shormani_gold()
    pud_train, pud_val = extract_pud_dp_instances()
    eqt_train = extract_quranic_dp_instances(max_items=2400)

    # Upsample MSA human-gold Shormani + PUD instances 3x relative to Classical Arabic EQT
    train_items = sh_train * 4 + pud_train * 2 + eqt_train
    val_items = sh_val * 2 + pud_val
    rng = random.Random(SEED)
    rng.shuffle(train_items)

    print(
        f"[arabert-dp] Dataset sizes -> train: {len(train_items)} "
        f"(shormani={len(sh_train)}, pud={len(pud_train)}, eqt={len(eqt_train)}), "
        f"val: {len(val_items)}, unseen_shormani_test: {len(sh_test)}",
        flush=True,
    )

    tokenizer = AutoTokenizer.from_pretrained(BASE_MODEL)
    model = AutoModelForSequenceClassification.from_pretrained(BASE_MODEL, num_labels=2)
    model.to(device)

    train_ds = DpTorchDataset(train_items, tokenizer)
    val_ds = DpTorchDataset(val_items, tokenizer)
    test_ds = DpTorchDataset(sh_test, tokenizer)

    train_loader = DataLoader(train_ds, batch_size=BATCH_SIZE, shuffle=True)
    val_loader = DataLoader(val_ds, batch_size=BATCH_SIZE)
    test_loader = DataLoader(test_ds, batch_size=BATCH_SIZE)

    # Class-balanced cross-entropy to counter asymmetric High-Attachment bias (arXiv:2610.02529 §5)
    n0 = sum(1 for x in train_items if x.label == 0)
    n1 = sum(1 for x in train_items if x.label == 1)
    w0 = len(train_items) / (2.0 * max(1, n0))
    w1 = len(train_items) / (2.0 * max(1, n1))
    loss_fn = nn.CrossEntropyLoss(weight=torch.tensor([w0, w1], dtype=torch.float32, device=device))

    optimizer = torch.optim.AdamW(model.parameters(), lr=LR, weight_decay=WEIGHT_DECAY)
    total_steps = len(train_loader) * EPOCHS
    warmup_steps = max(1, total_steps // 10)

    def lr_lambda(step: int) -> float:
        if step < warmup_steps:
            return float(step + 1) / float(warmup_steps)
        return max(0.0, float(total_steps - step) / float(max(1, total_steps - warmup_steps)))

    scheduler = torch.optim.lr_scheduler.LambdaLR(optimizer, lr_lambda)

    best_val_wf1 = -1.0
    best_state: dict[str, torch.Tensor] | None = None

    for epoch in range(1, EPOCHS + 1):
        t0 = time.time()
        model.train()
        running_loss = 0.0
        for batch in train_loader:
            optimizer.zero_grad()
            logits = model(
                input_ids=batch["input_ids"].to(device),
                attention_mask=batch["attention_mask"].to(device),
                token_type_ids=batch["token_type_ids"].to(device),
            ).logits
            loss = loss_fn(logits, batch["labels"].to(device))
            loss.backward()
            torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
            optimizer.step()
            scheduler.step()
            running_loss += float(loss.item())

        avg_loss = running_loss / max(1, len(train_loader))
        val_metrics = evaluate_model(model, val_loader, device)
        dt = time.time() - t0
        print(
            f"[arabert-dp] Epoch {epoch}/{EPOCHS} ({dt:.1f}s) loss={avg_loss:.4f} val={val_metrics}",
            flush=True,
        )
        if val_metrics["weighted_f1"] >= best_val_wf1:
            best_val_wf1 = val_metrics["weighted_f1"]
            best_state = {k: v.detach().cpu().clone() for k, v in model.state_dict().items()}

    assert best_state is not None
    model.load_state_dict(best_state)
    test_metrics = evaluate_model(model, test_loader, device)
    print(f"[arabert-dp] Unseen Shormani gold evaluation: {test_metrics}", flush=True)

    # Export to FP32 ONNX on CPU, then dynamic int8 quantize into a single self-contained file
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    model_cpu = model.to("cpu").eval()
    fp32_onnx = OUT_DIR / "arabert_dp_fp32.onnx"
    int8_onnx = OUT_DIR / "arabert_dp_int8.onnx"
    vocab_out = OUT_DIR / "arabert_vocab.txt"

    dummy_ids = torch.tensor(
        [[2, 14107, 323, 2930, 5394, 2121, 3, 51, 189, 31, 2930, 3, 51, 234, 31, 5394, 3]],
        dtype=torch.long,
    )
    dummy_mask = torch.ones_like(dummy_ids)
    dummy_types = torch.zeros_like(dummy_ids)

    class OnnxLogitsWrapper(nn.Module):
        def __init__(self, inner: nn.Module) -> None:
            super().__init__()
            self.inner = inner

        def forward(
            self,
            input_ids: torch.Tensor,
            attention_mask: torch.Tensor,
            token_type_ids: torch.Tensor,
        ) -> torch.Tensor:
            return self.inner(
                input_ids=input_ids,
                attention_mask=attention_mask,
                token_type_ids=token_type_ids,
            ).logits

    wrapper = OnnxLogitsWrapper(model_cpu).eval()
    print(f"[arabert-dp] Exporting FP32 ONNX -> {fp32_onnx}", flush=True)
    torch.onnx.export(
        wrapper,
        (dummy_ids, dummy_mask, dummy_types),
        str(fp32_onnx),
        input_names=["input_ids", "attention_mask", "token_type_ids"],
        output_names=["logits"],
        dynamic_axes={
            "input_ids": {0: "batch", 1: "seq"},
            "attention_mask": {0: "batch", 1: "seq"},
            "token_type_ids": {0: "batch", 1: "seq"},
            "logits": {0: "batch"},
        },
        opset_version=17,
        dynamo=False,
    )

    # Fold any external data into single ONNX protobuf if needed before quantization
    import onnx
    from onnxruntime.quantization import QuantType, quantize_dynamic

    onnx_model = onnx.load(str(fp32_onnx), load_external_data=True)
    onnx.save_model(onnx_model, str(fp32_onnx), save_as_external_data=False)
    for ext in OUT_DIR.glob("arabert_dp_fp32.onnx*"):
        if ext != fp32_onnx:
            ext.unlink(missing_ok=True)

    print(f"[arabert-dp] Dynamic int8 quantizing -> {int8_onnx}", flush=True)
    quantize_dynamic(
        model_input=str(fp32_onnx),
        model_output=str(int8_onnx),
        weight_type=QuantType.QInt8,
    )
    fp32_onnx.unlink(missing_ok=True)

    # Save exact 64,000-line WordPiece vocab.txt directly from HF Hub cache
    from huggingface_hub import hf_hub_download

    vocab_out.write_bytes(Path(hf_hub_download(BASE_MODEL, "vocab.txt")).read_bytes())

    # Verify ONNX Runtime int8 inference on the unseen test split
    import onnxruntime as ort

    sess = ort.InferenceSession(str(int8_onnx), providers=["CPUExecutionProvider"])
    ort_preds: list[int] = []
    ort_true: list[int] = []
    for item in sh_test:
        seq = format_sequence(item.sentence, item.head_n1, item.complement_n2)
        enc = tokenizer(seq, truncation=True, max_length=MAX_LEN, return_tensors="np")
        logits = sess.run(
            ["logits"],
            {
                "input_ids": enc["input_ids"].astype(np.int64),
                "attention_mask": enc["attention_mask"].astype(np.int64),
                "token_type_ids": enc["token_type_ids"].astype(np.int64),
            },
        )[0][0]
        ort_preds.append(int(np.argmax(logits)))
        ort_true.append(item.label)
    int8_metrics = compute_metrics(ort_true, ort_preds)
    print(f"[arabert-dp] Verified int8 ONNX Runtime unseen evaluation: {int8_metrics}", flush=True)

    meta = {
        "paper": "arXiv:2610.02529 (Damom, Shormani et al., Oct 2026)",
        "base_model": BASE_MODEL,
        "format": "S [SEP] N1: cN1 [SEP] N2: cN2",
        "max_length": MAX_LEN,
        "labels": {
            "0": "N1 (High / Head / VP Attachment)",
            "1": "N2 (Low / Embedded / NP Attachment)",
        },
        "licenses": {
            "base_model": "Apache-2.0",
            "shormani_dp_gold": "CC BY 4.0",
            "ud_arabic_pud": "CC BY-SA 3.0",
            "extended_quranic_treebank": "MIT / CC BY 4.0 / GPL",
        },
        "onnx_file": {
            "name": int8_onnx.name,
            "size_bytes": int8_onnx.stat().st_size,
            "sha256": sha256_file(int8_onnx),
        },
        "vocab_file": {
            "name": vocab_out.name,
            "size_bytes": vocab_out.stat().st_size,
            "sha256": sha256_file(vocab_out),
        },
        "fp32_test_metrics": test_metrics,
        "int8_test_metrics": int8_metrics,
    }
    meta_out = REPO_ROOT / "data_pipeline" / "syntax" / "models" / "ar" / "arabert_dp_meta.json"
    meta_out.write_text(json.dumps(meta, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    (OUT_DIR / "arabert_dp_meta.json").write_text(
        json.dumps(meta, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(
        f"[arabert-dp] DONE: {int8_onnx} ({int8_onnx.stat().st_size / (1024 * 1024):.2f} MB), "
        f"sha256={meta['onnx_file']['sha256'][:16]}...",
        flush=True,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
