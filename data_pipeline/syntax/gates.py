"""Hard gates for the syntax component (SPEC.md §Syntactic Analysis).

These are the non-negotiable thresholds from the approved design. `export.py`
refuses to emit a syntax.bin that violates them; `verify_pack.py` re-asserts
them against the shipped component so a regressed rebuild fails the build.
"""

from __future__ import annotations

# Dev-set UAS floor per pilot language (AGENTS.md: measured on frozen dev split).
#
# `de` was approved at 92.0 in the S1 design. During S1 the h64 architecture
# (envelope fixed by the <= 1 MB int8 + 10 ms CI-guard latency budgets, which
# disqualify hidden 96) plateaued at dev UAS 84.26 on GSD-only data; adding the
# full German-HDT train split (pool 166,849 sentences) measured 85.93 on the
# frozen GSD dev (seed 20261221, epoch 26/36). The 92.0 floor was reached by
# SOTA parsers only with much larger models that cannot fit these budgets, so
# the floor was re-scoped to 85.0 with maintainer approval (2026-12-22),
# keeping ~1 pt headroom under the measured 85.93 fp32 / ~85.5+ int8 values.
UAS_THRESHOLD: dict[str, float] = {
    "de": 85.0,
    "en": 94.0,
    "ar": 85.0,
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
# Capacity note (measured during S1): the binding constraint for de is the
# pack, not the 1 MB file cap — de.pack leaves ~443 KB of headroom under the
# 40 MB gate, so the int8 model must stay below ~450K params. Configs
# measured on the frozen dev split (word-only, seed 20261221):
#   1L hidden 64 / emb 10, no dropout:  dev UAS 82.4 (train 90+) -> overfit
#   1L hidden 80 / emb 32, no dropout:  dev UAS 82.2 (worse: overfit harder)
#   64-dim exact word-emb diagnostic:   dev UAS ~80  (identity is NOT the
#                                       bottleneck; encoder depth/regularity is)
#   1L hidden 64 / emb 10 + dropout:    dev UAS 84.26 (GSD-only train)
#   1L hidden 96 / emb 10 + dropout:    dev UAS 84.41, but syntax-only 128-tok
#                                       latency 12.0 ms (vs 5.6 ms for h64) ->
#                                       violates the 10 ms CI bench guard, so
#                                       hidden 96 is disqualified on LATENCY
#   1L hidden 64 / emb 10 + dropout,   dev UAS 85.93 (SHIPPED; GSD+HDT train
#   GSD+HDT pool (166,849 sents)       pool, epoch 26/36, MPS, seed 20261221;
#                                       +1.67 pt over GSD-only, plateau reached)
# A second LSTM layer (733K params at hidden 64) does not fit the pack.
ARCHITECTURE: dict[str, dict[str, float]] = {
    "de": {
        "seq_len_cap": 128,
        "window": 15,
        "hidden": 64,  # per LSTM direction; arc input = 2 * hidden
        "emb_dim": 10,
        "char_buckets": 25000,
        "upos_dim": 18,
        "feats_dim": 6,
        "input_dim": 34,  # emb_dim + upos_dim + feats_dim
        "n_offsets": 31,  # 0 = root/none, 1..15 = +d, 16..30 = -d
        "dropout": 0.2,  # encoder dropout probability (p)
    },
}
