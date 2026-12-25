"""Vowelled training text and the comparison used to score it."""

from __future__ import annotations

import re
import unicodedata
from dataclasses import dataclass
from pathlib import Path

WORD = re.compile("[\u0621-\u063a\u0640-\u0652\u0670\u0671]+")
MARKS = re.compile("[\u064b-\u0652\u0670\u0640]")
FATHA, DAMMA, KASRA, SUKUN = "\u064e\u064f\u0650\u0652"
MIN_MARKED_SHARE = 0.5


def bare(word: str) -> str:
    return MARKS.sub("", word)


def heard(word: str) -> str:
    """The word as pronounced, without the choices on which careful editors differ.

    Not counted: sukun, the dagger alif, a fatha written before a long alif, a mark on a bare
    alif and the kasra under `إ`. All of them can be left out without changing the reading.
    """
    letters: list[tuple[str, set[str]]] = []
    for ch in unicodedata.normalize("NFC", word):
        if MARKS.match(ch):
            if letters and ch != "\u0640":
                letters[-1][1].add(ch)
        else:
            letters.append((ch, set()))
    out = []
    for i, (letter, marks) in enumerate(letters):
        marks = marks - {SUKUN, "\u0670"}
        if letter in "اٱ":
            marks = marks - {FATHA, DAMMA, KASRA}
        if letter == "إ":
            marks = marks - {KASRA}
        following = letters[i + 1][0] if i + 1 < len(letters) else ""
        if following and following in "اى":
            marks = marks - {FATHA}
        out.append(letter + "".join(sorted(marks)))
    return "".join(out)


@dataclass
class Token:
    marked: str
    gap: str  # text between the previous word and this one

    @property
    def is_marked(self) -> bool:
        """Whether an editor vowelled the word, so that it can teach or test anything."""
        letters = bare(self.marked)
        marks = len(self.marked) - len(letters)
        return marks >= max(1, MIN_MARKED_SHARE * (len(letters) - 1))


def read(path: Path) -> list[list[Token]]:
    lines = []
    for line in path.read_text(encoding="utf-8").splitlines():
        tokens, end = [], 0
        for hit in WORD.finditer(line):
            if bare(hit.group()):
                tokens.append(Token(hit.group(), line[end : hit.start()]))
                end = hit.end()
        if tokens:
            lines.append(tokens)
    return lines
