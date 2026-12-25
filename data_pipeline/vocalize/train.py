"""Train the Arabic vowelling model.

The dictionary lists the marked forms a word can have, case endings included. A one-layer
BiLSTM reads the unmarked sentence and scores those forms, so the model chooses but never
invents. Words missing from the dictionary (mostly names) use forms seen in the training text.

    cargo build --release -p morph-cli
    data_pipeline/.venv/bin/python -m data_pipeline.vocalize.train
"""

from __future__ import annotations

import argparse
import json
import random
import subprocess
import time
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import torch
from torch import nn

from data_pipeline.vocalize.corpus import Token, bare, heard, read
from data_pipeline.vocalize.datasets import text

REPO = Path(__file__).resolve().parents[2]
CACHE = REPO / "data_pipeline" / ".cache" / "ar" / "tashkeela-fadel"
CLI = REPO / "target" / "release" / "morph-cli"
WORD_BUCKETS, FORM_BUCKETS, FORM_FEATURES = 1 << 15, 1 << 16, 6
DIM, HIDDEN = 64, 96
MIN_ATTESTED = 3
SEED = 20261224


def bucket(parts: list[str], buckets: int) -> int:
    """Mirror of `bucket` in `crates/morph-core/src/vocalize/features.rs`."""
    h = 0xCBF29CE484222325
    for byte in b"".join(p.encode() + b"|" for p in parts):
        h = (h ^ byte) * 0x100000001B3 & 0xFFFFFFFFFFFFFFFF
    return (h ^ (h >> 32)) % buckets


GAPS = {c: bucket(["g", c], WORD_BUCKETS) for c in ".,:0("}


def gap_id(gap: str) -> int:
    """Mirror of `gap_feature`; -1 when there is only space."""
    gap = gap.strip()
    if not gap:
        return -1
    c = gap[-1]
    name = "." if c in ".!?؟۔" else "," if c in "،,؛;" else c if c == ":" else "0" if c.isnumeric() else "("
    return GAPS[name]


