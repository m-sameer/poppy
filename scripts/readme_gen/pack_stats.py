"""Generate the pack statistics table for README.md."""

import json
import sqlite3
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent.parent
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


def _pack_counts(db_path: Path) -> tuple[str, str, str]:
    """Return (lemmas, etymologies, literary_examples) counts from lexicon.db."""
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


def _load_manifests() -> list[dict[str, Any]]:
    """Load all pack manifests in LANG_ORDER."""
    manifests: list[dict[str, Any]] = []
    for code in LANG_ORDER:
        mpath = PACKS_DIR / f"{code}.pack" / "manifest.json"
        if not mpath.is_file():
            continue
        data = json.loads(mpath.read_text(encoding="utf-8"))
        manifests.append(data)
    return manifests


def build_pack_stats_table() -> str:
    """Generate the pack statistics table Markdown."""
    golden_count = 0
    if GOLDEN_PATH.is_file():
        golden_count = len(json.loads(GOLDEN_PATH.read_text(encoding="utf-8")).get("cases", []))

    manifests = _load_manifests()
    lines = [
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
        f"(**{len(manifests)} languages**, **{golden_count} golden test cases**) via `cogapp`."
    )
    return "\n".join(lines)
