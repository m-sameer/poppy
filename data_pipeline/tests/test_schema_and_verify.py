"""Unit tests for dataset license enforcement, SQLite schema, FST compiler, and verify_pack."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from data_pipeline.common.download import (
    DatasetSpec,
    assert_allowed_dataset,
    download_dataset,
    sha256_file,
)
from data_pipeline.common.fst_compile import compile_fst_map, validate_att_fst
from data_pipeline.common.schema_sql import SCHEMA_VERSION, finalize_db, init_db, write_pack_meta
from data_pipeline.common.verify_pack import verify_fst_header_footer, verify_pack


def test_prohibited_datasets_blocked():
    blocked_sama = DatasetSpec(
        id="calima-msa-s31",
        name="CAMeL SAMA",
        lang="ar",
        url="https://example.org/calima-msa-s31.db",
        filename="s31.db",
        license="LDC",
        attribution="LDC",
        pinned_ref="v1",
    )
    with pytest.raises(ValueError, match="Prohibited dataset"):
        assert_allowed_dataset(blocked_sama)

    blocked_cle = DatasetSpec(
        id="cle-urdu-lexicon",
        name="CLE Urdu Lexical Data",
        lang="ur",
        url="https://cle.org.pk/urdu.zip",
        filename="urdu.zip",
        license="Academic",
        attribution="CLE",
        pinned_ref="v1",
    )
    with pytest.raises(ValueError, match="Prohibited dataset"):
        assert_allowed_dataset(blocked_cle)


def _mirrored_spec(tmp_path: Path, sha256: str | None) -> DatasetSpec:
    return DatasetSpec(
        id="mirrored",
        name="Mirrored",
        lang="ar",
        url=(tmp_path / "deleted.txt").as_uri(),
        filename="mirrored.txt",
        license="GPL-3.0",
        attribution="Test",
        pinned_ref="v1",
        sha256=sha256,
        mirrors=((tmp_path / "mirror.txt").as_uri(),),
    )


def test_download_falls_back_to_mirror(tmp_path: Path):
    mirror = tmp_path / "mirror.txt"
    mirror.write_text("same bytes", encoding="utf-8")
    spec = _mirrored_spec(tmp_path, sha256_file(mirror))
    got = download_dataset(spec, cache_dir=tmp_path / "cache")
    assert got.path.read_text(encoding="utf-8") == "same bytes"


def test_mirror_with_other_bytes_is_rejected(tmp_path: Path):
    (tmp_path / "mirror.txt").write_text("tampered", encoding="utf-8")
    with pytest.raises(ValueError, match="checksum mismatch"):
        download_dataset(_mirrored_spec(tmp_path, "0" * 64), cache_dir=tmp_path / "cache")


def test_mirrors_need_a_pinned_checksum(tmp_path: Path):
    with pytest.raises(ValueError, match="sha256"):
        _mirrored_spec(tmp_path, None)


def test_fst_compile_and_verify(tmp_path: Path):
    fst_path = tmp_path / "test.fst"
    count = compile_fst_map([("beta", 2), ("alpha", 1), ("alpha", 99)], fst_path)
    assert count == 2
    verify_fst_header_footer(fst_path)


def test_att_fst_validation(tmp_path: Path):
    att = tmp_path / "mini.att"
    att.write_text("0\t1\ta\ta\n1\n", encoding="utf-8")
    assert validate_att_fst(att) == 2

    bad = tmp_path / "bad.att"
    bad.write_text("not_a_state\t1\ta\n", encoding="utf-8")
    with pytest.raises(ValueError):
        validate_att_fst(bad)


def test_verify_pack_detects_tampering_and_prohibited_meta(tmp_path: Path):
    pack = tmp_path / "de.pack"
    pack.mkdir()
    conn = init_db(pack / "lexicon.db")
    conn.execute(
        "INSERT INTO lemmas (id, lemma, pos, gloss, source_mask) VALUES (1, 'Haus', 'NOUN', 'house', 1)"
    )
    conn.execute(
        "INSERT INTO morph_forms (surface_norm, lemma_id, unimorph_tags, morphemes_json, source_mask) "
        "VALUES ('Haus', 1, 'N;NEUT;SG;NOM', '', 1)"
    )
    write_pack_meta(
        conn,
        lang="de",
        pack_version="0.1.0",
        datasets=[{"id": "test-ds", "license": "MIT"}],
        licenses_summary="MIT",
    )
    # de requires the syntax component (SPEC.md §10): pack_meta["syntax"] key.
    conn.execute(
        "INSERT OR REPLACE INTO pack_meta (key, value) VALUES (?, ?)",
        (
            "syntax",
            json.dumps(
                {
                    "format": 1,
                    "language": "de",
                    "uas_dev": 92.0,
                    "features": "engine",
                    "uas_dev_fp32": 92.1,
                    "quantization": "int8-symmetric",
                    "dataset": "synthetic",
                    "dataset_license": "CC BY-SA 4.0",
                    "train_split_sha256": {"gsd_train": "0" * 64},
                    "dev_split_sha256": "1" * 64,
                    "tokens_cap": 128,
                    "window": 2,
                    "train_seed": 20261221,
                    "n_params": 1,
                    "reference": {
                        "sentence": "a b c",
                        "tokens": [
                            {
                                "surface": "a",
                                "upos": "NOUN",
                                "feats": "",
                                "head": 0,
                                "relation": "root",
                            },
                            {
                                "surface": "b",
                                "upos": "ADJ",
                                "feats": "",
                                "head": 1,
                                "relation": "amod",
                            },
                            {
                                "surface": "c",
                                "upos": "NOUN",
                                "feats": "",
                                "head": 1,
                                "relation": "nsubj",
                            },
                        ],
                    },
                }
            ),
        ),
    )
    finalize_db(conn)
    conn.close()

    compile_fst_map([("Haus", 1)], pack / "surface.fst")
    compile_fst_map([("haus", 1)], pack / "stems.fst")
    compile_fst_map([("P:hau", 500000)], pack / "charsplit.fst")
    (pack / "LICENSE-de.txt").write_text("MIT License\n", encoding="utf-8")

    # Minimal structurally valid syntax.bin (tiny architecture, zeroed weights).
    from data_pipeline.syntax import format as sfmt

    arch = {
        "seq_len_cap": 128,
        "window": 2,
        "hidden": 2,
        "emb_dim": 2,
        "char_buckets": 8,
        "upos_dim": 3,
        "feats_dim": 2,
        "input_dim": 7,
        "n_offsets": 5,
    }
    labels = ["root", "nsubj", "amod"]
    sfmt.write_syntax_bin(
        pack / "syntax.bin",
        lang="de",
        arch=arch,
        labels=labels,
        train_seed=20261221,
        scales=[1.0 / 127.0] * len(sfmt.TENSOR_NAMES),
        tensors={name: bytes(count) for name, count in sfmt.tensor_counts(arch, len(labels))},
    )

    files = {}
    for p in sorted(pack.iterdir()):
        files[p.name] = {"size_bytes": p.stat().st_size, "sha256": sha256_file(p)}

    manifest = {
        "lang": "de",
        "pack_version": "0.1.0",
        "schema_version": SCHEMA_VERSION,
        "built_at": "2026-01-01T00:00:00Z",
        "licenses_summary": "MIT",
        "datasets": [{"id": "test-ds", "license": "MIT"}],
        "files": files,
    }
    (pack / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")

    summary = verify_pack(pack)
    assert summary["lang"] == "de"
    assert summary["lemmas"] == 1

    # Tamper with LICENSE-de.txt -> must fail SHA-256 verification
    (pack / "LICENSE-de.txt").write_text("Tampered!\n", encoding="utf-8")
    with pytest.raises(ValueError, match="(Size|SHA-256) mismatch"):
        verify_pack(pack)
