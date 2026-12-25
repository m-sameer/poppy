"""Pack verifier enforcing < 40 MB budget, referential integrity, SHA-256, and licenses."""

from __future__ import annotations

import argparse
import json
import sqlite3
import struct
import sys
from pathlib import Path

from data_pipeline.common.classical import CLASSICAL_SOURCES
from data_pipeline.common.download import PROHIBITED_PATTERNS, sha256_file
from data_pipeline.common.schema_sql import REQUIRED_META_KEYS, SCHEMA_VERSION

MAX_PACK_SIZE_BYTES = 40 * 1024 * 1024  # 40 MB hard cap (SPEC.md §1, AGENTS.md §4)
BURNTSUSHI_FST_VERSION = 3


def verify_fst_header_footer(path: Path) -> None:
    """Verify a BurntSushi fst::Map binary has a valid footer version (3)."""
    size = path.stat().st_size
    if size < 36:
        raise ValueError(f"FST file too small ({size} bytes): {path.name}")
    with path.open("rb") as f:
        f.seek(0)
        version, _type = struct.unpack("<QQ", f.read(16))
        if version != BURNTSUSHI_FST_VERSION:
            raise ValueError(
                f"Invalid BurntSushi FST version in {path.name}: expected {BURNTSUSHI_FST_VERSION}, found {version}"
            )


def verify_syntax_component(pack_dir: Path, lang: str, meta: dict[str, str]) -> dict[str, object]:
    """Verify the optional int8 dependency parser component (syntax.bin).

    Structural + recorded-gate checks only: the binary is parsed with the
    canonical stdlib layout (data_pipeline.syntax.format) and the recorded
    dev-UAS / reference in pack_meta are validated. Re-running the model is
    the Rust reference-vector test's job, not the pack verifier's.
    """
    # Imported lazily so packs for languages without a syntax component never
    # depend on the training-side package tree.
    from data_pipeline.syntax.format import parse_syntax_file
    from data_pipeline.syntax.gates import (
        MAX_SYNTAX_BIN_BYTES,
        SYNTAX_FORMAT_VERSION,
        UAS_THRESHOLD,
    )

    bin_path = pack_dir / "syntax.bin"
    size = bin_path.stat().st_size
    if size > MAX_SYNTAX_BIN_BYTES:
        raise ValueError(
            f"syntax.bin size {size} B exceeds the {MAX_SYNTAX_BIN_BYTES} B (1 MB) cap"
        )
    sbin = parse_syntax_file(bin_path)
    if sbin.version != SYNTAX_FORMAT_VERSION:
        raise ValueError(
            f"syntax.bin format version {sbin.version} != expected {SYNTAX_FORMAT_VERSION}"
        )
    if sbin.lang != lang:
        raise ValueError(f"syntax.bin lang '{sbin.lang}' != pack lang '{lang}'")
    if sbin.n_labels <= 0:
        raise ValueError("syntax.bin has no relation labels")
    if sbin.labels[0] != "root":
        raise ValueError("syntax.bin label table must begin with 'root'")

    if lang == "ar" and sbin.scope is None:
        # Trained on the Quran alone; on modern prose half its links are wrong.
        raise ValueError("Arabic syntax.bin must carry the scope that limits it to Quranic text")

    raw = meta.get("syntax")
    if not raw:
        raise ValueError("pack_meta missing 'syntax' key for a pack with syntax.bin")
    sms = json.loads(raw)
    if sms.get("language") != lang:
        raise ValueError(f"pack_meta.syntax.language '{sms.get('language')}' != pack lang '{lang}'")
    if sms.get("format") != SYNTAX_FORMAT_VERSION:
        raise ValueError("pack_meta.syntax.format mismatch")
    if sms.get("features") != "engine":
        raise ValueError(
            "pack_meta.syntax.features must be 'engine': accuracy measured on treebank "
            "word classes does not describe the app"
        )
    uas = sms.get("uas_dev")
    threshold = UAS_THRESHOLD.get(lang)
    if threshold is None:
        raise ValueError(f"no UAS threshold defined for lang '{lang}'")
    if not isinstance(uas, (int, float)) or uas < threshold:
        raise ValueError(f"pack_meta.syntax.uas_dev {uas!r} below threshold {threshold}")
    ref = sms.get("reference")
    if not isinstance(ref, dict) or not isinstance(ref.get("sentence"), str) or not ref["sentence"]:
        raise ValueError("pack_meta.syntax.reference.sentence missing or empty")
    tokens = ref.get("tokens")
    if not isinstance(tokens, list) or not tokens:
        raise ValueError("pack_meta.syntax.reference.tokens missing or empty")
    for i, tok in enumerate(tokens):
        if not isinstance(tok, dict):
            raise ValueError(f"reference token {i} is not an object")
        for field in ("surface", "head", "relation"):
            if field not in tok:
                raise ValueError(f"reference token {i} missing field '{field}'")
        if not isinstance(tok["head"], int) or not (0 <= tok["head"] <= len(tokens)):
            raise ValueError(
                f"reference token {i} head {tok['head']!r} out of range 0..{len(tokens)}"
            )
    roots = sum(1 for t in tokens if t.get("head") == 0)
    if roots != 1:
        raise ValueError(f"reference parse has {roots} roots (expected exactly 1)")

    return {
        "syntax_bytes": size,
        "syntax_uas_dev": uas,
        "syntax_labels": sbin.n_labels,
    }


