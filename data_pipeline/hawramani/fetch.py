"""Slowly download the works in `books.py`. Safe to stop and start again at any time.

One page at a time with a pause after each; waits longer after an error and gives up when errors
continue, so the site is never under pressure. Output goes to the dataset cache, not the repo.

    python3 -m data_pipeline.hawramani.fetch [--limit PAGES]
"""

from __future__ import annotations

import gzip
import html
import json
import re
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

from data_pipeline.common.download import CACHE_DIR
from data_pipeline.hawramani.books import BOOKS

SITE = "https://arabiclexicon.hawramani.com"
OUT = CACHE_DIR / "ar" / "hawramani"
PAUSE = 1.0
TRIES = 3
MAX_ERRORS = 9
HEADERS = {"User-Agent": "Mozilla/5.0 (compatible; dictionary-research)", "Accept-Encoding": "gzip"}

NUMBER_OF = {book.slug: number for number, book in BOOKS.items()}

_LINK = re.compile(r'href="(https://arabiclexicon\.hawramani\.com/[^"?]+/)\?book=(\d+)"')
_ARTICLE = re.compile(r"<article>.*?</article>", re.S)
_ADDRESS = re.compile(r'class="current-entry-link" href="([^"]+)"')
_HEADWORD = re.compile(r"<dfn>(.*?)</dfn>", re.S)
_ENTRY = re.compile(
    r'<div id="([0-9a-f]{32})" class="definition-container[^"]*">.*?'
    r'<div class="credits"><a href="https://arabiclexicon\.hawramani\.com/([^"/]+)/".*?'
    r'<div class="definition">(.*?)</div></div><!-- test -->',
    re.S,
)


def entries(page: str) -> list[dict]:
    """Every entry of a listed book on a page, those under "similar entries" included.

    Books are told apart by address: the numbers in the page's own markup are not those of
    the site's index.
    """
    found = []
    for article in _ARTICLE.findall(page):
        address, headword = _ADDRESS.search(article), _HEADWORD.search(article)
        if not address or not headword:
            continue
        for key, slug, text in _ENTRY.findall(article):
            if slug not in NUMBER_OF:
                continue
            word = html.unescape(re.sub("<[^>]+>", "", headword[1])).strip()
            found.append({"id": key, "book": NUMBER_OF[slug], "url": address[1], "word": word, "html": text})
    return found


class Unavailable(Exception):
    """A page failed several times; others may still work."""


class Site:
    """Waits between requests and stops for good when the site keeps failing."""

    def __init__(self) -> None:
        self.errors = 0
        self.pause = PAUSE

    def get(self, url: str) -> str | None:
        for attempt in range(1, TRIES + 1):
            time.sleep(self.pause)
            started = time.monotonic()
            try:
                with urllib.request.urlopen(urllib.request.Request(url, headers=HEADERS), timeout=90) as answer:
                    body = answer.read()
                    if answer.headers.get("Content-Encoding") == "gzip":
                        body = gzip.decompress(body)
                self.errors = 0
                # A slow answer means a busy server, so it gets a longer rest.
                self.pause = max(PAUSE, time.monotonic() - started)
                return body.decode("utf-8", "replace")
            except urllib.error.HTTPError as error:
                if error.code == 404:
                    return None
                problem = f"HTTP {error.code}"
            except OSError as error:
                problem = str(error)
            self.errors += 1
            if self.errors >= MAX_ERRORS:
                raise SystemExit(f"stopping: {problem} {self.errors} times in a row, last at {url}")
            wait = 30 * 2**attempt
            print(f"{problem} at {url}; waiting {wait} s", flush=True)
            time.sleep(wait)
        raise Unavailable(url)


def index(site: Site) -> dict[str, set[int]]:
    """Address of each page needed -> the books it is needed for."""
    path = OUT / "index.json"
    known: dict[str, list[str]] = json.loads(path.read_text()) if path.exists() else {}
    for number, book in BOOKS.items():
        if str(number) in known:
            continue
        page = site.get(f"{SITE}/{book.slug}/")
        links = sorted({url for url, at in _LINK.findall(page or "") if int(at) == number})
        if not links:
            raise SystemExit(f"no entries listed for {book.title}")
        print(f"{book.title}: {len(links)} entries", flush=True)
        known[str(number)] = links
        path.write_text(json.dumps(known))
    pages: dict[str, set[int]] = {}
    for number in BOOKS:
        for url in known[str(number)]:
            pages.setdefault(url, set()).add(number)
    return pages


def main() -> None:
    limit = int(sys.argv[sys.argv.index("--limit") + 1]) if "--limit" in sys.argv else None
    OUT.mkdir(parents=True, exist_ok=True)
    site = Site()
    pages = index(site)
    store, visited_path = OUT / "entries.jsonl", OUT / "visited.txt"
    seen: set[str] = set()
    have: dict[str, set[int]] = {}
    if store.exists():
        # A line cut short by a stop is dropped; its page was not marked as visited.
        lines = [line for line in store.read_text(encoding="utf-8").split("\n") if line.endswith("}")]
        store.write_text("".join(line + "\n" for line in lines), encoding="utf-8")
        for row in map(json.loads, lines):
            seen.add(row["id"])
            have.setdefault(row["url"], set()).add(row["book"])
    visited = set(visited_path.read_text().split()) if visited_path.exists() else set()
    fetched = 0
    with store.open("a", encoding="utf-8") as out, visited_path.open("a") as log:
        for url, books in pages.items():
            # Neighbouring pages often bring an entry along, which saves a request.
            if url in visited or books <= have.get(url, set()):
                continue
            if limit is not None and fetched >= limit:
                break
            try:
                page = site.get(url)
            except Unavailable:
                print(f"left for the next run: {url}", flush=True)
                continue
            for row in entries(page or ""):
                if row["id"] not in seen:
                    seen.add(row["id"])
                    have.setdefault(row["url"], set()).add(row["book"])
                    out.write(json.dumps(row, ensure_ascii=False) + "\n")
            out.flush()
            log.write(url + "\n")
            log.flush()
            visited.add(url)
            fetched += 1
            if fetched % 500 == 0:
                left = sum(1 for u, b in pages.items() if u not in visited and not b <= have.get(u, set()))
                print(f"{time.strftime('%H:%M')} {fetched} pages, {len(seen)} entries, {left} pages left", flush=True)
    left = sum(1 for u, b in pages.items() if u not in visited and not b <= have.get(u, set()))
    print(f"done: {len(seen)} entries, {left} of {len(pages)} pages left", flush=True)


if __name__ == "__main__":
    main()