def ask_engine(words: list[str], attested: dict[str, list[str]], workers: int = 8) -> list[dict]:
    lines = ["\t".join([w, *attested.get(w, [])]) for w in words]

    def ask(shard: list[str]) -> list[str]:
        run = subprocess.run([str(CLI), "vowel-candidates", "--packs", str(REPO / "packs")],
                             input="\n".join(shard) + "\n", capture_output=True, text=True, check=True)
        return run.stdout.splitlines()

    with ThreadPoolExecutor(workers) as pool:
        parts = list(pool.map(ask, [lines[i::workers] for i in range(workers)]))
    return [json.loads(parts[i % workers][i // workers]) for i in range(len(words))]


def find_attested(train: list[list[Token]], words: list[str], answers: list[dict]) -> dict[str, list[str]]:
    """Forms the dictionary lacks but the training text repeats, commonest first."""
    known = {w: {heard(f[0]) for f in a["forms"]} for w, a in zip(words, answers)}
    seen: dict[tuple[str, str], Counter] = defaultdict(Counter)
    for line in train:
        for t in line:
            if t.is_marked:
                seen[bare(t.marked), heard(t.marked)][t.marked] += 1
    out: dict[str, list[tuple[int, str]]] = defaultdict(list)
    for (word, sound), forms in seen.items():
        count = sum(forms.values())
        if count >= MIN_ATTESTED and sound not in known[word]:
            out[word].append((count, forms.most_common(1)[0][0]))
    return {w: [f for _, f in sorted(v, key=lambda x: (-x[0], x[1]))] for w, v in out.items()}


class Lexicon:
    """Per word type: input ids and candidate forms, as flat arrays."""

    def __init__(self, words: list[str], answers: list[dict]):
        self.index = {w: i for i, w in enumerate(words)}
        self.word = [np.array(a["word"], np.int64) for a in answers]
        self.classes = [np.array(a["classes"], np.int64) for a in answers]
        self.forms = [np.array([f[1] for f in a["forms"]], np.int64).reshape(-1, FORM_FEATURES) for a in answers]
        self.score = [np.array([f[2] for f in a["forms"]], np.float32) for a in answers]
        self.marked = [[f[0] for f in a["forms"]] for a in answers]
        self.sound = [[heard(m) for m in ms] for ms in self.marked]


class Vocalizer(nn.Module):
    def __init__(self):
        super().__init__()
        self.words = nn.EmbeddingBag(WORD_BUCKETS, DIM, mode="sum")
        self.lstm = nn.LSTM(DIM, HIDDEN, batch_first=True, bidirectional=True)
        self.query = nn.Linear(2 * HIDDEN, DIM)
        self.forms = nn.EmbeddingBag(FORM_BUCKETS, DIM, mode="sum")
        self.form_bias = nn.EmbeddingBag(FORM_BUCKETS, 1, mode="sum")
        self.prior = nn.Parameter(torch.tensor(4.0))
        self.drop = nn.Dropout(0.25)
        nn.init.normal_(self.words.weight, std=0.1)
        nn.init.normal_(self.forms.weight, std=0.1)
        nn.init.zeros_(self.form_bias.weight)

    def forward(self, b: dict) -> torch.Tensor:
        """Score of every candidate form in the batch, flat."""
        x = self.words(b["in_ids"], b["in_off"], per_sample_weights=b["in_w"])
        grid = x.new_zeros(b["n"] * b["t"], DIM).index_copy(0, b["slot"], x).view(b["n"], b["t"], DIM)
        h, _ = self.lstm(self.drop(grid))
        q = self.query(self.drop(h.reshape(b["n"] * b["t"], -1)))[b["slot"]]
        e = self.forms(b["f_ids"])
        return (q[b["f_tok"]] * e).sum(1) + self.form_bias(b["f_ids"]).squeeze(1) + self.prior * b["f_score"]


def collate(lines: list[list[Token]], lex: Lexicon, device: str) -> dict:
    t = max(map(len, lines))
    in_ids, in_w, in_off, slot = [], [], [], []
    f_ids, f_tok, f_score, f_gold, sizes = [], [], [], [], []
    at = tok = 0
    for r, line in enumerate(lines):
        for c, token in enumerate(line):
            i = lex.index[bare(token.marked)]
            word, classes, gap = lex.word[i], lex.classes[i], gap_id(token.gap)
            ids = [word, classes] + ([np.array([gap])] if gap >= 0 else [])
            in_ids += ids
            in_w += [np.ones(len(word), np.float32), np.full(len(classes), 1 / max(1, len(classes)), np.float32)]
            in_w += [np.ones(1, np.float32)] if gap >= 0 else []
            in_off.append(at)
            at += sum(map(len, ids))
            slot.append(r * t + c)
            n = len(lex.marked[i])
            if n:
                f_ids.append(lex.forms[i])
                f_score.append(lex.score[i])
                f_tok.append(np.full(n, tok))
                sound = heard(token.marked) if token.is_marked else None
                f_gold.append(np.array([s == sound for s in lex.sound[i]]))
            sizes.append(n)
            tok += 1
    to = lambda a, d=None: torch.from_numpy(np.asarray(a, d)).to(device)
    return dict(n=len(lines), t=t, tokens=tok, in_ids=to(np.concatenate(in_ids)), in_w=to(np.concatenate(in_w)),
                in_off=to(in_off, np.int64), slot=to(slot, np.int64), f_ids=to(np.concatenate(f_ids)),
                f_tok=to(np.concatenate(f_tok), np.int64), f_score=to(np.concatenate(f_score)),
                f_gold=to(np.concatenate(f_gold)), sizes=sizes)


def loss_of(scores: torch.Tensor, b: dict) -> torch.Tensor:
    """-log P(any analysis that sounds like the text), over words where one exists."""
    n = b["tokens"]
    top = scores.new_full((n,), -1e9).scatter_reduce(0, b["f_tok"], scores.detach(), "amax")
    e = torch.exp(scores - top[b["f_tok"]])
    total = e.new_zeros(n).index_add(0, b["f_tok"], e)
    gold = e.new_zeros(n).index_add(0, b["f_tok"], e * b["f_gold"])
    has = scores.new_zeros(n).index_add(0, b["f_tok"], b["f_gold"].float()) > 0
    return -(torch.log(gold[has] + 1e-9) - torch.log(total[has])).mean()


def batches(lines: list[list[Token]], budget: int, rng: random.Random | None):
    order = sorted(range(len(lines)), key=lambda i: len(lines[i]) + (rng.random() * 8 if rng else 0))
    groups, group = [], []
    for i in order:
        if group and (len(group) + 1) * len(lines[i]) > budget:
            groups.append(group)
            group = []
        group.append(i)
    groups.append(group)
    if rng:
        rng.shuffle(groups)
    for g in groups:
        yield [lines[i] for i in g]


@torch.no_grad()
def evaluate(model: Vocalizer, lines: list[list[Token]], lex: Lexicon, device: str) -> dict[str, float]:
    """Word error rate, with and without the ending. Unknown words count as wrong."""
    model.eval()
    n = wrong = wrong_stem = missing = 0
    for group in batches(lines, 6000, None):
        b = collate(group, lex, device)
        scores = model(b).cpu().numpy()
        at = 0
        for token, size in zip((t for line in group for t in line), b["sizes"]):
            i = lex.index[bare(token.marked)]
            part = scores[at : at + size]
            at += size
            if not token.is_marked:
                continue
            n += 1
            gold = heard(token.marked)
            if not size:
                missing += 1
                wrong += 1
                wrong_stem += 1
                continue
            p = np.exp(part - part.max())
            mass: dict[str, float] = defaultdict(float)
            for s, v in zip(lex.sound[i], p):
                mass[s] += v
            guess = max(mass, key=mass.get)
            wrong += guess != gold
            wrong_stem += guess.rstrip("\u064b\u064c\u064d\u064e\u064f\u0650\u0651") != gold.rstrip(
                "\u064b\u064c\u064d\u064e\u064f\u0650\u0651")
    model.train()
    return dict(words=n, wer=100 * wrong / n, wer_no_ending=100 * wrong_stem / n, unknown=100 * missing / n)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--epochs", type=int, default=8)
    ap.add_argument("--device", default="mps" if torch.backends.mps.is_available() else "cpu")
    ap.add_argument("--limit", type=int)
    ap.add_argument("--out", type=Path, default=CACHE / "model.pt")
    args = ap.parse_args()
    torch.manual_seed(SEED)
    rng = random.Random(SEED)

    train, val, test = (read(text(s)) for s in ("train", "val", "test"))
    train = train[: args.limit]
    # Long lines are cut so that batches stay even; the app caps sentences at 128 words too.
    train = [line[i : i + 96] for line in train for i in range(0, len(line), 96)]
    words = sorted({bare(t.marked) for part in (train, val, test) for line in part for t in line})
    start = time.time()
    attested = find_attested(train, words, ask_engine(words, {}))
    lex = Lexicon(words, ask_engine(words, attested))
    print(f"{len(words)} word types, {sum(map(len, attested.values()))} attested forms, {time.time() - start:.0f}s", flush=True)

    model = Vocalizer().to(args.device)
    opt = torch.optim.AdamW(model.parameters(), lr=3e-3, weight_decay=1e-4)
    # Fixed groups, reshuffled every epoch, so that the schedule knows its length.
    plan = list(batches(train, 4096, rng))
    sched = torch.optim.lr_scheduler.OneCycleLR(opt, 3e-3, total_steps=len(plan) * args.epochs, pct_start=0.1)
    best = 100.0
    for epoch in range(args.epochs):
        start, total, steps = time.time(), 0.0, 0
        rng.shuffle(plan)
        for group in plan:
            b = collate(group, lex, args.device)
            loss = loss_of(model(b), b)
            opt.zero_grad()
            loss.backward()
            nn.utils.clip_grad_norm_(model.parameters(), 1.0)
            opt.step()
            sched.step()
            steps += 1
            if steps % 50 == 0:
                total += loss.item()
            if steps % 200 == 0:
                print(f"  {steps}/{len(plan)} loss {total / (steps // 50):.3f} {time.time() - start:.0f}s", flush=True)
        result = evaluate(model, val, lex, args.device)
        print(f"epoch {epoch + 1}: val {result} {time.time() - start:.0f}s", flush=True)
        if result["wer"] < best:
            best = result["wer"]
            torch.save({"state": model.state_dict(), "attested": attested, "val": result}, args.out)
    model.load_state_dict(torch.load(args.out)["state"])
    print("test", evaluate(model, test, lex, args.device))


if __name__ == "__main__":
    main()
