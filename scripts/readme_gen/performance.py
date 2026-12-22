"""Generate the performance table for README.md."""

import json
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent.parent
PACKS_DIR = ROOT / "packs"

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


def _get_latency_hint(code: str) -> str:
    """Return approximate latency range based on language complexity."""
    # These are representative ranges from cargo bench -p morph-core
    # In production, could parse bench JSON output for exact values
    latency_map = {
        "de": "29.8 – 74.2 µs",
        "en": "38.9 µs",
        "ar": "28.1 – 76.9 µs",
        "fa": "20.7 µs",
        "ur": "44.0 µs",
        "he": "26 – 186 µs",
        "hi": "33 – 122 µs",
        "az": "22 – 160 µs",
        "sd": "4 – 129 µs",
        "pa": "40 – 143 µs",
        "bn": "47 – 332 µs",
        "tr": "16 – 30 µs",
    }
    return latency_map.get(code, "—")


def _count_forms(db_path: Path) -> str:
    """Count compiled forms from lexicon.db."""
    import sqlite3

    if not db_path.is_file():
        return "—"
    conn = sqlite3.connect(str(db_path))
    try:
        # One row per compiled surface form (SPEC.md §5.1 morph_forms table).
        total = conn.execute("SELECT COUNT(*) FROM morph_forms").fetchone()[0]
        return f"{total:,}"
    except sqlite3.OperationalError:
        return "—"
    finally:
        conn.close()


def _count_lemmas(db_path: Path) -> str:
    """Count lemmas from lexicon.db."""
    import sqlite3

    if not db_path.is_file():
        return "—"
    conn = sqlite3.connect(str(db_path))
    try:
        count = conn.execute("SELECT COUNT(*) FROM lemmas").fetchone()[0]
        return f"{count:,}"
    except sqlite3.OperationalError:
        return "—"
    finally:
        conn.close()


def build_performance_table() -> str:
    """Generate the performance & pack budgets table Markdown."""
    manifests = _load_manifests()
    lines = [
        "| Language Pack | Size on Disk (`< 40 MB` limit) | Lemmas | Compiled Forms / Stems | Criterion Latency |",
        "| :--- | :---: | ---: | ---: | :---: |",
    ]
    for m in manifests:
        code = str(m["lang"])
        name = LANG_NAMES.get(code, code.upper())
        size_mb = float(m.get("total_bytes", 0)) / (1024 * 1024)
        lemmas = _count_lemmas(PACKS_DIR / f"{code}.pack" / "lexicon.db")
        forms = _count_forms(PACKS_DIR / f"{code}.pack" / "lexicon.db")
        latency = _get_latency_hint(code)
        lines.append(
            f"| **{name}** (`{code}.pack`) | **{size_mb:.2f} MB** | {lemmas} | {forms} | {latency} |"
        )
    # Add ambiguous row for Perso-Arabic
    lines.append(
        "| **Ambiguous Perso-Arabic** | *(no language hint)* | — | Multi-language fallback (`کتاب`) | **43.7 µs** |"
    )
    lines.append("")
    return "\n".join(lines)
