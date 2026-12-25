"""Generate the pack statistics table for README.md."""

import json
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
}
LANG_ORDER = ("de", "en", "ar", "fa", "ur")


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
        counts = m["counts"]
        lines.append(
            f"| **{name}** (`{code}.pack`) | `{schema}` | **{size_mb:.2f} MB** "
            f"| {counts['lemmas']:,} | {counts['etymologies']:,} | {counts['literary_examples']:,} |"
        )
    lines.append("")
    lines.append(
        f"> Automatically generated from `packs/*/manifest.json` and `tests/golden_tests.json` "
        f"(**{len(manifests)} languages**, **{golden_count} golden test cases**) via `cogapp`."
    )
    return "\n".join(lines)
