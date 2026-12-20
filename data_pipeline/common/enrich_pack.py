"""Enrich compiled language packs with compressed etymologies & literary examples (schema 1.1.0).

Streams cached Kaikki.org JSONL.gz dumps line-by-line, attaches `etymologies` and
`literary_examples` to matching `lemmas.id` rows, bumps `schema_version` to `1.1.0`,
runs VACUUM, and refreshes `manifest.json` SHA-256 checksums.

Usage:
    python3 -m data_pipeline.common.enrich_pack --lang all
    python3 -m data_pipeline.common.enrich_pack --lang fa --max-examples 2
"""

from __future__ import annotations

import argparse
import gzip
import json
import sqlite3
import sys
from pathlib import Path

from data_pipeline.common.download import sha256_file
from data_pipeline.common.etymology import extract_etymology
from data_pipeline.common.examples import extract_examples_for_entry
from data_pipeline.common.schema_sql import SCHEMA_VERSION
from data_pipeline.common.verify_pack import MAX_PACK_SIZE_BYTES, verify_pack

ALL_LANGS = ("de", "en", "ar", "fa", "ur", "he", "hi", "az", "sd", "pa", "bn", "tr")

ENRICHMENT_DDL = """
CREATE TABLE IF NOT EXISTS etymologies (
    lemma_id       INTEGER PRIMARY KEY REFERENCES lemmas(id),
    origin_lang    TEXT,
    summary_z      BLOB NOT NULL,
    steps_json_z   BLOB
) WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS literary_examples (
    id             INTEGER PRIMARY KEY,
    lemma_id       INTEGER NOT NULL REFERENCES lemmas(id),
    kind           TEXT NOT NULL CHECK (kind IN ('couplet', 'quote', 'idiom', 'proverb', 'usage')),
    text_z         BLOB NOT NULL,
    translation_z  BLOB,
    attribution    TEXT,
    rank           INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX IF NOT EXISTS idx_lit_examples_lemma ON literary_examples(lemma_id);
"""


def _find_kaikki_dump(cache_dir: Path, lang: str) -> Path | None:
    lang_dir = cache_dir / lang
    if not lang_dir.is_dir():
        return None
    matches = sorted(lang_dir.glob("kaikki*.jsonl.gz"))
    return matches[0] if matches else None


def _dir_size_bytes(directory: Path) -> int:
    return sum(p.stat().st_size for p in directory.rglob("*") if p.is_file())


