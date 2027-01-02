"""Unit tests for the syntax component export machinery (S1).

Covers the syntax.bin v1 binary contract (header offsets, roundtrip,
quantization), the cross-file identity of the format constants
(`gates.py` vs `format.py` vs `crates/morph-core/src/syntax/format.rs`),
and the structural gates enforced by `verify_pack.verify_syntax_component`
(size cap, version, language, label table, pack_meta.syntax, UAS floor,
reference vector structure).

Pure stdlib — no torch, no trained artifacts, no pack rebuild required.
"""

from __future__ import annotations

import json
import struct
from pathlib import Path

import pytest

from data_pipeline.common.verify_pack import verify_syntax_component
from data_pipeline.syntax import format as sfmt
from data_pipeline.syntax import gates
from data_pipeline.syntax.conllu import ConlluSentence, ConlluToken, with_gsd_possessives

# Tiny architecture so the synthetic binary is a few hundred bytes.
ARCH = {
    "seq_len_cap": 128,
    "window": 2,
    "hidden": 2,
    "emb_dim": 2,
    "char_buckets": 8,
    "upos_dim": 3,
    "feats_dim": 2,
    "input_dim": 7,  # emb_dim + upos_dim + feats_dim
    "n_offsets": 5,  # 2*window + 1
}
LABELS = ["root", "nsubj", "amod"]


def _lcg_bytes(n: int, seed: int = 20261221) -> bytes:
    """Deterministic LCG byte stream (test-only; not cryptographic)."""
    out = bytearray(n)
    state = seed
    for i in range(n):
        state = (1103515245 * state + 12345) % (1 << 31)
        out[i] = state & 0xFF
    return bytes(out)


def _write_minimal_bin(
    path: Path,
    *,
    lang: str = "de",
    labels: list[str] = LABELS,
    version_override: bytes | None = None,
) -> Path:
    """Write a structurally valid minimal syntax.bin and return its path."""
    tensors = {
        name: _lcg_bytes(count, seed=idx + 1)
        for idx, (name, count) in enumerate(sfmt.tensor_counts(ARCH, len(labels)))
    }
    scales = [1.0 / 127.0] * len(sfmt.TENSOR_NAMES)
    sfmt.write_syntax_bin(
        path,
        lang=lang,
        arch=ARCH,
        labels=labels,
        train_seed=20261221,
        scales=scales,
        tensors=tensors,
    )
    if version_override is not None:
        data = bytearray(path.read_bytes())
        data[8] = version_override
        path.write_bytes(bytes(data))
    return path


def _valid_meta(uas: float = 83.35) -> dict[str, str]:
    ref_tokens = [
        {"surface": "a", "upos": "NOUN", "feats": "Def=art", "head": 0, "relation": "root"},
        {"surface": "b", "upos": "ADJ", "feats": "Degree=pos", "head": 1, "relation": "amod"},
        {"surface": "c", "upos": "NOUN", "feats": "Case=nom", "head": 1, "relation": "nsubj"},
    ]
    return {
        "syntax": json.dumps(
            {
                "format": sfmt.SYNTAX_FORMAT_VERSION,
                "language": "de",
                "uas_dev": uas,
                "features": "engine",
                "uas_dev_fp32": uas + 0.1,
                "quantization": "int8-symmetric",
                "dataset": "synthetic",
                "dataset_license": "CC BY-SA 4.0",
                "train_split_sha256": {"gsd_train": "0" * 64},
                "dev_split_sha256": "1" * 64,
                "tokens_cap": 128,
                "window": 2,
                "train_seed": 20261221,
                "n_params": 1,
                "reference": {"sentence": "a b c", "tokens": ref_tokens},
            }
        )
    }


# ---------------------------------------------------------------- header


