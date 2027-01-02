"""What the README blocks are made of: pack manifests, test cases and the dictionary catalogue."""

import json
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent.parent

LANGUAGES = {"ar": "Arabic", "de": "German", "fa": "Persian"}


def _read(path: str) -> Any:
    return json.loads((ROOT / path).read_text(encoding="utf-8"))


def manifests() -> dict[str, dict[str, Any]]:
    """The manifest of each language pack, by language code."""
    return {code: _read(f"packs/{code}.pack/manifest.json") for code in LANGUAGES}


def golden_count() -> int:
    """The number of golden test cases."""
    return len(_read("tests/golden_tests.json")["cases"])


def dictionaries() -> list[dict[str, Any]]:
    """The dictionaries offered for download."""
    return _read("crates/morph-core/src/dictionaries/catalogue.json")
