"""Structured etymology extraction from Kaikki.org Wiktionary JSONL entries.

Includes a strict Wiktextract 2026 JSON/HTML leak guard:
- Never stores `etymology_templates[].expansion` (which can contain multi-KB raw JSON/HTML).
- Strips leading `"Etymology tree\\n...\\n▲\\n..."` blocks from `etymology_text`.
- Extracts ancestor chains solely from template `name` and ISO `args`.
"""

from __future__ import annotations

import json
import re
import zlib
from typing import Any

MAX_SUMMARY_CHARS = 280
MAX_STEPS = 8

# Canonical relation mapping from Wiktionary template names.
_TEMPLATE_REL_MAP: dict[str, str] = {
    "inh": "inh",
    "inh+": "inh",
    "inherited": "inh",
    "bor": "bor",
    "bor+": "bor",
    "borrowed": "bor",
    "lbor": "bor",
    "ubor": "bor",
    "der": "der",
    "der+": "der",
    "derived": "der",
    "cog": "cog",
    "cognate": "cog",
    "calque": "calque",
    "cal": "calque",
    "sl": "semantic_loan",
    "semantic loan": "semantic_loan",
    "af": "compound",
    "affix": "compound",
    "compound": "compound",
    "com": "compound",
    "surf": "compound",
    "root": "root",
    "he-root": "root",
    "he-rootbox": "root",
    "ar-root": "root",
}

_TREE_HEADER_RE = re.compile(r"^Etymology tree\s*\n", re.IGNORECASE)
_HTML_TAG_RE = re.compile(r"<[^>]+>")
_MULTISPACE_RE = re.compile(r"\s+")
_SENTENCE_END_RE = re.compile(r"(?<=[.!?])\s+")

# Common ISO 639-1/2/3 language names used in Wiktionary etymology templates.
_LANG_NAME_MAP: dict[str, str] = {
    "en": "English",
    "enm": "Middle English",
    "ang": "Old English",
    "de": "German",
    "gmh": "Middle High German",
    "goh": "Old High German",
    "gmw-pro": "Proto-West Germanic",
    "gem-pro": "Proto-Germanic",
    "ine-pro": "Proto-Indo-European",
    "la": "Latin",
    "VL.": "Vulgar Latin",
    "LL.": "Late Latin",
    "fr": "French",
    "fro": "Old French",
    "xno": "Anglo-Norman",
    "grc": "Ancient Greek",
    "el": "Greek",
    "ar": "Arabic",
    "sem-pro": "Proto-Semitic",
    "afa-pro": "Proto-Afroasiatic",
    "he": "Hebrew",
    "hbo": "Biblical Hebrew",
    "arc": "Aramaic",
    "fa": "Persian",
    "pal": "Middle Persian",
    "peo": "Old Persian",
    "iir-pro": "Proto-Indo-Iranian",
    "ira-pro": "Proto-Iranian",
    "ur": "Urdu",
    "hi": "Hindi",
    "sa": "Sanskrit",
    "pra": "Prakrit",
    "inc-pro": "Proto-Indo-Aryan",
    "bn": "Bengali",
    "pa": "Punjabi",
    "sd": "Sindhi",
    "tr": "Turkish",
    "ota": "Ottoman Turkish",
    "trk-pro": "Proto-Turkic",
    "az": "Azerbaijani",
    "it": "Italian",
    "es": "Spanish",
    "nl": "Dutch",
    "ru": "Russian",
}


def clean_etymology_text(raw_text: str | None) -> str:
    """Strip Wiktextract 'Etymology tree' headers, HTML tags, and truncate cleanly."""
    if not raw_text:
        return ""
    text = raw_text.strip()
    if _TREE_HEADER_RE.match(text):
        # The actual prose summary is the last paragraph after tree lines / '▲'.
        paragraphs = [p.strip() for p in text.split("\n\n") if p.strip()]
        if paragraphs:
            text = paragraphs[-1]
        if "\n" in text:
            lines = [ln.strip() for ln in text.splitlines() if ln.strip() and ln.strip() != "▲"]
            if lines:
                text = lines[-1]

    # Guard against leaked raw JSON/HTML fragments.
    if '{"' in text or "data-id=" in text:
        return ""

    text = _HTML_TAG_RE.sub("", text)
    text = _MULTISPACE_RE.sub(" ", text).strip()
    if not text:
        return ""

    if len(text) <= MAX_SUMMARY_CHARS:
        return text

    # Truncate at sentence boundary if possible.
    cut = text[:MAX_SUMMARY_CHARS]
    parts = _SENTENCE_END_RE.split(cut)
    if len(parts) > 1 and len(parts[0]) >= 40:
        return parts[0].strip()
    return cut.rsplit(" ", 1)[0].rstrip(",;:") + "…"


def extract_etymology_steps(entry: dict[str, Any]) -> tuple[list[dict[str, str]], str | None]:
    """Extract structured etymology steps solely from template names & args (never `expansion`)."""
    templates = entry.get("etymology_templates") or []
    steps: list[dict[str, str]] = []
    seen: set[tuple[str, str, str]] = set()
    origin_lang: str | None = None

    for tpl in templates:
        if not isinstance(tpl, dict):
            continue
        name = str(tpl.get("name") or "").strip().lower()
        rel = _TEMPLATE_REL_MAP.get(name)
        if not rel:
            continue

        args = tpl.get("args") or {}
        if not isinstance(args, dict):
            continue

        lang_code = str(args.get("2") or "").strip()
        term = str(args.get("3") or "").strip()
        if name in ("he-root", "he-rootbox", "ar-root", "root"):
            lang_code = str(args.get("1") or lang_code).strip()
            term = str(args.get("2") or term).strip()

        if not lang_code or len(lang_code) > 20 or "{" in lang_code or "<" in lang_code:
            continue
        if len(term) > 64 or "{" in term or "<" in term:
            term = ""

        lang_name = _LANG_NAME_MAP.get(lang_code, lang_code)
        key = (rel, lang_name, term)
        if key in seen:
            continue
        seen.add(key)

        step: dict[str, str] = {"rel": rel, "lang": lang_name}
        if term and term != "-":
            step["term"] = term
        tr = str(args.get("tr") or "").strip()
        if tr and len(tr) <= 48 and "<" not in tr:
            step["tr"] = tr
        gloss = str(args.get("t") or args.get("gloss") or "").strip()
        if gloss and len(gloss) <= 64 and "<" not in gloss:
            step["gloss"] = gloss

        steps.append(step)
        if origin_lang is None and rel in ("inh", "bor", "der", "root"):
            origin_lang = lang_name

        if len(steps) >= MAX_STEPS:
            break

    return steps, origin_lang


def extract_etymology(entry: dict[str, Any]) -> tuple[str | None, bytes, bytes | None] | None:
    """Return `(origin_lang, summary_z, steps_json_z)` or `None` if entry lacks usable etymology."""
    summary = clean_etymology_text(entry.get("etymology_text"))
    steps, origin_lang = extract_etymology_steps(entry)
    if not summary and not steps:
        return None
    if not summary and steps:
        first = steps[0]
        term_part = f" {first['term']}" if "term" in first else ""
        summary = f"From {first['lang']}{term_part}."
    summary_z = zlib.compress(summary.encode("utf-8"), level=9)
    steps_json_z = (
        zlib.compress(json.dumps(steps, ensure_ascii=False, separators=(",", ":")).encode("utf-8"), level=9)
        if steps
        else None
    )
    return origin_lang, summary_z, steps_json_z
