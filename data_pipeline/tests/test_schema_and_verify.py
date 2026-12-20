"""Unit tests for dataset license enforcement, SQLite schema, FST compiler, and verify_pack."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from data_pipeline.common.download import DatasetSpec, assert_allowed_dataset, sha256_file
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
        "INSERT INTO lemmas (id, lemma, pos, gloss) VALUES (1, 'Haus', 'NOUN', 'house')"
    )
    conn.execute(
        "INSERT INTO morph_forms (surface_norm, lemma_id, unimorph_tags, morphemes_json) "
        "VALUES ('Haus', 1, 'N;NEUT;SG;NOM', '[]')"
    )
    write_pack_meta(
        conn,
        lang="de",
        pack_version="0.1.0",
        datasets=[{"id": "test-ds", "license": "MIT"}],
        licenses_summary="MIT",
    )
    finalize_db(conn)
    conn.close()

    compile_fst_map([("Haus", 1)], pack / "surface.fst")
    compile_fst_map([("haus", 1)], pack / "stems.fst")
    compile_fst_map([("P:hau", 500000)], pack / "charsplit.fst")
    (pack / "LICENSE-de.txt").write_text("MIT License\n", encoding="utf-8")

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
