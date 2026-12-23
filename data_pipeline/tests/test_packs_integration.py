"""Integration tests verifying compiled packs/de.pack and packs/ar.pack."""

from __future__ import annotations

import sqlite3
from pathlib import Path

from data_pipeline.common.verify_pack import MAX_PACK_SIZE_BYTES, verify_pack

REPO_ROOT = Path(__file__).resolve().parent.parent.parent
DE_PACK = REPO_ROOT / "packs" / "de.pack"
EN_PACK = REPO_ROOT / "packs" / "en.pack"
AR_PACK = REPO_ROOT / "packs" / "ar.pack"
FA_PACK = REPO_ROOT / "packs" / "fa.pack"
UR_PACK = REPO_ROOT / "packs" / "ur.pack"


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

        # UniMorph-gap coverage: the pinned UniMorph `deu` file lacks the verb
        # `sein`; its most frequent UD GSD forms must be present, attached to
        # the sein VERB lemma with canonical UniMorph tags (DEMorphy source,
        # data_pipeline/langs/de.py step 2b).
        sein_lid = conn.execute(
            "SELECT id FROM lemmas WHERE lemma = 'sein' AND pos = 'VERB'"
        ).fetchone()
        assert sein_lid is not None, "Missing sein VERB lemma"
        for surf, expect_tags in (
            ("ist", "V;IND;SG;3;PRS"),
            ("bin", "V;IND;SG;1;PRS"),
            ("sind", "V;IND;PL;1;PRS"),
            ("war", "V;IND;SG;1;PST"),
            ("waren", "V;IND;PL;1;PST"),
        ):
            row = conn.execute(
                "SELECT lemma_id, unimorph_tags FROM morph_forms "
                "WHERE surface_norm = ? AND lemma_id = ?",
                (surf, sein_lid[0]),
            ).fetchone()
            assert row is not None, f"Missing sein form in pack: {surf}"
            assert row[1] == expect_tags, f"{surf}: tags {row[1]!r} != {expect_tags!r}"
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


def test_en_pack_verified_and_linguistically_populated():
    summary = verify_pack(EN_PACK)
    assert summary["lang"] == "en"
    assert summary["total_bytes"] < MAX_PACK_SIZE_BYTES
    assert summary["lemmas"] > 50_000
    assert summary["morph_forms"] > 100_000

    conn = sqlite3.connect(f"file:{EN_PACK / 'lexicon.db'}?mode=ro", uri=True)
    try:
        for lemma in ("believe", "establish", "bring", "child", "go", "run", "happy"):
            row = conn.execute("SELECT id, gloss FROM lemmas WHERE lemma = ?", (lemma,)).fetchone()
            assert row is not None, f"Missing English lemma: {lemma}"
            assert row[1]

        for surf in ("brought", "children", "went", "running", "happiest"):
            row = conn.execute(
                "SELECT id FROM morph_forms WHERE surface_norm = ?", (surf,)
            ).fetchone()
            assert row is not None, f"Missing English inflected form: {surf}"
    finally:
        conn.close()


def test_fa_pack_verified_and_linguistically_populated():
    summary = verify_pack(FA_PACK)
    assert summary["lang"] == "fa"
    assert summary["total_bytes"] < MAX_PACK_SIZE_BYTES
    assert summary["lemmas"] > 10_000
    assert summary["morph_forms"] > 20_000
    assert summary["mwe_patterns"] > 100

    conn = sqlite3.connect(f"file:{FA_PACK / 'lexicon.db'}?mode=ro", uri=True)
    try:
        for lemma in ("رفتن", "توانستن", "کتاب", "خوردن", "خانه", "دوست", "دانشگاه", "بزرگ"):
            row = conn.execute("SELECT id FROM lemmas WHERE lemma = ?", (lemma,)).fetchone()
            assert row is not None, f"Missing Persian lemma: {lemma}"

        mwe = conn.execute(
            "SELECT combined_lemma FROM mwe_patterns WHERE head_norm = 'انجام' AND partner_lemma = 'دادن'"
        ).fetchone()
        assert mwe is not None and mwe[0] == "انجام دادن"
    finally:
        conn.close()


