"""Literary example, couplet, quote, idiom, and proverb extraction from Kaikki JSONL dumps."""

from __future__ import annotations

import re
import zlib
from typing import Any

MAX_EXAMPLE_CHARS = 220
MAX_TRANSLATION_CHARS = 180
MAX_ATTRIBUTION_CHARS = 96

# Explicit BiDi override characters that can corrupt UI FSI..PDI isolation.
_BIDI_OVERRIDE_RE = re.compile(r"[\u202A-\u202E]")
_PLACEHOLDER_RE = re.compile(
    r"please add an english translation|\[translit\?\]|\[translation needed\]",
    re.IGNORECASE,
)

# Priority scores (lower is better).
_KIND_PRIORITY = {
    "couplet": 1,
    "idiom": 2,
    "proverb": 3,
    "quote": 4,
    "usage": 5,
}

# Script sanity guards (e.g., exclude Judeo-Persian Hebrew-script quotes from `fa`).
_HEBREW_RE = re.compile(r"[\u0590-\u05FF]")
_ARABIC_RE = re.compile(r"[\u0600-\u06FF]")


def _clean_text(raw: str | None, *, preserve_newlines: bool = False) -> str:
    if not raw:
        return ""
    text = _BIDI_OVERRIDE_RE.sub("", str(raw))
    if preserve_newlines:
        lines = [re.sub(r"[ \t]+", " ", ln).strip() for ln in text.splitlines()]
        text = "\n".join(ln for ln in lines if ln)
    else:
        text = re.sub(r"\s+", " ", text).strip()
    return text


def _script_compatible(lang: str, text: str) -> bool:
    if lang in ("ar", "fa", "ur") and _HEBREW_RE.search(text) and not _ARABIC_RE.search(text):
        return False
    return True


def _format_attribution(ref: str | None) -> str | None:
    if not ref:
        return None
    cleaned = _clean_text(ref, preserve_newlines=False)
    if not cleaned:
        return None
    if len(cleaned) <= MAX_ATTRIBUTION_CHARS:
        return cleaned
    return cleaned[:MAX_ATTRIBUTION_CHARS].rsplit(" ", 1)[0].rstrip(",;:") + "…"


def extract_examples_for_entry(
    entry: dict[str, Any],
    *,
    lang: str,
    max_per_entry: int = 2,
) -> list[tuple[int, str, bytes, bytes | None, str | None]]:
    """Return up to `max_per_entry` tuples of `(rank_key, kind, text_z, translation_z, attribution)`."""
    candidates: list[tuple[int, str, str, str | None, str | None]] = []
    pos = str(entry.get("pos") or "").lower()

    # 1. Standalone proverb entries
    if pos == "proverb":
        word = _clean_text(entry.get("word"), preserve_newlines=True)
        if word and len(word) <= MAX_EXAMPLE_CHARS and _script_compatible(lang, word):
            gloss = None
            for sense in entry.get("senses") or []:
                glosses = sense.get("glosses") or []
                if glosses:
                    gloss = _clean_text(glosses[0])
                    break
            if gloss and not _PLACEHOLDER_RE.search(gloss):
                candidates.append(
                    (
                        _KIND_PRIORITY["proverb"],
                        "proverb",
                        word,
                        gloss[:MAX_TRANSLATION_CHARS],
                        None,
                    )
                )

    # 2. Sense examples (couplets, literary quotes, usage examples) and idiomatic senses
    for sense in entry.get("senses") or []:
        if not isinstance(sense, dict):
            continue
        tags = {str(t).lower() for t in (sense.get("tags") or [])}
        is_idiom = "idiomatic" in tags or pos in ("phrase", "prep_phrase")

        for ex in sense.get("examples") or []:
            if not isinstance(ex, dict):
                continue
            raw_text = ex.get("text")
            if not raw_text:
                continue
            text = _clean_text(raw_text, preserve_newlines=True)
            if not text or len(text) > MAX_EXAMPLE_CHARS or not _script_compatible(lang, text):
                continue

            # Deduplicate Bengali inline romanization appended after newline.
            roman = _clean_text(ex.get("roman"))
            if roman and "\n" in text:
                lines = text.splitlines()
                if len(lines) >= 2 and lines[-1].strip().lower() == roman.lower():
                    text = "\n".join(lines[:-1]).strip()

            raw_tr = ex.get("english") or ex.get("translation")
            translation = _clean_text(raw_tr) if raw_tr else ""
            if translation and _PLACEHOLDER_RE.search(translation):
                translation = ""
            if len(translation) > MAX_TRANSLATION_CHARS:
                translation = (
                    translation[:MAX_TRANSLATION_CHARS].rsplit(" ", 1)[0].rstrip(",;:") + "…"
                )

            ref = _format_attribution(ex.get("ref"))
            is_quote = bool(ref or ex.get("type") == "quote")
            has_newline = "\n" in text

            if is_quote and has_newline:
                kind = "couplet"
            elif is_idiom:
                kind = "idiom"
            elif is_quote:
                kind = "quote"
            else:
                kind = "usage"

            # Prefer translated examples slightly ahead of untranslated ones within the same kind.
            priority = _KIND_PRIORITY[kind] * 10 + (0 if translation else 5)
            candidates.append((priority, kind, text, translation or None, ref))

    if not candidates:
        return []

    candidates.sort(key=lambda item: item[0])
    seen_texts: set[str] = set()
    results: list[tuple[int, str, bytes, bytes | None, str | None]] = []
    for _priority, kind, text, translation, attribution in candidates:
        if text in seen_texts:
            continue
        seen_texts.add(text)
        text_z = zlib.compress(text.encode("utf-8"), level=9)
        tr_z = zlib.compress(translation.encode("utf-8"), level=9) if translation else None
        results.append((len(results) + 1, kind, text_z, tr_z, attribution))
        if len(results) >= max_per_entry:
            break

    return results
