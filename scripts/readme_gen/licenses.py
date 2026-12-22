"""Generate the dataset licenses table for README.md."""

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


def build_licenses_table() -> str:
    """Generate the dataset licenses table Markdown."""
    manifests = _load_manifests()
    lines = [
        "| Language | Datasets Used | Licenses |",
        "| :--- | :--- | :--- |",
    ]
    for m in manifests:
        code = str(m["lang"])
        name = LANG_NAMES.get(code, code.upper())
        ds_names = ", ".join(
            str(d.get("name", "")) for d in m.get("datasets", []) if isinstance(d, dict)
        )
        licenses = str(m.get("licenses_summary", ""))
        lines.append(f"| **{name} (`{code}`)** | {ds_names} | {licenses} |")
    return "\n".join(lines)
