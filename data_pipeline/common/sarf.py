"""Facts for traditional Arabic morphology, ṣarf (`SPEC.md §5.2`, `sarf_verbs`, `sarf_derived`).

The engine conjugates a verb itself, from the pack's stems and endings. What no rule gives is
stored here: the middle vowels of a basic verb (its باب), its verbal nouns (مصدر) and its
participles. Two sources are read:

  * Wiktionary's conjugation of the same verb: same vowelled past, same middle vowels.
  * CAMeL's own lemmas: a word with the verb's root on the pattern that grammar reserves for
    that verb form, such as اِسْتِفْعال for اِسْتَفْعَل. Only words listed there count; none is made up.
"""

from __future__ import annotations

import gzip
import json
import re
import sqlite3
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path

SARF_DDL = """
CREATE TABLE sarf_verbs (
    lemma_id       INTEGER PRIMARY KEY REFERENCES lemmas(id),
    vowels         TEXT,
    masdars        TEXT NOT NULL,
    active         TEXT NOT NULL,
    passive        TEXT NOT NULL
);
CREATE TABLE sarf_derived (
    lemma_id       INTEGER NOT NULL REFERENCES lemmas(id),
    kind           TEXT NOT NULL CHECK (kind IN ('masdar', 'active', 'passive', 'elative')),
    verb_id        INTEGER REFERENCES lemmas(id),
    UNIQUE (lemma_id, kind, verb_id)
);
"""

# Verb pattern -> patterns of its verbal nouns, active and passive participles. Verbal nouns
# that also have other uses (فِعال of فاعَل) are left to Wiktionary.
DERIVED_PATTERNS: dict[str, tuple[tuple[str, ...], str | None, str | None]] = {
    "فَعَل": ((), "فاعِل", "مَفْعُول"),
    "فَعَّل": (("تَفْعِيل",), "مُفَعِّل", "مُفَعَّل"),
    "فاعَل": (("مُفاعَل+َة",), "مُفاعِل", "مُفاعَل"),
    "أَفْعَل": (("إِفْعال",), "مُفْعِل", "مُفْعَل"),
    "تَفَعّل": (("تَفَعُّل",), "مُتَفَعِّل", "مُتَفَعَّل"),
    "تَفاعَل": (("تَفاعُل",), "مُتَفاعِل", "مُتَفاعَل"),
    "اِنْفَعَل": (("اِنْفِعال",), "مُنْفَعِل", None),
    "اِفْتَعَل": (("اِفْتِعال",), "مُفْتَعِل", "مُفْتَعَل"),
    "اِسْتَفْعَل": (("اِسْتِفْعال",), "مُسْتَفْعِل", "مُسْتَفْعَل"),
    "فَعْلَل": (("فَعْلَل+َة",), "مُفَعْلِل", "مُفَعْلَل"),
    "تَفَعْلَل": (("تَفَعْلُل",), "مُتَفَعْلِل", None),
}
BASIC = "فَعَل"
KINDS = ("masdar", "active", "passive")
MAX_FORMS = 4
SEPARATOR = "،"
_VOWEL_LETTER = {"\u064e": "a", "\u064f": "u", "\u0650": "i"}
_MARKS = re.compile("[\u064b-\u0652\u0670]")
_ARABIC = re.compile("[\u0621-\u0652\u0670]+")
_BASIC_VOWELS = re.compile(r"I/([aiu,]+)~([aiu,]+)")


def _norm(form: str) -> str:
    """One order for shadda and vowel, plain alif for hamzat al-wasl, no final short vowel."""
    form = re.sub("([\u064b-\u0650])\u0651", "\u0651\\1", form.replace("ٱ", "ا"))
    # A vowel before its own long letter, and sukun, are written by one source and not the other.
    form = re.sub("\u064e(?=[اى])", "", form).replace("\u0652", "")
    # جَارٍ and جَارِي are one word, and so are مُجْرًى and مُجْرَى.
    form = re.sub("\u064b?ى\u064b?$", "ى", re.sub("\u064d$", "\u0650ي", form))
    return re.sub("(?:\u064e|\u064c)$", "", form)


@dataclass
class VerbEntry:
    """One verb as Wiktionary conjugates it."""

    past_vowels: str
    present_vowels: str
    forms: dict[str, list[str]] = field(default_factory=dict)


def read_wiktionary(path: Path) -> dict[str, list[VerbEntry]]:
    """Vowelled past -> its conjugated entries."""
    tags_of = {
        frozenset({"noun-from-verb"}): "masdar",
        frozenset({"active", "participle"}): "active",
        frozenset({"passive", "participle"}): "passive",
    }
    out: dict[str, list[VerbEntry]] = defaultdict(list)
    with gzip.open(path, "rt", encoding="utf-8") as lines:
        for line in lines:
            if '"ar-conj"' not in line:
                continue
            entry = json.loads(line)
            tables = [t for t in entry.get("inflection_templates", []) if t["name"] == "ar-conj"]
            forms = entry.get("forms", [])
            past = next((f["form"] for f in forms if "canonical" in f.get("tags", [])), None)
            if entry.get("pos") != "verb" or len(tables) != 1 or past is None:
                continue
            spec = tables[0]["args"].get("1", "")
            vowels = _BASIC_VOWELS.match(spec)
            verb = VerbEntry(*(vowels.groups() if vowels else ("", "")))
            for form in forms:
                kind = tags_of.get(frozenset(form.get("tags", [])))
                if form.get("source") == "conjugation" and kind and _ARABIC.fullmatch(form["form"]):
                    # Wiktionary's own doubt: "pass?" means nobody checked that a passive exists.
                    if kind == "passive" and "pass?" in spec:
                        continue
                    known = verb.forms.setdefault(kind, [])
                    if form["form"] not in known:
                        known.append(form["form"])
            out[_norm(past)].append(verb)
    return out


