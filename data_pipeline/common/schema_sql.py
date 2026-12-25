"""Canonical SQLite schema and pack_meta writer conforming to SPEC.md §5.2."""

from __future__ import annotations

import json
import sqlite3
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

SCHEMA_VERSION = "1.2.0"

REQUIRED_META_KEYS = (
    "lang",
    "pack_version",
    "schema_version",
    "built_at",
    "datasets_json",
    "licenses_summary",
)

CANONICAL_DDL = """
PRAGMA page_size = 4096;
PRAGMA journal_mode = OFF;
PRAGMA synchronous = OFF;
PRAGMA foreign_keys = ON;

CREATE TABLE pack_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;

CREATE TABLE lemmas (
    id                INTEGER PRIMARY KEY,
    lemma             TEXT NOT NULL,
    lemma_unvocalized TEXT,
    pos               TEXT NOT NULL,
    gloss             TEXT NOT NULL,
    root              TEXT,
    pattern           TEXT,
    log_freq          REAL NOT NULL DEFAULT -10.0,
    vocalized         TEXT,
    translit          TEXT,
    source_mask       INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_lemmas_unvoc ON lemmas(lemma_unvocalized) WHERE lemma_unvocalized IS NOT NULL;
-- Etymology/example hydration looks lemmas up by exact lemma string;
-- without this index every hydration miss (novel compounds) full-scans
-- the lemmas table (measured: ~1.6 MB on the de pack, which verify_pack's
-- < 40 MB gate must still pass at the next pack rebuild).
CREATE INDEX idx_lemmas_lemma ON lemmas(lemma);

CREATE TABLE morph_forms (
    id                INTEGER PRIMARY KEY,
    surface_norm      TEXT NOT NULL,
    lemma_id          INTEGER NOT NULL REFERENCES lemmas(id),
    unimorph_tags     TEXT NOT NULL,
    morphemes_json    TEXT NOT NULL,
    score_prior       REAL NOT NULL DEFAULT 0.0,
    source_mask       INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_morph_forms_surface ON morph_forms(surface_norm);

CREATE TABLE arabic_affixes (
    id                INTEGER PRIMARY KEY,
    kind              TEXT NOT NULL CHECK (kind IN ('prefix', 'suffix')),
    surface_norm      TEXT NOT NULL,
    vocalized         TEXT NOT NULL,
    cat_id            INTEGER NOT NULL,
    morphemes_json    TEXT NOT NULL,
    unimorph_tags     TEXT NOT NULL,
    score_prior       REAL NOT NULL DEFAULT 0.0
);
CREATE INDEX idx_ar_affixes_kind_surf ON arabic_affixes(kind, surface_norm);

CREATE TABLE arabic_stems (
    id                INTEGER PRIMARY KEY,
    surface_norm      TEXT NOT NULL,
    vocalized         TEXT NOT NULL,
    lemma_id          INTEGER NOT NULL REFERENCES lemmas(id),
    cat_id            INTEGER NOT NULL,
    pattern           TEXT,
    unimorph_tags     TEXT NOT NULL,
    is_broken_plural  INTEGER NOT NULL DEFAULT 0,
    score_prior       REAL NOT NULL DEFAULT 0.0
);
CREATE INDEX idx_ar_stems_surf ON arabic_stems(surface_norm);
CREATE INDEX idx_ar_stems_lemma ON arabic_stems(lemma_id);

CREATE TABLE arabic_compat (
    matrix_name       TEXT PRIMARY KEY CHECK (matrix_name IN ('AB', 'BC', 'AC')),
    rows              INTEGER NOT NULL,
    cols              INTEGER NOT NULL,
    bitset_blob       BLOB NOT NULL
) WITHOUT ROWID;

CREATE TABLE mwe_patterns (
    id                INTEGER PRIMARY KEY,
    head_norm         TEXT NOT NULL,
    partner_lemma     TEXT NOT NULL,
    combined_lemma    TEXT NOT NULL,
    gloss             TEXT NOT NULL,
    pos               TEXT NOT NULL
);
CREATE INDEX idx_mwe_head ON mwe_patterns(head_norm);

CREATE TABLE etymologies (
    lemma_id       INTEGER PRIMARY KEY REFERENCES lemmas(id),
    origin_lang    TEXT,
    summary_z      BLOB NOT NULL,
    steps_json_z   BLOB
) WITHOUT ROWID;

CREATE TABLE literary_examples (
    id             INTEGER PRIMARY KEY,
    lemma_id       INTEGER NOT NULL REFERENCES lemmas(id),
    kind           TEXT NOT NULL CHECK (kind IN ('couplet', 'quote', 'idiom', 'proverb', 'usage')),
    text_z         BLOB NOT NULL,
    translation_z  BLOB,
    attribution    TEXT,
    rank           INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX idx_lit_examples_lemma ON literary_examples(lemma_id);
"""


def init_db(db_path: Path) -> sqlite3.Connection:
    """Create a fresh lexicon.db with the canonical SPEC.md §5.2 schema."""
    db_path.parent.mkdir(parents=True, exist_ok=True)
    if db_path.exists():
        db_path.unlink()
    conn = sqlite3.connect(str(db_path))
    conn.executescript(CANONICAL_DDL)
    return conn


def write_pack_meta(
    conn: sqlite3.Connection,
    *,
    lang: str,
    pack_version: str,
    datasets: list[dict[str, Any]],
    licenses_summary: str,
    built_at: str | None = None,
) -> None:
    """Populate all required pack_meta keys."""
    ts = built_at or datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    meta = {
        "lang": lang,
        "pack_version": pack_version,
        "schema_version": SCHEMA_VERSION,
        "built_at": ts,
        "datasets_json": json.dumps(datasets, ensure_ascii=False),
        "licenses_summary": licenses_summary,
    }
    conn.executemany(
        "INSERT OR REPLACE INTO pack_meta (key, value) VALUES (?, ?)",
        list(meta.items()),
    )
    conn.commit()


def finalize_db(conn: sqlite3.Connection) -> None:
    """Verify foreign keys and compact/optimize SQLite database for read-only mmap."""
    fk_errors = conn.execute("PRAGMA foreign_key_check").fetchall()
    if fk_errors:
        raise RuntimeError(f"SQLite foreign_key_check failed with {len(fk_errors)} errors: {fk_errors[:5]}")
    conn.commit()
    conn.execute("ANALYZE")
    conn.execute("VACUUM")
    conn.execute("PRAGMA optimize")
    conn.commit()
