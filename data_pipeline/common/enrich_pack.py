"""Enrich compiled language packs with compressed etymologies & literary examples (schema 1.1.0+).

Streams cached Kaikki.org JSONL.gz dumps line-by-line, attaches `etymologies` and
`literary_examples` to matching `lemmas.id` rows, refreshes `schema_version`,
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
from importlib import import_module
from pathlib import Path

from data_pipeline.common.download import sha256_file
from data_pipeline.common.etymology import extract_etymology
from data_pipeline.common.examples import extract_examples_for_entry
from data_pipeline.common.schema_sql import SCHEMA_VERSION
from data_pipeline.common.verify_pack import MAX_PACK_SIZE_BYTES, verify_pack

# Enrichment stops here, leaving room under the hard cap for later pack growth.
TARGET_PACK_SIZE_BYTES = MAX_PACK_SIZE_BYTES - 1024 * 1024

ALL_LANGS = ("de", "en", "ar", "fa", "ur")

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
    gloss_by_id: dict[int, str] = {}
    for lemma_id, lemma, lemma_unvoc, gloss in conn.execute(
        "SELECT id, lemma, lemma_unvocalized, gloss FROM lemmas"
    ):
        gloss_by_id[lemma_id] = gloss
        keys = {lemma, lemma.lower()}
        if lemma_unvoc:
            keys.add(lemma_unvoc)
            keys.add(lemma_unvoc.lower())
        for k in keys:
            lemma_map.setdefault(k, []).append(lemma_id)

    # Homographs share a spelling but not a history. An entry whose gloss is the lemma's
    # own gloss is that lemma's entry and always wins; other entries with the same
    # spelling are only a fallback for lemmas that never see their own entry.
    extract_gloss = getattr(import_module(f"data_pipeline.langs.{lang}"), "_extract_gloss", None)

    # Check pack headroom so we stay comfortably under 40 MB.
    non_db_bytes = _dir_size_bytes(pack_dir) - db_path.stat().st_size
    db_budget = MAX_PACK_SIZE_BYTES - non_db_bytes - 512 * 1024  # 512 KB safety margin
    is_tight = (db_path.stat().st_size > db_budget - 4 * 1024 * 1024)
    if is_tight:
        # Compact empty JSON arrays in morph_forms if present.
        conn.execute("UPDATE morph_forms SET morphemes_json = '' WHERE morphemes_json = '[]'")

    own_entry_seen: set[int] = set()
    etym_by_lemma: dict[int, tuple[str | None, bytes, bytes | None]] = {}
    examples_by_lemma: dict[int, list[tuple[str, bytes, bytes | None, str | None]]] = {}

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

            entry_gloss = extract_gloss(entry) if extract_gloss else ""
            own_ids = [lid for lid in target_ids if entry_gloss and gloss_by_id[lid] == entry_gloss]
            for lid in own_ids:
                if lid not in own_entry_seen:
                    own_entry_seen.add(lid)
                    etym_by_lemma.pop(lid, None)
                    examples_by_lemma.pop(lid, None)
            target_ids = own_ids or [lid for lid in target_ids if lid not in own_entry_seen]

            # Etymology
            need_etym = [lid for lid in target_ids if lid not in etym_by_lemma]
            if need_etym:
                etym = extract_etymology(entry)
                if etym is not None:
                    for lid in need_etym:
                        etym_by_lemma[lid] = etym

            # Literary examples
            if not (skip_examples_if_tight and is_tight):
                need_ex = [lid for lid in target_ids if len(examples_by_lemma.get(lid, ())) < max_examples_per_lemma]
                if need_ex:
                    exs = extract_examples_for_entry(entry, lang=lang, max_per_entry=max_examples_per_lemma)
                    for rank, kind, text_z, tr_z, attribution in exs:
                        # On tight packs (de/en), skip untranslated usage sentences to stay under 40 MB.
                        if is_tight and kind == "usage" and tr_z is None:
                            continue
                        for lid in need_ex:
                            kept = examples_by_lemma.setdefault(lid, [])
                            if len(kept) < max_examples_per_lemma:
                                kept.append((kind, text_z, tr_z, attribution))

    conn.executemany(
        "INSERT OR IGNORE INTO etymologies (lemma_id, origin_lang, summary_z, steps_json_z) VALUES (?, ?, ?, ?)",
        [(lid, *etym) for lid, etym in etym_by_lemma.items()],
    )
    conn.executemany(
        "INSERT INTO literary_examples (lemma_id, kind, text_z, translation_z, attribution, rank) VALUES (?, ?, ?, ?, ?, ?)",
        [
            (lid, *example, rank)
            for lid, kept in examples_by_lemma.items()
            for rank, example in enumerate(kept, start=1)
        ],
    )
    conn.execute(
        "INSERT OR REPLACE INTO pack_meta (key, value) VALUES ('schema_version', ?)",
        (SCHEMA_VERSION,),
    )
    conn.commit()
    conn.execute("ANALYZE")
    conn.execute("VACUUM")
    conn.commit()

    # Trim to the target size, least useful rows first. Etymologies and examples are
    # both kept for the most frequent lemmas rather than dropping either one outright.
    trims = ["DELETE FROM literary_examples WHERE kind = 'usage' AND translation_z IS NULL"]
    for keep in range(50_000, -1, -2_500):
        for table in ("literary_examples", "etymologies"):
            trims.append(
                f"DELETE FROM {table} WHERE lemma_id NOT IN "
                f"(SELECT id FROM lemmas ORDER BY log_freq DESC, id LIMIT {keep})"
            )
    for trim in trims:
        if _dir_size_bytes(pack_dir) <= TARGET_PACK_SIZE_BYTES:
            break
        conn.execute(trim)
        conn.commit()
        conn.execute("VACUUM")
        conn.commit()

    # Kept in the manifest because the README tables are checked where lexicon.db is absent.
    tables = ("lemmas", "morph_forms", "etymologies", "literary_examples")
    counts = {table: conn.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0] for table in tables}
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
    manifest["counts"] = counts
    manifest["files"] = files_meta
    manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return {"etymologies": counts["etymologies"], "literary_examples": counts["literary_examples"]}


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
