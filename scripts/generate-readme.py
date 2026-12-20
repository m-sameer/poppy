#!/usr/bin/env python3
"""Idempotently generate dynamic README.md sections from packs/*/manifest.json and golden_tests.json.

Safe to run repeatedly or inside a git pre-commit hook: produces identical output
when pack manifests and golden test counts have not changed.

Usage:
    python3 scripts/generate-readme.py          # updates README.md in place
    python3 scripts/generate-readme.py --check  # exits 1 if README.md is out of date
"""

from __future__ import annotations

import argparse
import json
import re
import sqlite3
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
README_PATH = ROOT / "README.md"
PACKS_DIR = ROOT / "packs"
GOLDEN_PATH = ROOT / "tests" / "golden_tests.json"

LANG_NAMES = {
    "de": "German",
    "en": "English",
    "ar": "Arabic",
    "fa": "Persian",
    "ur": "Urdu",
    "he": "Hebrew",
    "hi": "Hindi",
    "az": "Azerbaijani",
    "sd": "Sindhi",
    "pa": "Punjabi",
    "bn": "Bengali",
    "tr": "Turkish",
}
LANG_ORDER = ("de", "en", "ar", "fa", "ur", "he", "hi", "az", "sd", "pa", "bn", "tr")

PACK_START = "<!-- BEGIN:PACK_STATS -->"
PACK_END = "<!-- END:PACK_STATS -->"
LIC_START = "<!-- BEGIN:LICENSES -->"
LIC_END = "<!-- END:LICENSES -->"


def _pack_counts(db_path: Path) -> tuple[str, str, str]:
    if not db_path.is_file():
        return "—", "—", "—"
    conn = sqlite3.connect(str(db_path))
    try:
        lemmas = f"{conn.execute('SELECT COUNT(*) FROM lemmas').fetchone()[0]:,}"
        etym = 0
        ex = 0
        tables = {
            r[0]
            for r in conn.execute("SELECT name FROM sqlite_master WHERE type='table'")
        }
        if "etymologies" in tables:
            etym = conn.execute("SELECT COUNT(*) FROM etymologies").fetchone()[0]
        if "literary_examples" in tables:
            ex = conn.execute("SELECT COUNT(*) FROM literary_examples").fetchone()[0]
        return lemmas, f"{etym:,}", f"{ex:,}"
    finally:
        conn.close()


def _load_manifests() -> list[dict[str, object]]:
    manifests: list[dict[str, object]] = []
    for code in LANG_ORDER:
        mpath = PACKS_DIR / f"{code}.pack" / "manifest.json"
        if not mpath.is_file():
            continue
        data = json.loads(mpath.read_text(encoding="utf-8"))
        manifests.append(data)
    return manifests


def build_pack_stats_block(manifests: list[dict[str, object]]) -> str:
    golden_count = 0
    if GOLDEN_PATH.is_file():
        golden_count = len(json.loads(GOLDEN_PATH.read_text(encoding="utf-8")).get("cases", []))

    lines = [
        PACK_START,
        "| Language Pack | Schema | Size on Disk (`< 40 MB`) | Lemmas | Etymologies | Literary Examples |",
        "| :--- | :---: | :---: | ---: | ---: | ---: |",
    ]
    for m in manifests:
        code = str(m["lang"])
        name = LANG_NAMES.get(code, code.upper())
        schema = str(m.get("schema_version", "1.0.0"))
        size_mb = float(m.get("total_bytes", 0)) / (1024 * 1024)
        lemmas, etym, ex = _pack_counts(PACKS_DIR / f"{code}.pack" / "lexicon.db")
        lines.append(
            f"| **{name}** (`{code}.pack`) | `{schema}` | **{size_mb:.2f} MB** | {lemmas} | {etym} | {ex} |"
        )
    lines.append("")
    lines.append(
        f"> Automatically generated from `packs/*/manifest.json` and `tests/golden_tests.json` "
        f"(**{len(manifests)} languages**, **{golden_count} golden test cases**) via `scripts/generate-readme.py`."
    )
    lines.append(PACK_END)
    return "\n".join(lines)


def build_licenses_block(manifests: list[dict[str, object]]) -> str:
    lines = [
        LIC_START,
        "| Language | Datasets Used | Licenses |",
        "| :--- | :--- | :--- |",
    ]
    for m in manifests:
        code = str(m["lang"])
        name = LANG_NAMES.get(code, code.upper())
        ds_names = ", ".join(str(d.get("name", "")) for d in m.get("datasets", []) if isinstance(d, dict))
        licenses = str(m.get("licenses_summary", ""))
        lines.append(f"| **{name} (`{code}`)** | {ds_names} | {licenses} |")
    lines.append(LIC_END)
    return "\n".join(lines)


def _replace_or_append(text: str, start: str, end: str, block: str) -> str:
    pattern = re.compile(re.escape(start) + r".*?" + re.escape(end), re.DOTALL)
    if pattern.search(text):
        return pattern.sub(block, text, count=1)
    return text.rstrip() + "\n\n" + block + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true", help="Exit 1 if README.md would change")
    args = parser.parse_args(argv)

    manifests = _load_manifests()
    original = README_PATH.read_text(encoding="utf-8")
    updated = _replace_or_append(original, PACK_START, PACK_END, build_pack_stats_block(manifests))
    updated = _replace_or_append(updated, LIC_START, LIC_END, build_licenses_block(manifests))

    if updated == original:
        print("[generate-readme] README.md is already up to date.")
        return 0

    if args.check:
        print("[generate-readme] README.md is out of date. Run: python3 scripts/generate-readme.py", file=sys.stderr)
        return 1

    README_PATH.write_text(updated, encoding="utf-8")
    print(f"[generate-readme] Updated README.md for {len(manifests)} language packs.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
