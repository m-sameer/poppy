"""The Extended Quranic Treebank as whole written words, for the Arabic parser.

https://github.com/NoorBayan/Quranic (MIT; also Mendeley Data rk96pn66m4, CC BY 4.0). Every
segment of the Quran has a head and a traditional grammatical role (iʿrāb). Poppy links whole
words, so each word takes the link of the one segment that points outside it, and links to
words the treebank adds for elided subjects and the like pass on to that word's own head.

The archive is a RAR file. Unpacking needs `bsdtar` (macOS has it; `libarchive-tools` on Linux).
"""

from __future__ import annotations

import csv
import subprocess
from collections import OrderedDict
from pathlib import Path

from data_pipeline.common.download import DatasetSpec, download_dataset
from data_pipeline.syntax.conllu import ConlluSentence, ConlluToken

COMMIT = "e791af79b8e4f853610da455b87442cedec49118"
SPEC = DatasetSpec(
    id="quranic-treebank",
    name="Extended Quranic Treebank",
    lang="ar",
    url=f"https://raw.githubusercontent.com/NoorBayan/Quranic/{COMMIT}/corpus/Quranic.rar",
    filename="Quranic.rar",
    license="MIT / CC BY 4.0 (treebank); GPL (Quranic Arabic Corpus)",
    attribution="NoorBayan, Extended Quranic Treebank; builds on the Quranic Arabic Corpus (Kais Dukes)",
    pinned_ref=COMMIT,
    sha256="5ad7bdda8bd67bedaa4fd30a4a118d7c588250b7055f43e85f91390ac2ba7813",
)
# Chapters never trained on, fixed before the first model: long and short, Meccan and Medinan.
HELD_OUT = frozenset({"3", "12", "19", "26", "36", "40", "55", "67", "78"})

# Treebank role -> role shown in the app (`labels.rs`). `subj <<kan>>`, `pred<<in>>` and the
# other sixty per-word variants fold into `isubj`/`ipred`. The rest is `other`.
ROLES = {
    "Subj": "subj", "Pass": "pass", "Obj": "obj", "Pred": "pred", "Poss": "poss",
    "Adj": "adj", "conj": "conj", "App": "app", "circ": "circ", "cog": "cog", "Spec": "spec",
    "prp": "prp", "gen": "gen", "link": "link", "sub": "sub", "neg": "neg", "cond": "cond",
    "rslt": "rslt", "cert": "cert", "Pro": "pro", "res": "res", "exp": "exp", "emph": "emph",
    "voc": "voc",
}  # fmt: skip


def role(label: str) -> str:
    if label == "root":
        return "root"
    if "<<" in label:
        return "irab:isubj" if label.startswith("subj") else "irab:ipred"
    return "irab:" + ROLES.get(label, "other")


def rows(cache_dir: Path | None = None) -> list[dict[str, str]]:
    archive = download_dataset(SPEC, cache_dir=cache_dir).path
    table = archive.parent / "quranic-treebank" / "Quranic.csv"
    if not table.exists():
        table.parent.mkdir(exist_ok=True)
        subprocess.run(["bsdtar", "-xf", archive, "-C", table.parent, "Quranic.csv"], check=True)
    with table.open(encoding="utf-16") as f:
        return list(csv.DictReader(f, delimiter="\t", quoting=csv.QUOTE_NONE))


def _links(
    segments: list[dict[str, str]], typed: bool
) -> list[tuple[tuple[str, str], str, int, str]]:
    """(verse, word), spelling, 0-based head word (-1 = none) and role for one sentence.

    `typed`: write the vocative `يا` as its own word, as people type it (`يا أيها`, not `يَٰٓأَيُّهَا`).
    """
    by_id = {int(s["token_id"]): s for s in segments}
    words: OrderedDict[tuple[str, str], list[int]] = OrderedDict()
    for s in segments:
        if s["location"] != "_":  # `_`: a word understood but not written
            vocative = "-ya" if typed and s["pos"] == "VOC" and s["segment"] == "PREFIX" else ""
            key = (s["verse_id"], s["word_id"] + vocative)
            words.setdefault(key, []).append(int(s["token_id"]))
    word_of = {t: k for k, ids in enumerate(words.values()) for t in ids}
    out = []
    for k, (key, ids) in enumerate(words.items()):
        best: tuple[bool, int, str] | None = None
        for t in ids:
            label, head = by_id[t]["rel_label"], int(by_id[t]["ref_token_id"])
            if label in ("NonRel", "_", ""):
                continue
            if label == "root" or head == t:
                link = (-1, "root")
            else:
                passed = {t}
                while head in by_id and head not in word_of and head not in passed:
                    passed.add(head)
                    unwritten = by_id[head]
                    if unwritten["rel_label"] == "root":
                        head = -1
                        break
                    if unwritten["rel_label"] not in ("NonRel", "_"):
                        label = unwritten["rel_label"]
                    head = int(unwritten["ref_token_id"])
                if head not in word_of:
                    link = (-1, "root")
                elif word_of[head] == k:
                    continue  # inside the word
                else:
                    link = (word_of[head], role(label))
            # The stem or a preposition speaks for the word, before a conjunction or pronoun.
            main = by_id[t]["segment"] == "STEM" or by_id[t]["pos"] == "P"
            if best is None or main > best[0]:
                best = (main, *link)
        _, head_word, name = best or (False, -1, "root")
        spelling = "".join(by_id[t]["uthmani_token"] for t in ids)
        out.append((key, spelling, head_word, name))
    return out


def _unit(words: list[tuple[str, int | None, str]], chapter: str) -> ConlluSentence:
    tokens = [
        ConlluToken(
            id=i + 1,
            word_ids=(i + 1,),
            form=form,
            lemma="",
            upos="",
            feats="",
            head=0 if head is None else head + 1,
            dep="root" if head is None else name,
        )
        for i, (form, head, name) in enumerate(words)
    ]
    return ConlluSentence(tokens=tokens, metadata={"chapter": chapter})


def load(
    cache_dir: Path | None = None, *, typed: bool = False
) -> tuple[list[ConlluSentence], list[ConlluSentence]]:
    """The Quran as (verses, treebank sentences).

    Readers paste verses, so those are what accuracy is measured on. A verse can hold several
    sentences or part of one; a word whose head is in another verse counts as unlinked.
    """
    grouped: OrderedDict[str, list[dict[str, str]]] = OrderedDict()
    for row in rows(cache_dir):
        grouped.setdefault(row["sentence_id"], []).append(row)
    sentences, verses = [], OrderedDict()
    for segments in grouped.values():
        chapter = segments[0]["chapter_id"]
        links = _links(segments, typed)
        if not links:
            continue
        unit = [(form, h if h >= 0 else None, name) for _, form, h, name in links]
        sentences.append(_unit(unit, chapter))
        keys = [(chapter, *key) for key, *_ in links]
        for key, (_, form, head, name) in zip(keys, links):
            verses.setdefault(key[:2], OrderedDict())[key] = (
                form,
                keys[head] if head >= 0 else None,
                name,
            )
    whole = []
    for (chapter, _), words in verses.items():
        at = {key: i for i, key in enumerate(words)}
        whole.append(_unit([(f, at.get(h), n) for f, h, n in words.values()], chapter))
    return whole, sentences


def text(sentence: ConlluSentence) -> str:
    return " ".join(t.form for t in sentence.tokens)
