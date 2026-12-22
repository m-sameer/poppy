"""Generate a random-model parity fixture for the Rust inference tests.

Produces in <out_dir>:
    rand.syntax.bin  — random int8 model (deterministic LCG, not torch RNG)
    x.json           — per-sentence f32 feature matrices (canonical features)
    parses.json      — NumpyParser head/relation output for those matrices

The random weights are deliberately untrained: they exercise the inference
machinery (LSTM gate arithmetic, bilinear arc scores, out-of-window masking,
cycle repair, per-label relation head) independent of model quality.

Usage:
    data_pipeline/.venv/bin/python -m data_pipeline.syntax.make_parity_fixture <out_dir>
    SYNTAX_PARITY_DIR=<out_dir> cargo test -p morph-core parity
"""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path

import numpy as np

from data_pipeline.syntax import export as E
from data_pipeline.syntax import format as fmt
from data_pipeline.syntax.features import UPOS_INDEX, char_buckets, coarse_bits_from_feats

ARCH = {
    "seq_len_cap": 16,
    "window": 3,
    "hidden": 8,
    "emb_dim": 4,
    "char_buckets": 25000,  # must equal features.CHAR_BUCKETS (FNV mod space)
    "upos_dim": 14,  # covers NOUN..PUNCT in UPOS_ORDER (0..13)
    "feats_dim": 6,
    "input_dim": 24,
    "n_offsets": 7,
}
LABELS = ["root", "case", "det", "nsubj", "obl"]


class LCG:
    """Deterministic 64-bit LCG (constants from Numerical Recipes)."""

    def __init__(self, seed: int):
        self.s = seed % (1 << 64)

    def next31(self) -> float:
        self.s = (self.s * 6_364_136_223_846_793_005 + 1_442_695_040_888_963_407) % (1 << 64)
        return (self.s >> 33) / float(1 << 31)

    def normal(self) -> float:
        while True:
            u1 = self.next31()
            if u1 > 0:
                break
        u2 = self.next31()
        return math.sqrt(-2.0 * math.log(u1)) * math.cos(2.0 * math.pi * u2)


# (surface, upos, feats) tuples; lengths 2..20 (last one hits the 16 cap).
SENTENCES: list[list[tuple[str, str, str]]] = [
    [("Die", "DET", "Def=art"), ("Katze", "NOUN", "Case=Nom|Gender=Fem|Number=Sing")],
    [
        ("Der", "DET", "Def=art"),
        ("Mann", "NOUN", "Case=Nom|Gender=Masc|Number=Sing"),
        ("schläft", "VERB", "Mood=Ind|Tense=Pres|VerbForm=Fin"),
    ],
    [
        ("ARBEIT", "NOUN", "Case=Nom|Number=Sing"),
        ("über", "ADP", ""),
        ("mütig", "ADJ", "Degree=Pos"),
        ("x", "PROPN", ""),
        ("Großartig", "ADJ", "Degree=Pos"),
    ],
    [
        ("Die", "DET", "Def=art"),
        ("übermütige", "ADJ", "Case=Nom|Degree=Pos|Gender=Fem|Number=Sing"),
        ("Arbeitsvertragsprüfung", "NOUN", "Case=Nom|Number=Sing"),
        ("ist", "AUX", "Mood=Ind|Tense=Pres|VerbForm=Fin"),
        ("heute", "ADV", ""),
        ("nicht", "PART", ""),
        ("zu", "ADP", ""),
        ("verschieben", "VERB", "VerbForm=Inf"),
        ("gewesen", "VERB", "Tense=Past|VerbForm=Part"),
        ("worden", "PART", ""),
        ("—", "PUNCT", ""),
        ("wahrlich", "ADV", ""),
    ],
    [
        (f"Token{i}", "NOUN" if i % 2 == 0 else "VERB", "Case=Acc" if i % 3 == 0 else "")
        for i in range(20)
    ],
]


def _cands(logits: np.ndarray, tn: int) -> list[int]:
    W = ARCH["window"]
    out = []
    for i in range(tn):
        c = int(logits[i].argmax())
        if c == 0:
            out.append(0)
        elif c <= W:
            out.append(i + c + 1)
        else:
            out.append(i - (c - W) + 1)
    return out


def x_row(form: str, upos: str, feats: str, char_w: np.ndarray, arch: dict) -> np.ndarray:
    row = np.zeros(arch["input_dim"], np.float32)
    u = UPOS_INDEX.get(upos)
    if u is not None:
        row[arch["emb_dim"] + u] = 1.0
    for f, b in enumerate(coarse_bits_from_feats(feats)):
        if b:
            row[arch["emb_dim"] + arch["upos_dim"] + f] = 1.0
    for b in char_buckets(form):
        row[: arch["emb_dim"]] += char_w[b]
    return row


def main(out_dir: Path) -> int:
    out_dir.mkdir(parents=True, exist_ok=True)
    lcg = LCG(20261222)
    counts = fmt.tensor_counts(ARCH, len(LABELS))
    flat: dict[str, list[float]] = {}
    for name, cnt in counts:
        flat[name] = [lcg.normal() for _ in range(cnt)]

    sbin_tensors: dict[str, bytes] = {}
    scales: list[float] = []
    for name in fmt.TENSOR_NAMES:
        b, s = fmt.quantize_per_tensor(flat[name])
        sbin_tensors[name] = b
        scales.append(s)

    bin_path = out_dir / "rand.syntax.bin"
    fmt.write_syntax_bin(
        bin_path,
        lang="de",
        arch=ARCH,
        labels=LABELS,
        train_seed=20261222,
        scales=scales,
        tensors=sbin_tensors,
    )

    sbin = fmt.parse_syntax_file(bin_path)
    pars = E.NumpyParser(ARCH, LABELS, E.dequant_tensors(sbin))

    sents_x: list = []
    parses_out: list = []
    debug_out: list = []
    for sent in SENTENCES:
        toks = sent[: ARCH["seq_len_cap"]]
        X = np.stack([x_row(f, u, fe, pars.char_w, ARCH) for f, u, fe in toks])
        sents_x.append(X.tolist())
        parse, logits, _ = pars.parse_sentence(X)
        parses_out.append([{"head": int(h), "relation": r} for h, r in parse])
        H = pars.encode(X)
        tn = X.shape[0]
        A = H @ pars.head_W
        P = H @ pars.head_u
        Q = H @ pars.head_v
        debug_out.append(
            {
                "H": H.tolist(),
                "logits": logits.tolist(),
                "class": [int(c) for c in logits.argmax(axis=1).tolist()],
                "pre_head": [int(cand) for cand in _cands(logits, tn)],
            }
        )

    (out_dir / "x.json").write_text(json.dumps({"sents": sents_x}), encoding="utf-8")
    (out_dir / "parses.json").write_text(json.dumps(parses_out), encoding="utf-8")
    (out_dir / "debug.json").write_text(json.dumps(debug_out), encoding="utf-8")
    print(f"[parity] fixture written to {out_dir}")
    print(f"[parity] sentences: {[len(s) for s in sents_x]}")
    for s, p in zip(sents_x, parses_out):
        print(f"[parity]   Tn={len(s)}: " + " ".join(f"{a['head']}" for a in p))
    return 0


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print(f"usage: {sys.argv[0]} <out_dir>", file=sys.stderr)
        raise SystemExit(2)
    raise SystemExit(main(Path(sys.argv[1])))