# Most words of the test texts that may be vowelled wrongly, case endings included, measured
# through the engine (data_pipeline/vocalize/score.py). 7.74 % when the model was added.
MAX_VOWEL_ERRORS = 8.5


def verify_vocalize_component(pack_dir: Path, meta: dict[str, str]) -> dict[str, object]:
    """Check the Arabic vowelling model's identity and recorded accuracy (SPEC.md §4.5)."""
    if not (pack_dir / "vocalize.bin").read_bytes().startswith(b"POPVOC1\0"):
        raise ValueError("vocalize.bin has the wrong magic or version")
    if "vocalize" not in meta:
        raise ValueError("pack_meta missing 'vocalize' key for a pack with vocalize.bin")
    result = json.loads(meta["vocalize"]).get("test_engine")
    if not result:
        raise ValueError("pack_meta.vocalize has no engine test score: run data_pipeline.vocalize.score test --record")
    if result["wer"] > MAX_VOWEL_ERRORS:
        raise ValueError(f"vowelling error rate {result['wer']} % exceeds {MAX_VOWEL_ERRORS} %")
    return {"vowel_errors": result["wer"]}


def verify_pack(pack_dir: Path) -> dict[str, object]:
    """Run all pack integrity, size, license, SQLite, and FST checks.

    Raises ValueError on any violation; returns a summary dict on success.
    """
    pack_dir = pack_dir.resolve()
    if not pack_dir.is_dir():
        raise ValueError(f"Pack directory does not exist: {pack_dir}")

    manifest_path = pack_dir / "manifest.json"
    if not manifest_path.exists():
        raise ValueError(f"Missing manifest.json in {pack_dir}")

    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    lang = manifest.get("lang")
    if not lang or not isinstance(lang, str):
        raise ValueError("manifest.json missing valid 'lang'")
    if manifest.get("schema_version") != SCHEMA_VERSION:
        raise ValueError(
            f"Schema mismatch in manifest.json: expected {SCHEMA_VERSION}, got {manifest.get('schema_version')}"
        )

    # 1. Required files
    required_files = ["manifest.json", "lexicon.db", "surface.fst", "stems.fst", f"LICENSE-{lang}.txt"]
    if lang == "de":
        required_files.append("charsplit.fst")
        required_files.append("syntax.bin")  # de ships the int8 dependency parser (S1)
    if lang == "ar":
        required_files += ["vocalize.bin", "syntax.bin"]
    if lang in ("en", "fa"):
        required_files.append("syntax.bin")
    for fname in required_files:
        if not (pack_dir / fname).is_file():
            raise ValueError(f"Missing required pack file: {fname}")

    # 2. Total size budget (< 40 MB)
    all_files = sorted(p for p in pack_dir.rglob("*") if p.is_file())
    total_bytes = sum(p.stat().st_size for p in all_files)
    if total_bytes >= MAX_PACK_SIZE_BYTES:
        raise ValueError(
            f"Pack size {total_bytes / (1024 * 1024):.2f} MB exceeds hard 40 MB budget!"
        )

    # 3. Manifest SHA-256 verification
    manifest_files = manifest.get("files")
    if not isinstance(manifest_files, dict) or not manifest_files:
        raise ValueError("manifest.json missing non-empty 'files' checksum map")

    for rel_name, info in manifest_files.items():
        fpath = pack_dir / rel_name
        if not fpath.is_file():
            raise ValueError(f"File listed in manifest.json does not exist: {rel_name}")
        actual_size = fpath.stat().st_size
        if actual_size != info.get("size_bytes"):
            raise ValueError(
                f"Size mismatch for {rel_name}: manifest={info.get('size_bytes')}, actual={actual_size}"
            )
        actual_sha = sha256_file(fpath)
        if actual_sha != info.get("sha256"):
            raise ValueError(
                f"SHA-256 mismatch for {rel_name}: manifest={info.get('sha256')}, actual={actual_sha}"
            )

    # Ensure every non-manifest file on disk is accounted for in manifest.json
    for p in all_files:
        rel = p.relative_to(pack_dir).as_posix()
        if rel != "manifest.json" and rel not in manifest_files:
            raise ValueError(f"Unaccounted file in pack directory not listed in manifest.json: {rel}")

    # 4. Verify BurntSushi .fst files
    for fst_name in ("surface.fst", "stems.fst", "charsplit.fst"):
        fst_path = pack_dir / fst_name
        if fst_path.exists():
            verify_fst_header_footer(fst_path)

    # 5. SQLite integrity, foreign keys, and metadata checks
    db_path = pack_dir / "lexicon.db"
    conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    try:
        integrity = conn.execute("PRAGMA integrity_check").fetchall()
        if integrity != [("ok",)]:
            raise ValueError(f"SQLite integrity_check failed: {integrity}")

        fk_errors = conn.execute("PRAGMA foreign_key_check").fetchall()
        if fk_errors:
            raise ValueError(f"SQLite foreign_key_check failed: {fk_errors[:5]}")

        meta = dict(conn.execute("SELECT key, value FROM pack_meta").fetchall())
        for key in REQUIRED_META_KEYS:
            if not meta.get(key):
                raise ValueError(f"pack_meta missing or empty required key: '{key}'")

        if meta["lang"] != lang:
            raise ValueError(f"pack_meta lang '{meta['lang']}' != manifest lang '{lang}'")
        if meta["schema_version"] != SCHEMA_VERSION:
            raise ValueError(
                f"pack_meta schema_version '{meta['schema_version']}' != expected '{SCHEMA_VERSION}'"
            )

        datasets = json.loads(meta["datasets_json"])
        if not isinstance(datasets, list) or not datasets:
            raise ValueError("pack_meta.datasets_json must be a non-empty JSON array")

        # License hygiene check (AGENTS.md §3)
        raw_meta_text = (meta["datasets_json"] + " " + meta["licenses_summary"]).lower()
        for pat in PROHIBITED_PATTERNS:
            if pat in raw_meta_text:
                raise ValueError(f"Prohibited dataset reference found in pack_meta: {pat}")

        lemma_count = conn.execute("SELECT COUNT(*) FROM lemmas").fetchone()[0]
        form_count = conn.execute("SELECT COUNT(*) FROM morph_forms").fetchone()[0]
        if lemma_count <= 0:
            raise ValueError("lexicon.db has 0 lemmas")

        # Provenance (schema 1.2.0): every row names at least one known dataset.
        unknown_bit = 1 << len(datasets)
        for table in ("lemmas", "morph_forms"):
            bad = conn.execute(
                f"SELECT COUNT(*) FROM {table} WHERE source_mask <= 0 OR source_mask >= ?", (unknown_bit,)
            ).fetchone()[0]
            if bad:
                raise ValueError(f"{table} has {bad} rows without a valid source_mask")

        extra: dict[str, int] = {}
        if lang == "ar":
            ar_affixes = conn.execute("SELECT COUNT(*) FROM arabic_affixes").fetchone()[0]
            ar_stems = conn.execute("SELECT COUNT(*) FROM arabic_stems").fetchone()[0]
            ar_compat = {
                row[0]: (row[1], row[2], len(row[3]))
                for row in conn.execute(
                    "SELECT matrix_name, rows, cols, bitset_blob FROM arabic_compat"
                ).fetchall()
            }
            if ar_affixes <= 0 or ar_stems <= 0:
                raise ValueError(
                    f"{lang.upper()} pack missing 3-part analyzer tables (affixes={ar_affixes}, stems={ar_stems})"
                )
            for mat in ("AB", "BC", "AC"):
                if mat not in ar_compat or ar_compat[mat][2] == 0:
                    raise ValueError(f"{lang.upper()} pack missing compatibility matrix '{mat}'")
            articles = dict(conn.execute("SELECT title, COUNT(*) FROM classical_articles GROUP BY title"))
            if set(articles) != {source.title for source in CLASSICAL_SOURCES}:
                raise ValueError(f"ar pack must hold exactly the approved classical dictionaries, got {sorted(articles)}")
            extra["classical_articles"] = sum(articles.values())
            extra["arabic_affixes"] = ar_affixes
            extra["arabic_stems"] = ar_stems
        else:
            if form_count <= 0:
                raise ValueError(f"{lang} pack has 0 morph_forms")
            mwe_count = conn.execute("SELECT COUNT(*) FROM mwe_patterns").fetchone()[0]
            extra["mwe_patterns"] = mwe_count

        # 5b. Syntax component (S1): optional, but verified when present.
        if (pack_dir / "syntax.bin").is_file():
            extra.update(verify_syntax_component(pack_dir, lang, meta))
        if (pack_dir / "vocalize.bin").is_file():
            extra.update(verify_vocalize_component(pack_dir, meta))
    finally:
        conn.close()

    return {
        "lang": lang,
        "pack_dir": str(pack_dir),
        "total_bytes": total_bytes,
        "total_mb": round(total_bytes / (1024 * 1024), 2),
        "lemmas": lemma_count,
        "morph_forms": form_count,
        "licenses_summary": meta["licenses_summary"],
        **extra,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Verify a compiled Poppy language pack.")
    parser.add_argument("pack_dir", type=Path, help="Path to packs/<lang>.pack directory")
    args = parser.parse_args(argv)

    try:
        summary = verify_pack(args.pack_dir)
    except Exception as exc:
        print(f"[verify_pack] FAILED: {exc}", file=sys.stderr)
        return 1

    print(
        f"[verify_pack] OK: lang={summary['lang']} size={summary['total_mb']} MB "
        f"(limit 40.0 MB), lemmas={summary['lemmas']}, forms={summary['morph_forms']}, "
        f"licenses='{summary['licenses_summary']}'"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
