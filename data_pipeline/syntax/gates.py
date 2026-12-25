"""Hard gates for the syntax component (SPEC.md §Syntactic Analysis).

These are the non-negotiable thresholds from the approved design. `export.py`
refuses to emit a syntax.bin that violates them; `verify_pack.py` re-asserts
them against the shipped component so a regressed rebuild fails the build.
"""

from __future__ import annotations

# Dev-set UAS floor per pilot language, on the frozen dev split, with word classes and
# features taken from the engine (engine_features.py), never from the treebank columns.
#
# `de` history: 92.0 in the S1 design; 85.0 on 2026-12-22, set from 85.78 measured with the
# treebank's hand-corrected columns, while the app itself scored about 50; 82.0 with
# maintainer approval on 2026-12-23, set from 83.35 measured with engine inputs.
# `en` history: 94.0 in the S1 design, a figure for treebank inputs that was never measured;
# 82.0 with maintainer approval on 2026-12-25, set from 83.41 measured with engine inputs.
# `fa`: 85.0 with maintainer approval on 2026-12-25, set from 86.55 measured with engine inputs.
# `ar` dates from the S1 design and is met with engine inputs.
UAS_THRESHOLD: dict[str, float] = {
    "de": 82.0,
    "en": 82.0,
    "ar": 85.0,
    "fa": 85.0,
}

# syntax.bin size cap per language (design: <= 1 MB int8 model).
MAX_SYNTAX_BIN_BYTES = 1 * 1024 * 1024

# int8 quantization accuracy budget (design: hard 0.5 pt ceiling).
MAX_QUANT_UAS_DROP = 0.5

# Binary format identity (must match crates/morph-core/src/syntax/format.rs).
SYNTAX_MAGIC = b"POPSYN1\0"
SYNTAX_FORMAT_VERSION = 1

# Per-language architecture (S1: de). Envelope fixed by the design; see the
# documented deviation note in SPEC.md (single-layer BiLSTM + factorized
# bilinear scorers, chosen to satisfy the <= 5 ms syntax / 10 ms CI-guard
# latency gates AND the de.pack size budget).
#
# Capacity (engine inputs, GSD+HDT pool, frozen GSD dev, seed 20261221):
#   hidden 64 / emb 32: UAS 82.88, LAS 76.07 (891K params)
#   hidden 96 / emb 24: UAS 83.32, LAS 76.64 (767K params)  <- shipped
# Both had levelled off when training stopped.
ARCHITECTURE: dict[str, dict[str, float]] = {
    "en": {
        "seq_len_cap": 128,
        "window": 15,
        "hidden": 128,
        "emb_dim": 24,
        "char_buckets": 25000,
        "upos_dim": 18,
        "feats_dim": 6,
        "input_dim": 48,
        "n_offsets": 31,
        "dropout": 0.4,
        "input_dropout": 0.2,
        "word_dropout": 0.15,
    },
    "fa": {
        "seq_len_cap": 128,
        "window": 15,
        "hidden": 128,
        "emb_dim": 24,
        "char_buckets": 25000,
        "upos_dim": 18,
        "feats_dim": 6,
        "input_dim": 48,
        "n_offsets": 31,
        "dropout": 0.33,
        "input_dropout": 0.1,
        "word_dropout": 0.1,
    },
    "de": {
        "seq_len_cap": 128,
        "window": 15,
        "hidden": 96,  # per LSTM direction; arc input = 2 * hidden
        "emb_dim": 24,
        "char_buckets": 25000,
        "upos_dim": 18,
        "feats_dim": 6,
        "input_dim": 48,  # emb_dim + upos_dim + feats_dim
        "n_offsets": 31,  # 0 = root/none, 1..15 = +d, 16..30 = -d
        "dropout": 0.2,  # encoder dropout probability (p)
    },
    # As `de`, plus the reading chosen for the sentence (31 bits), which carries the case.
    # The treebank is small, so dropout matters most (tuning chapters, 14 to 20 epochs):
    #   hidden 96, dropout 0.33 only: UAS 83.82    hidden 96, all three: 85.87
    #   hidden 128, all three: 86.33  <- shipped
    "ar": {
        "seq_len_cap": 128,
        "window": 15,
        "hidden": 128,
        "emb_dim": 24,
        "char_buckets": 25000,
        "upos_dim": 18,
        "feats_dim": 37,
        "input_dim": 79,
        "n_offsets": 31,
        "dropout": 0.5,
        "input_dropout": 0.4,
        "word_dropout": 0.3,
    },
}