def test_header_layout_matches_documented_offsets(tmp_path: Path) -> None:
    """The header byte offsets documented in format.py / format.rs /
    docs/pack-format.md must hold on a freshly written file."""
    p = _write_minimal_bin(tmp_path / "syntax.bin")
    d = p.read_bytes()

    assert d[0:8] == b"POPSYN1\0"
    assert d[8] == 1  # format version
    assert d[9:11] == b"de"  # ISO-639-1
    assert d[11:17] == b"\x00" * 6  # reserved
    assert struct.unpack_from("<H", d, 17)[0] == 0  # flags
    (
        seq_len_cap,
        window,
        hidden,
        emb_dim,
        char_buckets,
        upos_dim,
        feats_dim,
        input_dim,
        n_offsets,
        n_labels,
    ) = struct.unpack_from("<10I", d, 19)
    assert (
        seq_len_cap,
        window,
        hidden,
        emb_dim,
        char_buckets,
        upos_dim,
        feats_dim,
        input_dim,
        n_offsets,
        n_labels,
    ) == (128, 2, 2, 2, 8, 3, 2, 7, 5, 3)
    assert struct.unpack_from("<Q", d, 59)[0] == 20261221  # train_seed
    # Label table starts at 67: (u8 len + utf8) per label.
    assert d[67] == len(b"root") and d[68 : 68 + 4] == b"root"


def test_write_parse_roundtrip(tmp_path: Path) -> None:
    p = _write_minimal_bin(tmp_path / "syntax.bin")
    sbin = sfmt.parse_syntax_file(p)

    assert sbin.version == 1
    assert sbin.lang == "de"
    assert sbin.seq_len_cap == ARCH["seq_len_cap"]
    assert sbin.window == ARCH["window"]
    assert sbin.hidden == ARCH["hidden"]
    assert sbin.input_dim == ARCH["input_dim"]
    assert sbin.n_offsets == ARCH["n_offsets"]
    assert sbin.n_labels == len(LABELS)
    assert sbin.labels == LABELS
    assert sbin.train_seed == 20261221
    assert len(sbin.scales) == len(sfmt.TENSOR_NAMES)
    # Every tensor roundtrips byte-identically.
    for name, count in sfmt.tensor_counts(ARCH, len(LABELS)):
        expected = _lcg_bytes(count, seed=sfmt.TENSOR_NAMES.index(name) + 1)
        assert sbin.tensors[name] == expected, name


def test_parse_rejects_truncated_and_trailing(tmp_path: Path) -> None:
    p = _write_minimal_bin(tmp_path / "syntax.bin")
    data = p.read_bytes()
    with pytest.raises(ValueError, match="too small"):
        sfmt.parse_syntax_bin(data[:66])
    with pytest.raises(ValueError, match="trailing bytes"):
        sfmt.parse_syntax_bin(data + b"\x00")
    with pytest.raises(ValueError, match="bad magic"):
        sfmt.parse_syntax_bin(b"X" + data[1:])
    with pytest.raises(ValueError, match="count .* != expected"):
        bad = bytearray(data)
        # Corrupt the first tensor's declared element count (header end).
        # Locate it: first u32 after the scales block.
        off = 67
        for _ in range(len(LABELS)):
            off += 1 + data[off]
        off += 4 * len(sfmt.TENSOR_NAMES)  # scales
        struct.pack_into("<I", bad, off, 1)
        sfmt.parse_syntax_bin(bytes(bad))


# ---------------------------------------------------------- quantization


def test_quantize_per_tensor_roundtrip() -> None:
    values = [0.0, -1.5, 2.25, 0.125, -0.001, 3.7]
    raw, scale = sfmt.quantize_per_tensor(values)
    assert len(raw) == len(values)
    assert scale == pytest.approx(max(abs(v) for v in values) / 127.0)
    for v, q in zip(values, raw):
        qi = q - 256 if q > 127 else q  # signed interpretation
        assert -127 <= qi <= 127
        assert qi * scale == pytest.approx(v, abs=scale / 2 + 1e-9)


def test_quantize_all_zeros_uses_default_scale() -> None:
    raw, scale = sfmt.quantize_per_tensor([0.0, 0.0])
    assert raw == b"\x00\x00"
    assert scale == 1.0 / 127.0


# --------------------------------------------------- constant identity


def test_format_constants_match_across_modules() -> None:
    # Must equal crates/morph-core/src/syntax/format.rs (SYNTAX_MAGIC /
    # SYNTAX_FORMAT_VERSION) and data_pipeline/syntax/gates.py.
    assert sfmt.SYNTAX_MAGIC == b"POPSYN1\0"
    assert sfmt.SYNTAX_FORMAT_VERSION == 1
    assert gates.SYNTAX_MAGIC == sfmt.SYNTAX_MAGIC
    assert gates.SYNTAX_FORMAT_VERSION == sfmt.SYNTAX_FORMAT_VERSION
    assert len(sfmt.TENSOR_NAMES) == 21
    assert len(gates.ARCHITECTURE["de"]) >= 8
    # The de architecture must be internally consistent.
    arch = gates.ARCHITECTURE["de"]
    assert arch["input_dim"] == arch["emb_dim"] + arch["upos_dim"] + arch["feats_dim"]
    assert arch["n_offsets"] == 2 * arch["window"] + 1


