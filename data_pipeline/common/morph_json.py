"""Compact `morph_forms.morphemes_json` encoding (schema 1.2.0, `SPEC.md §5.2`).

Each morpheme is a JSON array `[code, surface]` or `[code, surface, gloss]`
instead of an object. The gloss of a `Stem` is omitted when it equals the short
gloss of the row's own lemma, because the engine can rebuild it. The encoding is
lossless: `expand_morphemes(compact_morphemes(x)) == x`.
"""

from __future__ import annotations

import json

TYPE_TO_CODE = {"Stem": "S", "Prefix": "P", "Suffix": "X"}
CODE_TO_TYPE = {code: name for name, code in TYPE_TO_CODE.items()}


def short_gloss(gloss: str, lemma: str) -> str:
    """First clause of a gloss, capped at 32 characters, or the lemma itself."""
    return gloss.split(",")[0].split(";")[0].strip()[:32] or lemma


def compact_morphemes(morphemes_json: str, lemma: str, gloss: str) -> str:
    """Encode a verbose morpheme list; an empty list becomes the empty string."""
    if morphemes_json in ("", "[]"):
        return ""
    default = short_gloss(gloss, lemma)
    out: list[list[str]] = []
    for morph in json.loads(morphemes_json):
        if set(morph) != {"type", "surface", "gloss"}:
            raise ValueError(f"unexpected morpheme keys: {sorted(morph)}")
        row = [TYPE_TO_CODE.get(morph["type"], morph["type"]), morph["surface"]]
        if morph["type"] != "Stem" or morph["gloss"] != default:
            row.append(morph["gloss"])
        out.append(row)
    return json.dumps(out, ensure_ascii=False, separators=(",", ":"))


def expand_morphemes(compact: str, lemma: str, gloss: str) -> list[dict[str, str]]:
    """Inverse of `compact_morphemes` (used by tests and tooling)."""
    if not compact:
        return []
    return [
        {
            "type": CODE_TO_TYPE.get(row[0], row[0]),
            "surface": row[1],
            "gloss": row[2] if len(row) > 2 else short_gloss(gloss, lemma),
        }
        for row in json.loads(compact)
    ]
