"""How often is the first reading right? Scored on UD PUD through the real app pipeline.

PUD holds the same 1000 sentences in Arabic and German (CC BY-SA 3.0), so the two languages
can be compared. It is used for measurement only and never ships in a pack. Even-numbered
sentences were used to set the Arabic score costs; quote the odd-numbered half.

    cargo build --release -p morph-cli
    python3 -m data_pipeline.common.score_readings ar path/to/ar_pud-ud-test.conllu
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import unicodedata
from collections import Counter
from concurrent.futures import ThreadPoolExecutor

CLOSED = {"ADP", "CCONJ", "SCONJ", "PRON", "PART", "DET", "AUX"}
# Distinctions the two tag sets draw differently.
MERGED_POS = {"AUX": "VERB", "CCONJ": "CONJ", "SCONJ": "CONJ", "DET": "PRON"}
# Names, numerals and symbols are not what a morphological dictionary is for.
UNSCORED = {"PROPN", "NUM", "X", "SYM", "INTJ"}
ARABIC_CLITICS = {"و", "ف", "ب", "ل", "ك", "س"}


def read_words(path: str) -> list[list[list[dict[str, str]]]]:
    """Sentences -> written words -> the treebank tokens inside each written word."""
    sentences, words, buffer, fused = [], [], [], None
    for line in open(path, encoding="utf-8"):
        line = line.rstrip("\n")
        if not line:
            if buffer:
                words.append(buffer)
            sentences.append(words)
            words, buffer, fused = [], [], None
            continue
        if line.startswith("#"):
            continue
        col = line.split("\t")
        if "-" in col[0]:
            if buffer:
                words.append(buffer)
                buffer = []
            fused = (int(col[0].split("-")[1]), col[1], [])
            continue
        if "." in col[0]:
            continue
        token = {"form": col[1], "lemma": col[2], "pos": col[3]}
        if fused:
            last, surface, parts = fused
            parts.append(token)
            if int(col[0]) == last:
                parts[0]["surface"] = surface
                words.append(parts)
                fused = None
            continue
        if token["pos"] == "PUNCT":
            if buffer:
                words.append(buffer)
                buffer = []
            continue
        buffer.append(token)
        if "SpaceAfter=No" not in col[9]:
            words.append(buffer)
            buffer = []
    if words:
        sentences.append(words)
    return sentences


def main_token(word: list[dict[str, str]]) -> dict[str, str]:
    """The token a reader looks the word up for: `وقال` -> `قال`."""
    content = [t for t in word if t["pos"] not in CLOSED]
    if content:
        return content[0]
    free = [t for t in word if t["pos"] != "CCONJ" and t["form"] not in ARABIC_CLITICS]
    return free[0] if free else word[0]


def comparable(lemma: str, lang: str) -> str:
    """Lemma without the spelling choices on which PUD and CAMeL differ. Vowels stay."""
    if lang != "ar":
        return lemma.lower()
    s = re.sub("\u064e?[`\u0670]", "", lemma)
    s = unicodedata.normalize("NFC", s)
    s = s.replace("ٱِ", "ا").replace("اِ", "ا").replace("ٱ", "ا")
    s = s.replace("\u0652", "").replace("\u0640", "")
    s = re.sub("\u064e(?=[اىآ])", "", s)
    s = re.sub("[\u064b-\u0650]+(?=\u0651?$)", "", s)
    return re.sub("[أإآ]", "ا", s)


def analyze(words: list[str], lang: str, packs: str) -> list[dict]:
    run = subprocess.run(
        [
            "target/release/morph-cli",
            "sentence",
            "--packs",
            packs,
            "--lang",
            lang,
            "--json",
            " ".join(words),
        ],
        capture_output=True,
        text=True,
        check=True,
    )
    return json.loads(run.stdout)["tokens"]


def score(lang: str, path: str, half: int, packs: str = "packs") -> dict[str, float]:
    sentences = [s for i, s in enumerate(read_words(path)) if i % 2 == half]
    surfaces = [
        [w[0].get("surface") or "".join(t["form"] for t in w) for w in s] for s in sentences
    ]
    count: Counter[str] = Counter()
    with ThreadPoolExecutor(8) as pool:
        answers = pool.map(lambda words: analyze(words, lang, packs), surfaces)
        for sentence, words, tokens in zip(sentences, surfaces, answers):
            at = 0
            for word, surface in zip(sentence, words):
                # Poppy may split differently from the treebank; realign on the written form.
                hit = next(
                    (
                        k
                        for k in range(at, min(at + 4, len(tokens)))
                        if tokens[k]["surface"] == surface
                    ),
                    None,
                )
                if hit is not None:
                    at = hit + 1
                gold = main_token(word)
                if hit is None or gold["pos"] in UNSCORED:
                    count["skipped"] += 1
                    continue
                count["words"] += 1
                parses = tokens[hit]["parses"]
                if not parses:
                    count["no_reading"] += 1
                    continue
                top = parses[0]
                pos = MERGED_POS.get(top["pos"], top["pos"]) == MERGED_POS.get(
                    gold["pos"], gold["pos"]
                )
                lemma = comparable(top["lemma"], lang) == comparable(gold["lemma"], lang)
                count["pos"] += pos
                count["lemma"] += lemma
                count["both"] += pos and lemma
    n = count["words"]
    percent = {k: round(100 * count[k] / n, 1) for k in ("both", "lemma", "pos", "no_reading")}
    return {"words": n, "skipped": count["skipped"], **percent}


if __name__ == "__main__":
    for half, name in ((0, "tuning half"), (1, "held-out half")):
        print(sys.argv[1], name, score(sys.argv[1], sys.argv[2], half))