def test_uas_thresholds_present_for_pilot_languages() -> None:
    # de 82.0: maintainer-approved 2026-12-23, measured with engine inputs.
    # See SPEC.md §10.6 / §11 item 7.
    assert gates.UAS_THRESHOLD["de"] == 82.0
    assert gates.UAS_THRESHOLD["fa"] == 85.0
    assert gates.UAS_THRESHOLD["ar"] == 85.0


# ------------------------------------------------ verify_syntax_component


def test_verify_syntax_component_happy_path(tmp_path: Path) -> None:
    p = _write_minimal_bin(tmp_path / "syntax.bin")
    summary = verify_syntax_component(tmp_path, "de", _valid_meta())
    assert summary["syntax_bytes"] == p.stat().st_size
    assert summary["syntax_uas_dev"] == 83.35
    assert summary["syntax_labels"] == len(LABELS)


def test_verify_rejects_oversized_bin(tmp_path: Path) -> None:
    (tmp_path / "syntax.bin").write_bytes(b"\x00" * (gates.MAX_SYNTAX_BIN_BYTES + 1))
    with pytest.raises(ValueError, match="exceeds the .* cap"):
        verify_syntax_component(tmp_path, "de", _valid_meta())


def test_verify_rejects_bad_version(tmp_path: Path) -> None:
    _write_minimal_bin(tmp_path / "syntax.bin", version_override=2)
    with pytest.raises(ValueError, match="format version"):
        verify_syntax_component(tmp_path, "de", _valid_meta())


def test_verify_rejects_language_mismatch(tmp_path: Path) -> None:
    _write_minimal_bin(tmp_path / "syntax.bin", lang="en")
    with pytest.raises(ValueError, match="lang"):
        verify_syntax_component(tmp_path, "de", _valid_meta())


def test_verify_rejects_label_table_not_rooted(tmp_path: Path) -> None:
    _write_minimal_bin(tmp_path / "syntax.bin", labels=["nsubj", "root"])
    with pytest.raises(ValueError, match="must begin with 'root'"):
        verify_syntax_component(tmp_path, "de", _valid_meta())


def test_verify_rejects_missing_pack_meta_syntax(tmp_path: Path) -> None:
    _write_minimal_bin(tmp_path / "syntax.bin")
    with pytest.raises(ValueError, match="missing 'syntax' key"):
        verify_syntax_component(tmp_path, "de", {})


def test_verify_rejects_uas_below_threshold(tmp_path: Path) -> None:
    _write_minimal_bin(tmp_path / "syntax.bin")
    with pytest.raises(ValueError, match="below threshold"):
        verify_syntax_component(tmp_path, "de", _valid_meta(uas=81.99))


def test_verify_rejects_accuracy_measured_on_treebank_columns(tmp_path: Path) -> None:
    _write_minimal_bin(tmp_path / "syntax.bin")
    meta = json.loads(_valid_meta()["syntax"])
    del meta["features"]
    with pytest.raises(ValueError, match="must be 'engine'"):
        verify_syntax_component(tmp_path, "de", {"syntax": json.dumps(meta)})


def test_engine_masks_become_the_text_form_training_reads() -> None:
    from data_pipeline.syntax.engine_features import feats_text, upos_text
    from data_pipeline.syntax.features import coarse_bits_from_feats, upos_indices

    for mask in (0, 1, 0b10000001):
        assert sum(1 << i for i in upos_indices(upos_text(mask))) == mask
    for mask in range(64):
        assert (
            sum(1 << i for i, b in enumerate(coarse_bits_from_feats(feats_text(mask))) if b) == mask
        )