def middle_vowels(root: str, past: list[str], present: list[str]) -> str | None:
    """`a~u` for كَتَبَ يَكْتُبُ, read off a basic verb's active stems."""

    def last_vowel(stems: list[str]) -> str | None:
        longest = max(map(len, map(lambda s: _MARKS.sub("", s), stems)), default=0)
        found = {
            _VOWEL_LETTER[marks[-1]]
            for s in stems
            if len(_MARKS.sub("", s)) == longest
            and (marks := re.findall("[\u064e\u064f\u0650]", s))
        }
        return found.pop() if len(found) == 1 else None

    before, now = last_vowel(past), last_vowel(present)
    letters = root.split("-")
    if before is None or now is None or len(letters) != 3:
        return None
    hollow = letters[1] in "وي" and any("ا" in s for s in past)
    if hollow or letters[1] == letters[2]:
        # The past hides its vowel (خاف, مَسَّ). By rule it is `i` when the present has `a`, and
        # otherwise the ordinary `a`.
        before = "i" if now == "a" else "a"
    return f"{before}~{now}"


def add_sarf(conn: sqlite3.Connection, wiktionary: Path, elatives: set[int]) -> dict[str, int]:
    """Fill the two tables. `elatives` are the lemmas CAMeL marks as comparatives (اسم تفضيل).

    Returns counts for the build log.
    """
    conn.executescript(SARF_DDL)
    conn.executemany(
        "INSERT INTO sarf_derived VALUES (?, 'elative', NULL)", [(i,) for i in sorted(elatives)]
    )
    entries = read_wiktionary(wiktionary)
    lemmas = conn.execute(
        "SELECT id, lemma, pos, root, pattern FROM lemmas WHERE root IS NOT NULL ORDER BY log_freq DESC, id"
    ).fetchall()
    stems: dict[tuple[int, str], list[str]] = defaultdict(list)
    for lemma_id, vocalized, tags in conn.execute(
        "SELECT s.lemma_id, s.vocalized, s.unimorph_tags FROM arabic_stems s "
        "JOIN lemmas l ON l.id = s.lemma_id WHERE l.pos = 'VERB'"
    ):
        tags = tags.split(";")
        tense = next((t for t in ("PST", "PRS") if t in tags), None)
        if tense and "PASS" not in tags:
            stems[lemma_id, tense].append(vocalized)

    by_pattern: dict[tuple[str, str], list[str]] = defaultdict(list)
    by_spelling: dict[tuple[str, str], list[int]] = defaultdict(list)
    rank: dict[tuple[str, str], int] = {}
    for place, (lemma_id, lemma, pos, root, pattern) in enumerate(lemmas):
        if pos in ("NOUN", "ADJ"):
            word = lemma.split("_")[0]
            if word not in by_pattern[root, pattern]:
                by_pattern[root, pattern].append(word)
            by_spelling[root, _norm(word)].append(lemma_id)
            rank.setdefault((root, _norm(word)), place)

    counts = {"verbs": 0, "from Wiktionary": 0, "with verbal noun": 0, "derived words": 0}
    for lemma_id, lemma, pos, root, pattern in lemmas:
        if pos != "VERB":
            continue
        vowels = (
            middle_vowels(root, stems[lemma_id, "PST"], stems[lemma_id, "PRS"])
            if pattern == BASIC
            else None
        )
        past = re.split("[-_]", lemma)[0]
        spelled = entries.get(_norm(past), [])
        found = [
            e
            for e in spelled
            if pattern != BASIC
            or (vowels is not None and vowels[2] in e.present_vowels.split(","))
            or not e.present_vowels  # A weak verb whose vowels follow from its root.
        ]
        if len(spelled) == 1:
            # The one verb with this past; some have two presents (يَنْطُقُ, يَنْطِقُ).
            found = spelled
        patterns = DERIVED_PATTERNS.get(pattern)
        forms: dict[str, list[str]] = {}
        for kind, listed in zip(KINDS, patterns or ((), None, None)):
            seen: dict[str, str] = {}
            for form in [f for e in found for f in e.forms.get(kind, [])]:
                seen.setdefault(_norm(form), form)
            if not seen:
                for wanted in (listed,) if isinstance(listed, str) else listed or ():
                    for form in by_pattern.get((root, wanted), []):
                        seen.setdefault(_norm(form), form)
            # Words the pack lists first, the most frequent at the top.
            order = sorted(seen, key=lambda f: rank.get((root, f), len(lemmas)))[:MAX_FORMS]
            forms[kind] = [seen[f] for f in order]
            for spelling in order:
                for word_id in by_spelling.get((root, spelling), []):
                    added = conn.execute(
                        "INSERT OR IGNORE INTO sarf_derived VALUES (?, ?, ?)",
                        (word_id, kind, lemma_id),
                    )
                    counts["derived words"] += added.rowcount
        conn.execute(
            "INSERT INTO sarf_verbs VALUES (?, ?, ?, ?, ?)",
            (lemma_id, vowels, *(SEPARATOR.join(forms[kind]) for kind in KINDS)),
        )
        counts["verbs"] += 1
        counts["from Wiktionary"] += bool(found)
        counts["with verbal noun"] += bool(forms["masdar"])
    return counts
