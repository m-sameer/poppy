"""Generate the badges and supported languages section for README.md."""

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
    "he": "Hebrew",
    "hi": "Hindi",
    "az": "Azerbaijani",
    "sd": "Sindhi",
    "pa": "Punjabi",
    "bn": "Bengali",
    "tr": "Turkish",
}


def _count_languages() -> int:
    """Count available language packs."""
    count = 0
    for manifest in PACKS_DIR.glob("*.pack/manifest.json"):
        if manifest.is_file():
            count += 1
    return count


def _count_golden_tests() -> int:
    """Count golden test cases."""
    if not GOLDEN_PATH.is_file():
        return 0
    data = json.loads(GOLDEN_PATH.read_text(encoding="utf-8"))
    return len(data.get("cases", []))


def _get_supported_langs() -> list[str]:
    """Get list of supported language codes from manifests."""
    langs = []
    for manifest in sorted(PACKS_DIR.glob("*.pack/manifest.json")):
        if manifest.is_file():
            data = json.loads(manifest.read_text(encoding="utf-8"))
            langs.append(str(data.get("lang", "")))
    return langs


def build_badges() -> str:
    """Generate the badges Markdown for the README header."""
    lang_count = _count_languages()
    golden_count = _count_golden_tests()

    return f"""<p align="center">
  <a href="https://github.com/m-sameer/poppy/actions/workflows/ci.yml"><img src="https://github.com/m-sameer/poppy/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <img src="https://img.shields.io/badge/languages-{lang_count}-E63946" alt="{lang_count} languages" />
  <img src="https://img.shields.io/badge/offline-100%25-0F766E" alt="100% offline" />
  <img src="https://img.shields.io/badge/golden_tests-{golden_count}-1D4ED8" alt="{golden_count} golden tests" />
</p>"""


def build_supported_langs() -> str:
    """Generate the supported languages sentence."""
    langs = _get_supported_langs()
    if not langs:
        return "Supports multiple languages."

    formatted = []
    for code in langs:
        name = LANG_NAMES.get(code, code.upper())
        formatted.append(f"**{name}** (`{code}`)")

    if len(formatted) == 1:
        return f"Supports {formatted[0]}."
    elif len(formatted) == 2:
        return f"Supports {formatted[0]} and {formatted[1]}."
    else:
        return f"Supports {', '.join(formatted[:-1])}, and {formatted[-1]}."
