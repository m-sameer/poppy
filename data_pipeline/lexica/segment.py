"""Split the running text of a dictionary into entries.

Layouts, as used in `books.py`:

- `heading`  Shamela marks each entry as a heading: `(وطح)`, `[منن]`, `مقلوبه: (ج ش ع)`.
- `line`     A line opens with the unvowelled root and a colon: `قنبر: قَنْبَرُ، بالفتح…`.
- `bare`     The same without a colon: `رحض هي عرق الحمى…`.
- `bracket`  A line opens with the root in brackets: `[هرج] والهرج: الفتنة…`. Headings count too.
- `paren`    A line opens with the root in parentheses: `(ر ح م): الرحم…`.
- `letters`  The root stands on a line of its own, letter by letter: `ر ج ي`.
- `term`     A line opens with a term of up to four words and a colon.
- `qamus`    Bullets in chapters named after the last and first root letter.

In `line` and `bare` any word could open a line, so the text after it must use the root.
"""

from __future__ import annotations

import html
import re
from dataclasses import dataclass, field

MARKS = re.compile("[\u064b-\u065f\u0670\u0640\u06d6-\u06ed]")
LETTER = "\u0621-\u063a\u0641-\u064a"
_TITLE = re.compile(r"<span data-type=['\"]?title['\"]?[^>]*>(.*?)</span>", re.S)
_TAG = re.compile(r"<[^>]+>")
# Footnote signs and manuscript page numbers added by editors.
_EDITOR = re.compile(
    r"\s*(?:\(¬[^)]*\)|«[0-9٠-٩]+»|\([0-9٠-٩]{1,4}\)|\([0-9٠-٩]+ ?/ ?[أبab]\)|\*{3})"
)
# A root spelled letter by letter: `ر ض ن`. Letters that do not join may stand together: `وب ر`.
_APART = re.compile(
    f"(?:^|[^{LETTER}] *| )((?:[{LETTER}] ){{1,4}}[{LETTER}])(?![{LETTER}])(?! ?[{LETTER}])"
)
# A line that can open an entry, and so never continues the page before.
_OPENS = re.compile(
    f"^(?:[{LETTER}]{{2,6}}\\s*:|[•(\\[]|[{LETTER}]{{1,2}}(?: [{LETTER}]{{1,2}}){{1,4}}$)"
)
# Headings that announce a part of the book, not a word.
_CHAPTER = re.compile(
    r"^(?:و?من )?(?:باب|بَاب|أبواب|ابواب|فصل|فصول|حرف|كتاب|مقدمة|خطبة|خاتمة|ذكر|القسم|الجزء|المجلد|فهرس|تم|مدخل|سورة|تنبيه|فائدة|التعليق|صور|ما جاء)(?:\b|$)"
)
_LETTER_NAMES = {
    "الهمزة": "ء", "الالف": "ا", "الباء": "ب", "التاء": "ت", "الثاء": "ث", "الجيم": "ج", "الحاء": "ح", "الخاء": "خ",
    "الدال": "د", "الذال": "ذ", "الراء": "ر", "الزاي": "ز", "الزاى": "ز", "السين": "س", "الشين": "ش", "الصاد": "ص",
    "الضاد": "ض", "الطاء": "ط", "الظاء": "ظ", "العين": "ع", "الغين": "غ", "الفاء": "ف", "القاف": "ق", "الكاف": "ك",
    "اللام": "ل", "الميم": "م", "النون": "ن", "الهاء": "ه", "الواو": "و", "الياء": "ي",
}  # fmt: skip
# Words that open a line with a colon without being entries.
_NOT_ROOTS = set(
    "قال وقال قالت وقالت قلت وقلت يقال ويقال قالوا وقالوا قوله وقوله قيل وقيل يعني أي اي انشد وانشد روي وروي يقول ويقول "
    "قول وقول غيره وغيره مثل ومثل نحو ونحو منه ومنه فقال فقالت تقول وتقول اراد واراد ابو وابو ابن وابن بيت شعر الليث "
    "شمر ثعلب الفراء الاصمعي سيبويه اخر واخر بعضهم وبعضهم الشاعر الراجز وانشدوا مسالة تنبيه فائدة حديث وحديث".split()
)


