"""Put the usual English meaning of an Arabic word first.

CAMeL lists a lemma's meanings alphabetically (`in view of the fact; knowing; knowledge;
science`), which says nothing about which one is usual. Wiktionary does: its English entries
name the Arabic word that translates them, and its Arabic entries list senses in an order
chosen by editors. Both are used only to order CAMeL's meanings, never to add one.
"""

from __future__ import annotations

import gzip
import json
import re
import unicodedata
from collections import Counter, defaultdict
from pathlib import Path

WORD_CLASS = {"noun": "NOUN", "name": "NOUN", "verb": "VERB", "adj": "ADJ"}
KEPT_MEANINGS = 3
MAX_GLOSS = 85


def vocalized_key(word: str) -> str:
    """Vocalized Arabic without the spelling choices on which sources differ."""
    s = re.split("[-_]", word)[0]
    s = re.sub("\u064e?\u0670", "", s)
    s = unicodedata.normalize("NFC", s).replace("\u0671", "\u0627")
    s = s.replace("\u0652", "").replace("\u0640", "")
    s = re.sub("\u064e(?=[\u0627\u0649\u0622])", "", s)
    s = re.sub("\u0627\u0650", "\u0627", s)
    return re.sub("[\u064b-\u0650]+(?=\u0651?$)", "", s)


def english_key(meaning: str) -> str:
    text = re.sub(r"\([^)]*\)", " ", meaning).lower()
    return re.sub(r"^(to|the|an?) ", "", " ".join(text.split()))


class GlossOrder:
    def __init__(self) -> None:
        # (Arabic word, word class) -> English word -> number of senses it translates
        self.translations: dict[tuple[str, str], Counter[str]] = defaultdict(Counter)
        # (Arabic word, word class) -> English meaning -> position of its first sense
        self.senses: dict[tuple[str, str], dict[str, int]] = defaultdict(dict)

    def read_translations(self, english_wiktionary: Path) -> None:
        with gzip.open(english_wiktionary, "rt", encoding="utf-8") as lines:
            for line in lines:
                if '"Arabic"' not in line:
                    continue
                entry = json.loads(line)
                found = list(entry.get("translations") or [])
                for sense in entry.get("senses") or []:
                    found += sense.get("translations") or []
                word_class = WORD_CLASS.get(entry.get("pos") or "", "")
                for item in found:
                    if (item.get("lang_code") or item.get("code")) != "ar" or not item.get("word"):
                        continue
                    # `Egyptian-Arabic` and the like: another variety with its own usage.
                    if any(
                        t.endswith("-Arabic") and "Standard" not in t
                        for t in item.get("tags") or []
                    ):
                        continue
                    key = (vocalized_key(item["word"]), word_class)
                    self.translations[key][english_key(entry["word"])] += 1

    def read_entry(self, entry: dict) -> None:
        """Senses of one entry of the Arabic Wiktionary extract."""
        heads = entry.get("head_templates") or [{}]
        vocalized = (heads[0].get("expansion") or "").split(" ")[0] or entry.get("word") or ""
        found = self.senses[(vocalized_key(vocalized), WORD_CLASS.get(entry.get("pos") or "", ""))]
        position = len(found)
        for sense in entry.get("senses") or []:
            for gloss in sense.get("glosses") or []:
                for meaning in re.split("[,;]", re.sub(r"\([^)]*\)", " ", gloss)):
                    found.setdefault(english_key(meaning), position)
                    position += 1

    def arrange(self, lemma: str, upos: str, meanings: list[str]) -> list[str]:
        key = vocalized_key(lemma)
        # Classes that the sources label differently ("before": noun or preposition) share "".
        translated = self.translations.get((key, upos), Counter()) + self.translations.get(
            (key, ""), Counter()
        )
        senses = {**self.senses.get((key, ""), {}), **self.senses.get((key, upos), {})}
        last = len(senses) * 100 + 1
        return sorted(
            meanings,
            key=lambda m: (-translated[english_key(m)], senses.get(english_key(m), last)),
        )

    def gloss(self, lemma: str, upos: str, raw: str) -> str:
        """CAMeL's `a_b;c;d` as a short gloss, usual meanings first."""
        if not raw or raw in ("_", "na", "NONE"):
            return ""
        meanings = [m.replace("_", " ").strip() for m in raw.split(";") if m.strip()]
        text = "; ".join(self.arrange(lemma, upos, meanings)[:KEPT_MEANINGS])
        if len(text) > MAX_GLOSS:
            text = text[: MAX_GLOSS - 3].rsplit(" ", 1)[0] + "..."
        return text
