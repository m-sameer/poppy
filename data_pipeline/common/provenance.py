"""Per-row dataset provenance and pronunciation helpers (schema 1.2.0, `SPEC.md §5.2`)."""

from __future__ import annotations

import re
from collections.abc import Iterable
from typing import Any

SHORT_VOWEL_RE = re.compile("[\u064b-\u0652\u0670]")


def source_bits(dataset_ids: Iterable[str]) -> dict[str, int]:
    """Map dataset id -> bit. Bit `i` refers to entry `i` of `pack_meta.datasets_json`."""
    return {ds_id: 1 << i for i, ds_id in enumerate(dataset_ids)}


def romanizations(entry: dict[str, Any]) -> list[str]:
    """Wiktionary romanizations of an entry, in source order (Persian: Classical, then Iranian)."""
    out: list[str] = []
    for form in entry.get("forms") or []:
        text = (form.get("form") or "").strip()
        if text and "romanization" in (form.get("tags") or []) and text not in out:
            out.append(text)
    return out


def vocalized_headword(entry: dict[str, Any]) -> str | None:
    """The fully marked headword, when the source gives one that spells the same word."""
    word = entry.get("word") or ""
    for form in entry.get("forms") or []:
        text = (form.get("form") or "").strip()
        if "canonical" not in (form.get("tags") or []) or not SHORT_VOWEL_RE.search(text):
            continue
        if SHORT_VOWEL_RE.sub("", text) == SHORT_VOWEL_RE.sub("", word):
            return text
    return None
