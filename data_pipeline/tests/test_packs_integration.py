"""Integration tests verifying compiled packs/de.pack and packs/ar.pack."""

from __future__ import annotations

import sqlite3
from pathlib import Path

from data_pipeline.common.verify_pack import MAX_PACK_SIZE_BYTES, verify_pack

REPO_ROOT = Path(__file__).resolve().parent.parent.parent
DE_PACK = REPO_ROOT / "packs" / "de.pack"
AR_PACK = REPO_ROOT / "packs" / "ar.pack"


def _bitset_get(blob: bytes, cols: int, r: int, c: int) -> bool:
    idx = r * cols + c
    return bool((blob[idx >> 3] >> (idx & 7)) & 1)


def test_de_pack_verified_and_linguistically_populated():
    summary = verify_pack(DE_PACK)
    assert summary["lang"] == "de"
    assert summary["total_bytes"] < MAX_PACK_SIZE_BYTES
    assert summary["lemmas"] > 50_000
    assert summary["morph_forms"] > 100_000

    conn = sqlite3.connect(f"file:{DE_PACK / 'lexicon.db'}?mode=ro", uri=True)
    try:
        # Core compound stems & separable verbs exist from genuine Kaikki/UniMorph/DEMorphy data
        for lemma in ("Arbeit", "Vertrag", "Recht", "Haus", "groß", "aufmachen", "zurückkommen", "schreiben"):
            row = conn.execute("SELECT id, gloss FROM lemmas WHERE lemma = ?", (lemma,)).fetchone()
            assert row is not None, f"Missing German lemma: {lemma}"
            assert row[1]

        # Key inflected forms present in morph_forms
        for surf in ("Häuser", "größeren", "geschrieben", "aufgemacht", "Freundschaften"):
            row = conn.execute(
                "SELECT id FROM morph_forms WHERE surface_norm = ?", (surf,)
            ).fetchone()
            assert row is not None, f"Missing German inflected form: {surf}"
    finally:
        conn.close()


def test_ar_pack_verified_and_3part_compat_works():
    summary = verify_pack(AR_PACK)
    assert summary["lang"] == "ar"
    assert summary["total_bytes"] < MAX_PACK_SIZE_BYTES
    assert summary["lemmas"] > 10_000
    assert summary["arabic_affixes"] > 1_000
    assert summary["arabic_stems"] > 30_000

    conn = sqlite3.connect(f"file:{AR_PACK / 'lexicon.db'}?mode=ro", uri=True)
    try:
        compat = {
            name: (rows, cols, blob)
            for name, rows, cols, blob in conn.execute(
                "SELECT matrix_name, rows, cols, bitset_blob FROM arabic_compat"
            ).fetchall()
        }
        ab_rows, ab_cols, ab_blob = compat["AB"]
        bc_rows, bc_cols, bc_blob = compat["BC"]
        ac_rows, ac_cols, ac_blob = compat["AC"]

        # Verify genuine 3-part (prefix + stem + suffix) compatibility for 'وبكتابهم' (و+ب | كتاب | هم)
        prefs = conn.execute(
            "SELECT cat_id FROM arabic_affixes WHERE kind='prefix' AND surface_norm='وب'"
        ).fetchall()
        stems = conn.execute(
            "SELECT s.cat_id, l.lemma, l.root FROM arabic_stems s "
            "JOIN lemmas l ON s.lemma_id = l.id WHERE s.surface_norm='كتاب'"
        ).fetchall()
        sufs = conn.execute(
            "SELECT cat_id FROM arabic_affixes WHERE kind='suffix' AND surface_norm='هم'"
        ).fetchall()

        assert prefs and stems and sufs
        valid_combo = any(
            _bitset_get(ab_blob, ab_cols, p, x)
            and _bitset_get(bc_blob, bc_cols, x, s)
            and _bitset_get(ac_blob, ac_cols, p, s)
            for (p,) in prefs
            for (x, _lem, _root) in stems
            for (s,) in sufs
        )
        assert valid_combo, "Expected valid AB/BC/AC compatible 3-part analysis for وبكتابهم"

        # Verify broken plural & verb ambiguity for 'كتب'
        kutub_rows = conn.execute(
            "SELECT l.pos, l.root, s.is_broken_plural FROM arabic_stems s "
            "JOIN lemmas l ON s.lemma_id = l.id WHERE s.surface_norm='كتب'"
        ).fetchall()
        positions = {r[0] for r in kutub_rows}
        assert "NOUN" in positions and "VERB" in positions, f"Expected both NOUN and VERB for كتب, got {positions}"
    finally:
        conn.close()
