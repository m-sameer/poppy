"""Canonical feature mapping for the syntax parser (MUST match Rust exactly).

crates/morph-core/src/syntax/features.rs is the Rust mirror of this module.
Any change here requires a matching change there (guarded by the reference
vector test in `cargo test` and `test_syntax_export.py`).

Per-token feature vector (length `input_dim` = 34 for the de arch):
    [0:10]  char embedding sum (3-5 grams, FNV-1a 64 mod 25000, unique-gram sum)
    [10:28] UPOS set: every class the engine finds for the word (18, order below)
    [28:34] coarse morphology bits (6, presence-encoded)
"""

from __future__ import annotations

# UPOS class order (UD v2: 18 tags; spacepunct is v1-only and never used here).
UPOS_ORDER: tuple[str, ...] = (
    "NOUN",
    "VERB",
    "ADJ",
    "ADV",
    "ADP",
    "AUX",
    "CCONJ",
    "DET",
    "INTJ",
    "NUM",
    "PART",
    "PRON",
    "PROPN",
    "PUNCT",
    "S",
    "SCONJ",
    "SYM",
    "X",
)
UPOS_INDEX: dict[str, int] = {t: i for i, t in enumerate(UPOS_ORDER)}

# Coarse feature bits (presence of the feature on the token, 6 bits).
# Set when the UniMorph tags of any reading of the word intersect the bit's tag set.
# Training reads the same bits from the engine (engine_features.py), written "<name>=1".
COARSE_FEATURES: tuple[tuple[str, tuple[str, ...]], ...] = (
    ("Num", ("SG", "PL")),
    ("Case", ("NOM", "ACC", "GEN", "DAT")),
    ("Gender", ("FEM", "MASC", "NEUT")),
    ("Tense", ("PAST", "PRES", "FUT")),
    ("Person", ("1", "2", "3")),
    ("Politeness", ("FORMAL", "INFORMAL")),
)

# Char n-gram bucketing: grams of n=3..5 over ("\x01" + lower(surface) + "\x02"),
# hashed with FNV-1a 64 over UTF-8 bytes, mod CHAR_BUCKETS. A token's embedding
# is the SUM of its UNIQUE bucket embeddings (order-independent).
NGRAM_MIN = 3
NGRAM_MAX = 5
CHAR_BUCKETS = 25000
_PAD_L = "\x01"
_PAD_R = "\x02"

_FNV_OFFSET = 0xCBF29CE484222325
_FNV_PRIME = 0x100000001B3
_U64 = 0xFFFFFFFFFFFFFFFF


def fnv1a_64(data: bytes) -> int:
    """FNV-1a 64-bit (deterministic across languages/versions)."""
    h = _FNV_OFFSET
    for b in data:
        h ^= b
        h = (h * _FNV_PRIME) & _U64
    return h


def char_buckets(surface: str) -> list[int]:
    """Sorted unique FNV-1a bucket ids for the 3-5 grams of `surface`."""
    s = _PAD_L + surface.lower() + _PAD_R
    buckets: set[int] = set()
    for n in range(NGRAM_MIN, NGRAM_MAX + 1):
        for i in range(len(s) - n + 1):
            grams = s[i : i + n].encode("utf-8")
            buckets.add(fnv1a_64(grams) % CHAR_BUCKETS)
    return sorted(buckets)


def upos_indices(upos: str) -> list[int]:
    """Indices of every class in a `DET|PRON` set; unknown words give an empty list."""
    return [UPOS_INDEX[tag] for tag in upos.split("|") if tag in UPOS_INDEX]


def coarse_bits_from_feats(feats: str) -> list[int]:
    """6 coarse bits from a UD FEATS string (e.g. 'Case=Acc|Def=art|Gender=Masc')."""
    present = {kv.split("=", 1)[0] for kv in feats.split("|") if "=" in kv}
    return [1 if name in present else 0 for name, _tags in COARSE_FEATURES]


def coarse_bits_from_unimorph_tags(tags: list[str]) -> list[int]:
    """6 coarse bits from UniMorph tags (inference-time mirror of the above)."""
    tag_set = set(tags)
    bits = []
    for _name, tag_values in COARSE_FEATURES:
        bits.append(1 if any(t in tag_set for t in tag_values) else 0)
    return bits