def test_ur_pack_verified_and_linguistically_populated():
    summary = verify_pack(UR_PACK)
    assert summary["lang"] == "ur"
    assert summary["total_bytes"] < MAX_PACK_SIZE_BYTES
    assert summary["lemmas"] > 10_000
    assert summary["morph_forms"] > 50_000

    conn = sqlite3.connect(f"file:{UR_PACK / 'lexicon.db'}?mode=ro", uri=True)
    try:
        for lemma in ("لڑکا", "کتاب", "شہر", "پڑھنا", "کھانا", "سمجھنا"):
            row = conn.execute("SELECT id FROM lemmas WHERE lemma = ?", (lemma,)).fetchone()
            assert row is not None, f"Missing Urdu lemma: {lemma}"

        for surf in ("لڑکوں", "کتابیں", "شہروں"):
            row = conn.execute(
                "SELECT id FROM morph_forms WHERE surface_norm = ?", (surf,)
            ).fetchone()
            assert row is not None, f"Missing Urdu inflected form: {surf}"
    finally:
        conn.close()


def test_he_pack_verified_and_linguistically_populated():
    pack = REPO_ROOT / "packs" / "he.pack"
    summary = verify_pack(pack)
    assert summary["lang"] == "he"
    assert summary["total_bytes"] < MAX_PACK_SIZE_BYTES
    assert summary["lemmas"] > 10_000
    assert summary["arabic_affixes"] >= 20
    assert summary["arabic_stems"] > 30_000

    conn = sqlite3.connect(f"file:{pack / 'lexicon.db'}?mode=ro", uri=True)
    try:
        roots = conn.execute("SELECT COUNT(*) FROM lemmas WHERE root IS NOT NULL").fetchone()[0]
        assert roots > 500, f"Expected >500 Hebrew roots from Kaikki, got {roots}"
        patterns = conn.execute("SELECT COUNT(*) FROM lemmas WHERE pattern IS NOT NULL").fetchone()[0]
        assert patterns > 100, f"Expected >100 Hebrew binyan patterns from Kaikki, got {patterns}"
        for pref in ("ה", "ב", "ל", "כ", "ו", "מ", "ש", "מה", "שה", "וה", "בה", "לה", "כש"):
            row = conn.execute(
                "SELECT id FROM arabic_affixes WHERE kind='prefix' AND surface_norm=?", (pref,)
            ).fetchone()
            assert row is not None, f"Missing Hebrew proclitic: {pref}"
    finally:
        conn.close()


def test_az_pack_verified_and_morphemes_populated():
    pack = REPO_ROOT / "packs" / "az.pack"
    summary = verify_pack(pack)
    assert summary["lang"] == "az"
    assert summary["total_bytes"] < MAX_PACK_SIZE_BYTES
    assert summary["lemmas"] > 5_000
    assert summary["morph_forms"] > 5_000

    conn = sqlite3.connect(f"file:{pack / 'lexicon.db'}?mode=ro", uri=True)
    try:
        nonempty = conn.execute(
            "SELECT COUNT(*) FROM morph_forms WHERE morphemes_json != '[]'"
        ).fetchone()[0]
        assert nonempty > 0, "Expected non-empty morphemes_json in az.pack after leading-hyphen fix"
    finally:
        conn.close()


def test_remaining_packs_verified():
    for lang in ("hi", "bn", "pa", "tr", "sd"):
        pack = REPO_ROOT / "packs" / f"{lang}.pack"
        summary = verify_pack(pack)
        assert summary["lang"] == lang
        assert summary["total_bytes"] < MAX_PACK_SIZE_BYTES
        assert summary["lemmas"] > 1_000
        assert summary["morph_forms"] > 0