@dataclass
class Entry:
    head: str
    root: bool
    text: list[str] = field(default_factory=list)


def bare(text: str) -> str:
    return MARKS.sub("", text)


def fold(text: str) -> str:
    """Letters only, one shape per letter that scribes interchange."""
    text = re.sub(f"[^{LETTER}]", "", bare(text))
    return text.translate(str.maketrans("أإآٱىئؤ", "ااااييو"))


def uses(text: str, root: str, within: int = 260) -> bool:
    """Whether a word near the start of `text` contains the letters of `root` in order."""
    strong = [c for c in fold(root) if c not in "اويء"]
    if not strong:
        return True
    pattern = re.compile(
        ".*".join(strong if len(strong) < 2 or strong[-1] != strong[-2] else strong[:-1])
    )
    return any(pattern.search(fold(word)) for word in text[:within].split())


def heading(text: str) -> tuple[str, bool] | None:
    """Headword of a heading and whether it is a root; `None` for parts of the book."""
    text = bare(html.unescape(_TAG.sub("", text)))
    apart = _APART.search(text.replace("هـ", "ه"))
    if apart and re.search(f"[{LETTER}]{{3}}", text):
        return re.sub(r"\s", "", apart[1]), True
    # `بَابُ: عذر` announces a root, `باب العين` a part of the book.
    text = re.sub(r"^\s*باب\s*:\s*(?=\S+$)", "", text)
    text = re.sub(r"\(?[0-9٠-٩]+\s*[-–.)]?", " ", text).replace("مقلوبه", " ").replace("مقلوب", " ")
    inner = re.search(r"[(\[{﴿]\s*([^)\]}﴾]+?)\s*(?:[)\]}﴾]|$)", text)
    before = re.sub(f"[^{LETTER} ]", " ", text[: inner.start()] if inner else "").split()
    # `ي أس [ييأس]`: the root stands first and the word it explains in brackets.
    text = text if inner and before else inner[1] if inner else text
    text = re.split(r"[:،؛=(\[]", text.strip(" :.،-*•"))[0].strip()
    words = re.sub(f"[^{LETTER} ]", " ", text).split()
    if not words or _CHAPTER.match(" ".join(words)):
        return None
    names = [w.removeprefix("و").translate(str.maketrans("أإآ", "ااا")) for w in words]
    if len(words) in (2, 3, 4, 5) and all(n in _LETTER_NAMES for n in names):
        return "".join(_LETTER_NAMES[n] for n in names), True
    if "مع" in words or len(words) > 4:
        return None
    joined = "".join(words)
    if (
        len(words) > 1
        and max(map(len, words)) <= 2
        and 2 <= len(joined) <= 6
        and len(words) >= len(joined) - 1
    ):
        return joined, True
    if len(joined) < 2:
        return None
    return " ".join(words), len(words) == 1 and 2 <= len(joined) <= 5 and not joined.startswith(
        "ال"
    )


