"""Build the downloadable dictionaries as StarDict archives, and their catalogue entries.

    python3 -m data_pipeline.lexica.build [--out dist/dictionaries]

The archives are published as files of the GitHub release `RELEASE`; the apps check each
download against the checksum written to the catalogue here.

Prints for each work how many entries it has, how many are roots the Arabic pack knows, and the
median length, so that a badly split book is noticed.
"""

from __future__ import annotations

import argparse
import hashlib
import html
import json
import sqlite3
import statistics
import struct
import time
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path

from data_pipeline.common.download import CACHE_DIR
from data_pipeline.lexica.books import BOOKS, Book
from data_pipeline.lexica.segment import Entry, fold, segment, spellings

REPO = Path(__file__).resolve().parents[2]
DATASET = "AuthenticIlm/Shamela4_Full_DB"
REVISION = "07554bee488a12955dd5231d08487ae7ce767d1e"
SITE = "https://huggingface.co"
CACHE = CACHE_DIR / "ar" / "shamela"
RELEASE = "https://github.com/m-sameer/poppy/releases/download/dictionaries-1"
CATALOGUE = REPO / "crates" / "morph-core" / "src" / "dictionaries" / "catalogue.json"
# Taj al-ʿArūs comments on al-Qāmūs root by root, so its roots are those of al-Qāmūs.
TAJ = 2502


def _get(url: str) -> tuple[bytes, str]:
    for attempt in range(5):
        try:
            with urllib.request.urlopen(url, timeout=120) as answer:
                return answer.read(), answer.headers.get("Link") or ""
        except OSError as error:
            if attempt == 4:
                raise
            print(f"{error}; trying again", flush=True)
            time.sleep(5 * 2**attempt)
    raise AssertionError


def _folder(path: str) -> list[str]:
    url, found = f"{SITE}/api/datasets/{DATASET}/tree/{REVISION}/{urllib.parse.quote(path)}", []
    while url:
        body, link = _get(url)
        found += [item["path"] for item in json.loads(body)]
        url = link.split("<")[1].split(">")[0] if 'rel="next"' in link else ""
    return found


def download(numbers: set[int]) -> None:
    missing = {n for n in numbers if not (CACHE / str(n) / "pages.jsonl").exists()}
    if not missing:
        return
    for category in _folder(""):
        # Quran sciences, places, language, dictionaries.
        if category[:2] not in ("04", "28", "29", "30"):
            continue
        for folder in _folder(category):
            number = int(folder.rsplit("/", 1)[1].split("__")[0])
            if number in missing:
                body, _ = _get(
                    f"{SITE}/datasets/{DATASET}/resolve/{REVISION}/{urllib.parse.quote(folder)}/pages.jsonl"
                )
                target = CACHE / str(number) / "pages.jsonl"
                target.parent.mkdir(parents=True, exist_ok=True)
                part = target.with_suffix(".part")
                part.write_bytes(body)
                part.rename(target)
                missing.discard(number)
    if missing:
        raise SystemExit(f"not in the dataset: {sorted(missing)}")


def pages(number: int) -> list[str]:
    with (CACHE / str(number) / "pages.jsonl").open(encoding="utf-8") as rows:
        found = [json.loads(row) for row in rows]
    return [page["body"] or "" for page in sorted(found, key=lambda page: page["sequence_num"])]


def stardict(book: Book, entries: list[Entry], target: Path) -> None:
    """A zip with .ifo, .idx, .syn and .dict, in the order of the book."""
    text, index, synonyms = bytearray(), bytearray(), []
    for number, entry in enumerate(entries):
        body = "".join(f"<p>{html.escape(line, quote=False)}</p>" for line in entry.text).encode()
        index += entry.head.encode() + b"\0" + struct.pack(">II", len(text), len(body))
        text += body
        synonyms += [(word, number) for word in spellings(entry)]
    extra = b"".join(
        word.encode() + b"\0" + struct.pack(">I", number) for word, number in sorted(synonyms)
    )
    info = (
        "StarDict's dict ifo file\nversion=2.4.2\n"
        f"bookname={book.title}\nwordcount={len(entries)}\nsynwordcount={len(synonyms)}\n"
        f"idxfilesize={len(index)}\nauthor={book.author}\nsametypesequence=h\n"
    )
    target.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for suffix, data in (
            ("ifo", info.encode()),
            ("idx", index),
            ("syn", extra),
            ("dict", text),
        ):
            # A fixed date keeps the checksum the same from build to build.
            item = zipfile.ZipInfo(f"{target.stem}.{suffix}", (2027, 1, 1, 0, 0, 0))
            item.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(item, bytes(data))


def pack_roots() -> set[str]:
    with sqlite3.connect(f"file:{REPO}/packs/ar.pack/lexicon.db?mode=ro", uri=True) as conn:
        return {
            r.replace("-", "")
            for (r,) in conn.execute("SELECT DISTINCT root FROM lemmas WHERE root IS NOT NULL")
        }


def catalogue_item(name: str, target: Path, meta: dict[str, str], summary: str) -> dict:
    data = target.read_bytes()
    file = {
        "url": f"{RELEASE}/{target.name}",
        "sha512": hashlib.sha512(data).hexdigest(),
        "size_bytes": len(data),
    }
    return {"id": name, "meta": {**meta, "format": "stardict"}, "summary": summary, "files": [file]}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", type=Path, default=REPO / "dist" / "dictionaries")
    args = parser.parse_args()
    download(set(BOOKS))
    known = {fold(r) for r in pack_roots()}
    taj = {e.head for e in segment(pages(TAJ), "heading") if e.root}
    items = []

    for number, book in BOOKS.items():
        entries = segment(pages(number), book.layout, taj, book.roots_only)
        name = f"shamela-{number}-ar"
        target = args.out / f"{name}.zip"
        stardict(book, entries, target)
        info = {
            "title": book.title,
            "language": "ar",
            "author": book.author,
            "license": "Public domain",
            "url": f"https://shamela.ws/book/{number}",
        }
        items.append(
            catalogue_item(
                name, target, info, f"{book.kind}, in Arabic ({len(entries):,} entries)."
            )
        )
        heads = {fold(form) for e in entries for form in (e.head, *spellings(e))}
        sizes = sorted(sum(map(len, e.text)) for e in entries)
        print(
            f"{name}\t{book.title}\t{len(entries)} entries\t{len(heads & known)} of {len(known)} pack roots\t"
            f"median {statistics.median(sizes):.0f}, longest {sizes[-1]} letters\t{target.stat().st_size / 1e6:.1f} MB",
            flush=True,
        )

    ours = {item["id"] for item in items}
    kept = [
        item for item in json.loads(CATALOGUE.read_text(encoding="utf-8")) if item["id"] not in ours
    ]
    CATALOGUE.write_text(
        json.dumps(kept + items, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


if __name__ == "__main__":
    main()
