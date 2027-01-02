"""Universal Dependencies treebanks cut into the words Poppy sees.

A treebank and Poppy disagree on what a word is: "well-known" is three treebank words, "don't"
two, and Poppy has no word for "2005" or a comma. The text is therefore cut by Poppy's own
tokenizer (`morph-cli tokenize`), and the treebank's links are carried over:

  * Treebank words inside one Poppy word merge. The merged word takes the link of the first
    of them that belongs to a word outside, so Persian "ازش" ("from it") is linked as "it".
  * Words Poppy does not have are skipped: what belonged to them belongs to their head.
  * Sentences with a treebank word that Poppy cuts in two ("U.S.", web addresses) are left
    out, because the treebank says nothing about links between the halves.
"""

from __future__ import annotations

import subprocess
from dataclasses import dataclass
from pathlib import Path

from data_pipeline.syntax.conllu import ConlluSentence, ConlluToken
from data_pipeline.syntax.engine_features import CLI


@dataclass(frozen=True)
class Word:
    form: str
    head: int  # 1-based word number, 0 = root
    dep: str


@dataclass(frozen=True)
class RawSentence:
    text: str
    words: dict[int, Word]
    units: list[tuple[int, int, tuple[int, ...]]]  # byte range in `text`, words written there


def read(path: Path) -> list[RawSentence]:
    """Sentences with the byte range of every written unit. Skips the empty words of enhanced graphs."""
    out = []
    for block in path.read_text(encoding="utf-8").split("\n\n"):
        words: dict[int, Word] = {}
        units: list[tuple[int, int, tuple[int, ...]]] = []
        text = ""
        fused_until = 0
        for line in block.splitlines():
            if not line or line.startswith("#"):
                continue
            number, form, _lemma, _upos, _xpos, _feats, head, dep, _deps, misc = line.split("\t")
            if "." in number:
                continue
            if "-" in number:
                first, fused_until = map(int, number.split("-"))
                members = tuple(range(first, fused_until + 1))
            else:
                words[int(number)] = Word(form, int(head), dep)
                if int(number) <= fused_until:
                    continue
                members = (int(number),)
            start = len(text.encode())
            text += form
            units.append((start, len(text.encode()), members))
            if "SpaceAfter=No" not in misc.split("|"):
                text += " "
        if words:
            out.append(RawSentence(text, words, units))
    return out


def tokenize(texts: list[str]) -> list[list[tuple[int, int]]]:
    run = subprocess.run(
        [str(CLI), "tokenize"],
        input="\n".join(texts) + "\n",
        capture_output=True,
        text=True,
        check=True,
    )
    rows = run.stdout.split("\n")[: len(texts)]
    return [[tuple(map(int, cell.split(":"))) for cell in row.split("\t") if cell] for row in rows]


def align(raw: RawSentence, spans: list[tuple[int, int]]) -> ConlluSentence | None:
    """The sentence in Poppy's words, or None when it cannot be carried over."""
    encoded = raw.text.encode()
    place: dict[int, int] = {}  # treebank word -> Poppy word, 1-based
    groups: list[list[int]] = [[] for _ in spans]
    for start, end, members in raw.units:
        hits = [i for i, (a, b) in enumerate(spans) if a < end and start < b]
        if len(hits) > 1:
            return None
        for number in members if hits else ():
            place[number] = hits[0] + 1
            groups[hits[0]].append(number)

    def outer(number: int) -> int:
        """The Poppy word that `number` belongs to; 0 for none."""
        head = raw.words[number].head
        while head and head not in place:
            head = raw.words[head].head
        return place[head] if head else 0

    tokens = []
    for i, ((start, end), group) in enumerate(zip(spans, groups), start=1):
        top = next((n for n in group if outer(n) != i), None)
        if top is None:
            return None
        form = encoded[start:end].decode()
        tokens.append(ConlluToken(i, (i,), form, "_", "_", "_", outer(top), raw.words[top].dep))
    # Merging can close a loop; a tree has none.
    for token in tokens:
        at = token
        for _ in tokens:
            if at.head == 0:
                break
            at = tokens[at.head - 1]
        if at.head != 0:
            return None
    # A word whose head was dropped at the top of the sentence is a root now.
    for token in tokens:
        if token.head == 0:
            token.dep = "root"
    return ConlluSentence(tokens=tokens, metadata={"text": raw.text.strip()})


def with_object_marker(sentence: ConlluSentence) -> ConlluSentence:
    """Persian PerDT calls the object marker after a noun (کتاب را) `case`, like a preposition.
    Universal Dependencies has a name of its own for an object marker, so it gets that."""
    for number, token in enumerate(sentence.tokens, start=1):
        if (
            token.dep == "case"
            and token.head < number
            and sentence.tokens[token.head - 1].dep == "obj"
        ):
            token.dep = "case:acc"
    return sentence


def load(path: Path) -> list[ConlluSentence]:
    raw = read(path)
    spans = tokenize([s.text for s in raw])
    aligned = [align(sentence, cut) for sentence, cut in zip(raw, spans)]
    return [s for s in aligned if s is not None and len(s.tokens) > 1]