def _opening(line: str, layout: str, after: str) -> tuple[str, bool, str] | None:
    """Headword, whether it is a root, and the rest, if `line` opens an entry. `after` is the
    line that follows, for books that give the root a line of its own."""
    if layout == "heading":
        hit = re.match(
            rf"\s*[\[(]((?:[{LETTER}] ){{2,4}}[{LETTER}])[\])]\s*:?\s*", line.replace("هـ", "ه")
        )
        return (
            (hit[1].replace(" ", ""), True, line.replace("هـ", "ه")[hit.end() :]) if hit else None
        )
    if layout in ("line", "bare"):
        colon = r"\s*(?:-\s*)?:\s*" if layout == "line" else r"\s+"
        # Lisān al-ʿArab writes some roots with a fatha on every letter: `جَفَنَ:`.
        line = re.sub(rf"^((?:[{LETTER}]\u064e){{3,5}})(?=\s*:)", lambda m: bare(m[1]), line)
        hit = re.match(rf"([{LETTER}]{{2,6}}){colon}(?=\S|$)", line)
        if (
            not hit
            or hit[1] in _NOT_ROOTS
            or hit[1].startswith("ال")
            or not uses(f"{line[hit.end() :]} {after}", hit[1])
        ):
            return None
        return hit[1], True, line[hit.end() :]
    if layout in ("bracket", "paren"):
        marks = (r"\[", r"\]") if layout == "bracket" else (r"\(", r"\)")
        hit = re.match(rf"\s*{marks[0]}([^{marks[0]}{marks[1]}]{{2,14}}){marks[1]}\s*:?\s*", line)
        found = hit and heading(hit[1])
        if not found or not uses(line[hit.end() :], found[0]):
            return None
        return *found, line[hit.end() :]
    if layout == "letters":
        letters = line.replace("هـ", "ه").split()
        size = sum(map(len, letters))
        if (
            len(letters) > 1
            and 2 <= size <= 5
            and all(re.fullmatch(f"[{LETTER}]{{1,2}}", c) for c in letters)
        ):
            return "".join(letters), True, ""
        return None
    line = re.sub(r"^[0-9٠-٩]+\s*[-–]\s*", "", line)
    hit = re.match(r"([^:.،؛()\[\]«»]{2,45}?)\s*:\s*(?=\S|$)", line)
    words = bare(hit[1]).split() if hit else []
    if not words or len(words) > 4 or words[0] in _NOT_ROOTS or _CHAPTER.match(" ".join(words)):
        return None
    if (
        words[0].startswith(("و", "ف", "ك"))
        and words[0][1:3] in ("ال", "لل")
        or len("".join(words)) < 3
    ):
        return None
    if not words[0].startswith("ال"):
        return None
    return " ".join(words), False, line[hit.end() :]


def lines(pages: list[str]) -> list[tuple[str, bool]]:
    """The book as lines, each with whether it is a heading. Sentences cut by a page are joined."""
    out: list[tuple[str, bool]] = []
    for page in pages:
        page = re.sub(r"<(?:hr|br)\s*/?>", "\r", page or "")
        cut = 0
        first = True
        for hit in [*_TITLE.finditer(page), None]:
            for part in re.split(r"[\r\n]+", page[cut : hit.start() if hit else len(page)]):
                part = re.sub(
                    r"[ \t\u00a0]+", " ", _EDITOR.sub("", html.unescape(_TAG.sub("", part)))
                ).strip()
                if not re.search(f"[{LETTER}]", part):
                    continue
                ends = not out or out[-1][1] or re.search(r"[.:؟!»)\]]\s*$", out[-1][0])
                if first and not ends and not _OPENS.match(part):
                    out[-1] = (f"{out[-1][0]} {part}", False)
                else:
                    out.append((part, False))
                first = False
            if hit:
                out.append((hit[1], True))
                cut = hit.end()
                first = False
    return out


def _qamus(rows: list[tuple[str, bool]], roots: set[str]) -> list[Entry]:
    """al-Qāmūs names neither root nor word in its headings: a bullet starts a root, whose last
    letter is that of the chapter and whose first is that of the section."""
    by_ends: dict[tuple[str, str], list[str]] = {}
    for root in roots:
        folded = fold(root.replace("ء", "ا"))
        if len(folded) >= 2:
            by_ends.setdefault((folded[0], folded[-1]), []).append(root)
    entries: list[Entry] = []
    first = last = ""
    for text, is_heading in rows:
        if is_heading:
            words = [
                w.translate(str.maketrans("أإآ", "ااا"))
                for w in re.sub(f"[^{LETTER} ]", " ", bare(text)).split()
            ]
            names = [
                _LETTER_NAMES[w.removeprefix("و")]
                for w in words
                if w.removeprefix("و") in _LETTER_NAMES
            ]
            if words and words[0] == "باب" and names:
                last = names[-1]
            elif words and words[0] == "فصل" and names:
                first = names[0]
            continue
        if not text.startswith("•"):
            if entries:
                entries[-1].text.append(text)
            continue
        text = text.lstrip("• ")
        word = re.match(f"[^{LETTER}]*([{LETTER}\u064b-\u0652\u0670\u0640]+)", text)
        entries.append(
            Entry(_qamus_root(fold(word[1]) if word else "", first, last, by_ends), True, [text])
        )
    return [e for e in entries if e.head]