def test_verify_rejects_reference_structures(tmp_path: Path) -> None:
    _write_minimal_bin(tmp_path / "syntax.bin")
    bad_ref_cases = [
        # missing sentence
        {"tokens": []},
        # empty tokens
        {"sentence": "a b", "tokens": []},
        # token missing a required field
        {"sentence": "a", "tokens": [{"surface": "a", "relation": "root"}]},
        # head out of range (4 > len(tokens)=1)
        {"sentence": "a", "tokens": [{"surface": "a", "head": 4, "relation": "root"}]},
        # zero roots
        {
            "sentence": "a b",
            "tokens": [
                {"surface": "a", "head": 2, "relation": "nsubj"},
                {"surface": "b", "head": 1, "relation": "amod"},
            ],
        },
        # two roots
        {
            "sentence": "a b",
            "tokens": [
                {"surface": "a", "head": 0, "relation": "root"},
                {"surface": "b", "head": 0, "relation": "root"},
            ],
        },
    ]
    for ref in bad_ref_cases:
        meta = _valid_meta()
        sms = json.loads(meta["syntax"])
        sms["reference"] = ref
        meta["syntax"] = json.dumps(sms)
        with pytest.raises(ValueError):
            verify_syntax_component(tmp_path, "de", meta)


# ------------------------------------------------ Arabic: scope and treebank


def test_scope_survives_a_round_trip(tmp_path: Path) -> None:
    plain = sfmt.parse_syntax_file(_write_minimal_bin(tmp_path / "syntax.bin"))
    assert plain.scope is None
    sfmt.write_syntax_bin(
        tmp_path / "scoped.bin",
        lang="ar",
        arch=ARCH,
        labels=plain.labels,
        train_seed=1,
        scales=plain.scales,
        tensors=plain.tensors,
        scope=(0.5, b"\x01\x02"),
    )
    assert sfmt.parse_syntax_file(tmp_path / "scoped.bin").scope == (0.5, b"\x01\x02")


def test_scope_key_ignores_vowels_and_quranic_spelling() -> None:
    from data_pipeline.syntax.features import scope_bits

    assert scope_bits("رَبِّ", "ٱلْعَٰلَمِينَ", 4096) == scope_bits("رب", "العالمين", 4096)
    assert scope_bits("رب", "العالمين", 4096) != scope_bits("العالمين", "رب", 4096)


def test_arabic_model_allows_unscoped_msa_and_quranic(tmp_path: Path) -> None:
    _write_minimal_bin(tmp_path / "syntax.bin", lang="ar")
    meta = _valid_meta(uas=86.5)
    sms = json.loads(meta["syntax"])
    sms["language"] = "ar"
    meta["syntax"] = json.dumps(sms)
    summary = verify_syntax_component(tmp_path, "ar", meta)
    assert summary["syntax_uas_dev"] == 86.5


def test_quranic_words_take_the_link_that_leaves_them() -> None:
    from data_pipeline.syntax.quranic import _links, role

    def segment(word: str, token: int, text: str, label: str, head: int, kind: str = "STEM"):
        return {
            "verse_id": "1", "word_id": word, "token_id": str(token), "uthmani_token": text,
            "rel_label": label, "ref_token_id": str(head), "segment": kind, "pos": "N",
            "location": "_" if text == "(*)" else "x",
        }  # fmt: skip

    # `ل` depends on an unwritten predicate, which depends on `حمد`.
    links = _links(
        [
            segment("1", 0, "ال", "NonRel", 1, "PREFIX"),
            segment("1", 1, "حمد", "root", 1),
            segment("0", 2, "(*)", "Pred", 1),
            segment("2", 3, "ل", "link", 2, "PREFIX"),
            segment("2", 4, "له", "gen", 3),
        ],
        typed=False,
    )
    assert [(form, head, name) for _, form, head, name in links] == [
        ("الحمد", -1, "root"),
        ("لله", 0, "irab:pred"),
    ]
    assert role("subj <<kan>>") == "irab:isubj" and role("pred<<in>>") == "irab:ipred"


def test_hdt_possessives_get_the_gsd_label():
    def token(i, form, upos, feats, dep):
        return ConlluToken(
            id=i, word_ids=(i,), form=form, lemma=form, upos=upos, feats=feats, head=0, dep=dep
        )

    sentence = ConlluSentence(
        tokens=[
            token(1, "seine", "DET", "Case=Nom|Poss=Yes|PronType=Prs", "det"),
            token(2, "die", "DET", "Definite=Def|PronType=Art", "det"),
            token(3, "seinen", "PRON", "Poss=Yes|PronType=Prs", "obj"),
        ]
    )
    assert [t.dep for t in with_gsd_possessives(sentence).tokens] == ["det:poss", "det", "obj"]