def enrich_pack(
    lang: str,
    *,
    packs_dir: Path = Path("packs"),
    cache_dir: Path = Path("data_pipeline/.cache"),
    max_examples_per_lemma: int = 2,
    skip_examples_if_tight: bool = False,
) -> dict[str, int]:
    """Populate `etymologies` and `literary_examples` inside `packs/<lang>.pack/lexicon.db`."""
    pack_dir = packs_dir / f"{lang}.pack"
    db_path = pack_dir / "lexicon.db"
    if not db_path.is_file():
        raise FileNotFoundError(f"Pack database not found: {db_path}")

    kaikki_path = _find_kaikki_dump(cache_dir, lang)
    if kaikki_path is None:
        raise FileNotFoundError(f"No cached Kaikki dump found for lang={lang} under {cache_dir / lang}")

    conn = sqlite3.connect(str(db_path))
    conn.executescript(ENRICHMENT_DDL)
    conn.execute("DELETE FROM literary_examples")
    conn.execute("DELETE FROM etymologies")

    # Build lightweight lookup map: surface -> list[lemma_id]
    lemma_map: dict[str, list[int]] = {}
    for lemma_id, lemma, lemma_unvoc in conn.execute("SELECT id, lemma, lemma_unvocalized FROM lemmas"):
        keys = {lemma, lemma.lower()}
        if lemma_unvoc:
            keys.add(lemma_unvoc)
            keys.add(lemma_unvoc.lower())
        for k in keys:
            lemma_map.setdefault(k, []).append(lemma_id)

    # Check pack headroom so we stay comfortably under 40 MB.
    non_db_bytes = _dir_size_bytes(pack_dir) - db_path.stat().st_size
    db_budget = MAX_PACK_SIZE_BYTES - non_db_bytes - 512 * 1024  # 512 KB safety margin
    is_tight = (db_path.stat().st_size > db_budget - 4 * 1024 * 1024)
    if is_tight:
        # Compact empty JSON arrays in morph_forms if present.
        conn.execute("UPDATE morph_forms SET morphemes_json = '' WHERE morphemes_json = '[]'")

    seen_etym: set[int] = set()
    examples_count_by_lemma: dict[int, int] = {}
    etym_rows: list[tuple[int, str | None, bytes, bytes | None]] = []
    example_rows: list[tuple[int, str, bytes, bytes | None, str | None, int]] = []

    with gzip.open(kaikki_path, "rt", encoding="utf-8", errors="replace") as fh:
        for line in fh:
            if not line.strip():
                continue
            try:
                entry = json.loads(line)
            except json.JSONDecodeError:
                continue
            word = entry.get("word")
            if not word:
                continue
            target_ids = lemma_map.get(word) or lemma_map.get(word.lower())
            if not target_ids:
                continue

            # Etymology
            need_etym = [lid for lid in target_ids if lid not in seen_etym]
            if need_etym:
                etym = extract_etymology(entry)
                if etym is not None:
                    origin_lang, summary_z, steps_json_z = etym
                    for lid in need_etym:
                        seen_etym.add(lid)
                        etym_rows.append((lid, origin_lang, summary_z, steps_json_z))

            # Literary examples
            if not (skip_examples_if_tight and is_tight):
                need_ex = [lid for lid in target_ids if examples_count_by_lemma.get(lid, 0) < max_examples_per_lemma]
                if need_ex:
                    exs = extract_examples_for_entry(entry, lang=lang, max_per_entry=max_examples_per_lemma)
                    for rank, kind, text_z, tr_z, attribution in exs:
                        # On tight packs (de/en), skip untranslated usage sentences to stay under 40 MB.
                        if is_tight and kind == "usage" and tr_z is None:
                            continue
                        for lid in need_ex:
                            cur = examples_count_by_lemma.get(lid, 0)
                            if cur < max_examples_per_lemma:
                                examples_count_by_lemma[lid] = cur + 1
                                example_rows.append((lid, kind, text_z, tr_z, attribution, cur + 1))

    conn.executemany(
        "INSERT OR IGNORE INTO etymologies (lemma_id, origin_lang, summary_z, steps_json_z) VALUES (?, ?, ?, ?)",
        etym_rows,
    )
    conn.executemany(
        "INSERT INTO literary_examples (lemma_id, kind, text_z, translation_z, attribution, rank) VALUES (?, ?, ?, ?, ?, ?)",
        example_rows,
    )
    conn.execute(
        "INSERT OR REPLACE INTO pack_meta (key, value) VALUES ('schema_version', ?)",
        (SCHEMA_VERSION,),
    )
    conn.commit()
    conn.execute("ANALYZE")
    conn.execute("VACUUM")
    conn.commit()

    # Safety valve: if pack still exceeds budget, trim lowest-priority usage rows and re-VACUUM.
    if _dir_size_bytes(pack_dir) >= MAX_PACK_SIZE_BYTES - 128 * 1024:
        conn.execute("DELETE FROM literary_examples WHERE kind = 'usage'")
        conn.commit()
        conn.execute("VACUUM")
        conn.commit()
    if _dir_size_bytes(pack_dir) >= MAX_PACK_SIZE_BYTES - 128 * 1024:
        conn.execute("DELETE FROM literary_examples WHERE rank > 1")
        conn.commit()
        conn.execute("VACUUM")
        conn.commit()
    if _dir_size_bytes(pack_dir) >= MAX_PACK_SIZE_BYTES - 128 * 1024:
        conn.execute("DELETE FROM literary_examples")
        conn.commit()
        conn.execute("VACUUM")
        conn.commit()
    if _dir_size_bytes(pack_dir) >= MAX_PACK_SIZE_BYTES - 128 * 1024:
        # Keep etymologies for the highest-frequency lemmas that fit comfortably under 40 MB.
        conn.execute(
            """
            DELETE FROM etymologies
            WHERE lemma_id NOT IN (
                SELECT e.lemma_id
                FROM etymologies e
                JOIN lemmas l ON l.id = e.lemma_id
                ORDER BY l.log_freq DESC
                LIMIT 12000
            )
            """
        )
        conn.commit()
        conn.execute("VACUUM")
        conn.commit()
    if _dir_size_bytes(pack_dir) >= MAX_PACK_SIZE_BYTES - 128 * 1024:
        conn.execute("DELETE FROM etymologies")
        conn.commit()
        conn.execute("VACUUM")
        conn.commit()

    etym_total = conn.execute("SELECT COUNT(*) FROM etymologies").fetchone()[0]
    ex_total = conn.execute("SELECT COUNT(*) FROM literary_examples").fetchone()[0]
    meta = dict(conn.execute("SELECT key, value FROM pack_meta").fetchall())
    conn.close()

    # Refresh manifest.json SHA-256 checksums, size bytes, and schema_version.
    manifest_path = pack_dir / "manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    files_meta: dict[str, dict[str, object]] = {}
    total_bytes = 0
    for p in sorted(pack_dir.rglob("*")):
        if not p.is_file() or p.name == "manifest.json":
            continue
        rel = p.relative_to(pack_dir).as_posix()
        size = p.stat().st_size
        total_bytes += size
        files_meta[rel] = {"size_bytes": size, "sha256": sha256_file(p)}
    manifest["schema_version"] = SCHEMA_VERSION
    manifest["total_bytes"] = total_bytes
    manifest["files"] = files_meta
    manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return {"etymologies": etym_total, "literary_examples": ex_total}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Enrich Poppy language packs with etymologies & literary examples.")
    parser.add_argument("--lang", required=True, help="Language code or 'all'")
    parser.add_argument("--packs-dir", type=Path, default=Path("packs"))
    parser.add_argument("--cache-dir", type=Path, default=Path("data_pipeline/.cache"))
    parser.add_argument("--max-examples", type=int, default=2)
    args = parser.parse_args(argv)

    langs = ALL_LANGS if args.lang == "all" else (args.lang,)
    for lang in langs:
        stats = enrich_pack(
            lang,
            packs_dir=args.packs_dir,
            cache_dir=args.cache_dir,
            max_examples_per_lemma=args.max_examples,
        )
        info = verify_pack(args.packs_dir / f"{lang}.pack")
        size_mb = round(info["total_bytes"] / (1024 * 1024), 2)
        print(
            f"[enrich_pack] {lang}: size={size_mb} MB | "
            f"etymologies={stats['etymologies']} | literary_examples={stats['literary_examples']}"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