def _qamus_root(word: str, first: str, last: str, by_ends: dict[tuple[str, str], list[str]]) -> str:
    def plain(letter: str) -> str:
        return "ا" if letter == "ء" else letter

    word = word.removeprefix("ال")
    fits = []
    lasts = "وياا" if last in "ويا" and last else plain(last)
    for end in set(lasts):
        for root in by_ends.get((plain(first), end), []):
            strong = [c for c in fold(root.replace("ء", "ا")) if c not in "اوي"]
            if strong and re.search(".*".join(dict.fromkeys(strong)), word):
                # `غصة` is from غصص, not غوص: a weak root counts for less when the word shows none.
                weak = len(root) - len(strong)
                shown = sum(c in "اوي" for c in word[1:]) if weak else 0
                fits.append(
                    (len(set(strong)), min(shown, weak) if shown else -weak, -len(root), root)
                )
    return max(fits)[3] if fits else ""


def segment(
    pages: list[str], layout: str, roots: set[str] = frozenset(), roots_only: bool = False
) -> list[Entry]:
    rows = lines(pages)
    if layout == "qamus":
        return _qamus(rows, roots)
    entries: list[Entry] = []
    open_entry = False
    for i, (text, is_heading) in enumerate(rows):
        if is_heading:
            found = heading(text) if layout in ("heading", "bracket") else None
            open_entry = found is not None
            if found:
                entries.append(Entry(*found))
                # Some headings run on into the article.
                plain = re.sub(r"\s+", " ", _TAG.sub("", html.unescape(text))).strip()
                if len(plain) > 60:
                    entries[-1].text.append(re.sub(r"^.{0,30}?[\])]\s*(?:[:.]\s*)?", "", plain))
            continue
        # Under a bare `مقلوبه` the root opens the text. Elsewhere such letters are the signs by
        # which authors name their sources, as in `(هـ س)`.
        turned = (
            layout != "heading"
            or text.startswith("[")
            or (i and rows[i - 1][1] and "مقلوب" in bare(rows[i - 1][0]))
        )
        opening = (
            _opening(text, layout, rows[i + 1][0] if i + 1 < len(rows) else "") if turned else None
        )
        if opening and entries and opening[1] and entries[-1].head == opening[0]:
            # The same root again is its next section, not a new entry.
            entries[-1].text += [opening[2]] if opening[2] else []
            open_entry = True
        elif opening:
            entries.append(Entry(opening[0], opening[1], [opening[2]] if opening[2] else []))
            open_entry = True
        elif open_entry:
            entries[-1].text.append(text.lstrip(")]:. "))
    entries = [e for e in entries if sum(len(fold(t)) for t in e.text) >= 8]
    if roots_only:
        # Editors' introductions have headings too, but their text does not use them as roots.
        entries = [
            e
            for i, e in enumerate(entries)
            if e.root and (i >= 60 or uses(" ".join(e.text), e.head, 900))
        ]
    return entries


def spellings(entry: Entry) -> set[str]:
    """Other ways the same headword is written: dictionaries differ on weak and doubled roots."""
    head = bare(entry.head)
    out = {head}
    if not entry.root:
        if " " not in head and head.startswith("ال") and len(head) > 4:
            out.add(head[2:])
        return out - {entry.head}
    for form in list(out):
        for hamza in "أإآئؤ":
            form = form.replace(hamza, "ء")
        out |= {form, form.replace("ء", "ا"), form.replace("ء", "أ")}
        if form.startswith("ا"):
            out.add("ء" + form[1:])
    for form in list(out):
        if len(form) == 2:
            out.add(form + form[1])
        elif len(form) == 3 and form[1] == form[2]:
            out.add(form[:2])
        if len(form) == 3 and form[1] == "ا":
            out |= {form[0] + "و" + form[2], form[0] + "ي" + form[2]}
        if len(form) >= 3 and form[-1] in "اىويء":
            # A final hamza is a letter of its own; only weak endings are exchanged.
            if form[-1] != "ء":
                out |= {form[:-1] + "و", form[:-1] + "ي"}
    return out - {entry.head}
