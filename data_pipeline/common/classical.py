"""Medieval Arabic dictionaries, attached to roots (`SPEC.md §5.2`, `classical_articles`).

Only three tables of the source database are read. Its other dictionaries are modern,
copyrighted works (Hans Wehr, al-Muʿāṣira, al-Ghanī, al-Wasīṭ, "al-Muḥīṭ") and must never
enter a pack.
"""

from __future__ import annotations

import re
import sqlite3
import tempfile
import zipfile
import zlib
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class ClassicalSource:
    table: str
    title: str
    author: str


# The table called "shihah" holds al-Ṣiḥāḥ itself, not Mukhtār al-Ṣiḥāḥ as the app says.
CLASSICAL_SOURCES = (
    ClassicalSource("maqayeesul_luga", "Maqāyīs al-Lugha", "Ibn Fāris, d. 1004"),
    ClassicalSource("mujamul_shihah", "al-Ṣiḥāḥ", "al-Jawharī, d. c. 1003"),
    ClassicalSource(
        "mufradat_alfajul_quran", "Mufradāt Alfāẓ al-Qurʾān", "al-Rāghib al-Iṣfahānī, d. c. 1108"
    ),
)

CLASSICAL_DDL = """
CREATE TABLE classical_articles (
    id        INTEGER PRIMARY KEY,
    title     TEXT NOT NULL,
    author    TEXT NOT NULL,
    text_z    BLOB NOT NULL
);
CREATE TABLE classical_roots (
    root       TEXT NOT NULL,
    article_id INTEGER NOT NULL REFERENCES classical_articles(id),
    PRIMARY KEY (root, article_id)
) WITHOUT ROWID;
"""

# Notes and verse numbers added by the modern editors, not part of the medieval text.
_EDITOR_NOTE = re.compile(r"\[\[.*?\]\]+", re.S)
_VERSE_NUMBER = re.compile(r"^\s*\d+\s*(?:-\s*|$)", re.M)
# Shorter "articles" are fragments of the digital copy, such as a lone "أبو زيد:".
_MIN_LETTERS = 12
_MARKS = re.compile(r"[\u064b-\u0652\u0670\u0640]")
_HAMZA = re.compile("[أإآؤئ]")
_ANY_ALIF_HAMZA = re.compile("[أإآؤئء]")


def clean_article(raw: str) -> str:
    """The author's text: editors' notes out, `|` as line breaks."""
    text = _EDITOR_NOTE.sub("", raw).replace("|", "\n").replace("\u200d", "")
    text = _VERSE_NUMBER.sub("", text)
    text = re.sub(r"[ \t]+", " ", text)
    text = re.sub(r" +([،؛.:])", r"\1", text)
    return "\n".join(line.strip() for line in text.splitlines() if line.strip())


def _bare(text: str) -> str:
    return _MARKS.sub("", text)


def fold_headword(word: str) -> str:
    """One spelling for every hamza; an initial bare alif is a hamza (`انس` = `أنس`)."""
    word = _HAMZA.sub("ء", _bare(word))
    return "ء" + word[1:] if word.startswith("ا") else word


def _article_key(root: str, articles: dict[str, str]) -> str | None:
    """The folded headword under which `articles` (headword -> text) treats `root`.

    Dictionaries spell doubled, hollow and weak roots differently (`عد`, `دار`, `علا`). A
    spelling that could also belong to another root counts only if the article itself
    uses the root's own letters.
    """
    letters = root.split("-")
    key = fold_headword("".join(letters))
    if key in articles:
        return key
    first, last = letters[0], letters[-1]

    def mentions(candidate: str, word: str) -> int:
        """How often `word` stands at the start of a word (after "and", "the", ...)."""
        text = _ANY_ALIF_HAMZA.sub("ء", _bare(articles[candidate]))
        word = _ANY_ALIF_HAMZA.sub("ء", word)
        return len(re.findall(rf"(?<![ء-ي])[وفبكل]?(?:ال)?{word}", text))

    if len(letters) == 3 and letters[1] == last:
        short = key[:-1]
        if short in articles and (
            mentions(short, first + last + last)
            or re.search(
                f"{first}[\u064b-\u0650\u0652]?{last}[\u064b-\u0650]?\u0651", articles[short]
            )
            or re.search(f"{first}[\u064b-\u0650\u0652]?{last}\u0651", articles[short])
        ):
            return short
    if last in "وي":
        for ending in "اى":
            if key[:-1] + ending in articles:
                return key[:-1] + ending
        # Ibn Fāris treats و and ي together where he says "and the weak letter".
        sibling = key[:-1] + ("ي" if last == "و" else "و")
        if sibling in articles and "المعتل" in _bare(articles[sibling])[:120]:
            return sibling
    if last in "أء" and key[:-1] + "ا" in articles and mentions(key[:-1] + "ا", "".join(letters)):
        return key[:-1] + "ا"
    if len(letters) == 3 and letters[1] in "وي":
        hollow = key[0] + "ا" + key[2]
        sibling = first + ("ي" if letters[1] == "و" else "و") + last
        if hollow in articles and mentions(hollow, "".join(letters)) > 2 * mentions(
            hollow, sibling
        ):
            return hollow
    return None


def link_roots(roots: list[str], rows: list[tuple[str, str]]) -> dict[str, str]:
    """Map each pack root to its article text. `rows` are (headword, raw article)."""
    spellings: dict[str, list[tuple[str, str]]] = defaultdict(list)
    for headword, raw in rows:
        text = clean_article(raw or "")
        if len(re.findall("[ء-ي]", text)) >= _MIN_LETTERS:
            spellings[fold_headword(headword)].append((headword, text))
    articles = {key: entries[0][1] for key, entries in spellings.items()}
    linked: dict[str, str] = {}
    for root in roots:
        key = _article_key(root, articles)
        if key is None:
            continue
        plain = root.replace("-", "")
        # `أبن` and `ابن` fold together: the exact spelling wins.
        linked[root] = next((t for h, t in spellings[key] if h == plain), articles[key])
    return linked


def add_classical_articles(conn: sqlite3.Connection, archive: Path) -> dict[str, int]:
    """Create and fill the classical tables; returns linked roots per dictionary."""
    conn.executescript(CLASSICAL_DDL)
    roots = [
        r
        for (r,) in conn.execute(
            "SELECT DISTINCT root FROM lemmas WHERE root IS NOT NULL ORDER BY root"
        )
    ]
    counts: dict[str, int] = {}
    next_id = 1
    with tempfile.TemporaryDirectory() as tmp, zipfile.ZipFile(archive) as zf:
        source = sqlite3.connect(zf.extract("db.sqlite", tmp))
        try:
            for spec in CLASSICAL_SOURCES:
                rows = source.execute(
                    f"SELECT word, meanings FROM {spec.table} ORDER BY CAST(id AS INTEGER)"
                ).fetchall()
                linked = link_roots(roots, rows)
                ids: dict[str, int] = {}
                for root, text in linked.items():
                    if text not in ids:
                        ids[text] = next_id
                        conn.execute(
                            "INSERT INTO classical_articles (id, title, author, text_z) VALUES (?, ?, ?, ?)",
                            (
                                next_id,
                                spec.title,
                                spec.author,
                                zlib.compress(text.encode("utf-8"), 9),
                            ),
                        )
                        next_id += 1
                    conn.execute(
                        "INSERT INTO classical_roots (root, article_id) VALUES (?, ?)",
                        (root, ids[text]),
                    )
                counts[spec.title] = len(linked)
        finally:
            source.close()
    return counts
