"""Write the trained vowelling model as `vocalize.bin` (int8) plus its metadata.

The layout is documented in `crates/morph-core/src/vocalize/model.rs`.

    data_pipeline/.venv/bin/python -m data_pipeline.vocalize.export
"""

from __future__ import annotations

import hashlib
import json
import struct
from pathlib import Path
from typing import TYPE_CHECKING

import numpy as np

from data_pipeline.vocalize.corpus import bare, read
from data_pipeline.vocalize.datasets import SPLITS, text
from data_pipeline.vocalize.engine import CACHE, DIM, FORM_BUCKETS, HIDDEN, SEED, WORD_BUCKETS, ask_engine, bucket

if TYPE_CHECKING:
    import torch

MODEL_DIR = Path(__file__).resolve().parent / "models" / "ar"
MAGIC = b"POPVOC1\0"
# Below this confidence a choice is shown as doubtful; see `data_pipeline/vocalize/score.py`.
UNCERTAIN_BELOW = 0.85
# How fast the dictionary's ranking gains weight as the share of unfamiliar words passes a point.
# Tuned on the even sentences of UD Arabic-PUD (news and Wikipedia).
PRIOR_RISE, PRIOR_RISE_FROM = 2000.0, 0.1
SEEN_BITS = 1 << 20
TENSORS = (
    "words.weight",
    "lstm.weight_ih_l0", "lstm.bias_ih_l0", "lstm.weight_hh_l0", "lstm.bias_hh_l0",
    "lstm.weight_ih_l0_reverse", "lstm.bias_ih_l0_reverse", "lstm.weight_hh_l0_reverse", "lstm.bias_hh_l0_reverse",
    "query.weight", "query.bias",
    "forms.weight", "form_bias.weight",
)  # fmt: skip


def quantize(values: np.ndarray) -> bytes:
    scale = float(np.abs(values).max()) / 127 or 1.0
    q = np.clip(np.round(values / scale), -127, 127).astype(np.int8)
    return struct.pack("<If", q.size, scale) + q.tobytes()


def seen_filter(words: set[str]) -> bytes:
    """Bloom filter; mirror of `seen_bits` in `crates/morph-core/src/vocalize/features.rs`."""
    bits = np.zeros(SEEN_BITS, np.uint8)
    bits[[bucket(["seen", n, w], SEEN_BITS) for w in words for n in "0123"]] = 1
    return np.packbits(bits, bitorder="little").tobytes()


def write_model(state: dict[str, "torch.Tensor"], attested: dict[str, list[str]], words: set[str]) -> bytes:
    sizes = struct.pack("<4I", DIM, HIDDEN, WORD_BUCKETS, FORM_BUCKETS)
    out = [MAGIC, sizes, struct.pack("<4f", float(state["prior"]), UNCERTAIN_BELOW, PRIOR_RISE, PRIOR_RISE_FROM)]
    for name in TENSORS:
        values = state[name].cpu().numpy().astype(np.float32)
        # The engine multiplies row vectors: one row per context value.
        out.append(quantize((values.T if name == "query.weight" else values).ravel()))
    listed = "\n".join("\t".join([word, *forms]) for word, forms in sorted(attested.items())).encode()
    return b"".join([*out, struct.pack("<I", len(listed)), listed, seen_filter(words)])


def main() -> None:
    import torch

    saved = torch.load(CACHE / "model.pt", map_location="cpu")
    words = sorted(saved["attested"])
    # The engine puts these forms in its own spelling conventions.
    answers = ask_engine(words, saved["attested"])
    attested = {w: [f[0] for f in a["forms"][-len(saved["attested"][w]) :]] for w, a in zip(words, answers)}
    data = write_model(saved["state"], attested, {bare(t.marked) for line in read(text("train")) for t in line})
    MODEL_DIR.mkdir(parents=True, exist_ok=True)
    (MODEL_DIR / "vocalize.bin").write_bytes(data)
    meta = {
        "format": 1,
        "language": "ar",
        "train_seed": SEED,
        "attested_forms": sum(map(len, attested.values())),
        "uncertain_below": UNCERTAIN_BELOW,
        "val_float": saved["val"],
        "splits_sha256": {s: spec.sha256 for s, spec in SPLITS.items()},
    }
    path = MODEL_DIR / "vocalize_meta.json"
    path.write_text(json.dumps({"sha256": hashlib.sha256(data).hexdigest(), "pack_meta": meta}, indent=2) + "\n")
    print(f"{MODEL_DIR / 'vocalize.bin'}: {len(data) / 1e6:.2f} MB, {meta['attested_forms']} attested forms")


if __name__ == "__main__":
    main()
