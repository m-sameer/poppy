"""Reading entry pages of arabiclexicon.hawramani.com, and the list of allowed works."""

from data_pipeline.hawramani.books import BOOKS
from data_pipeline.hawramani.fetch import entries

SITE = "https://arabiclexicon.hawramani.com"


def entry(key: str, css: str, slug: str, text: str) -> str:
    return (
        f'<div id="{key * 32}" class="definition-container {css}"><div class="entry-meta"><div class="credits">'
        f'<a href="{SITE}/{slug}/" >Title</a></div></div><div class="definition">{text}</div></div><!-- test -->'
    )


def page(*found: str) -> str:
    title = f'<a class="current-entry-link" href="{SITE}/abb/"><h1><span><dfn>أبب</dfn></span></h1></a>'
    return f"<article>{title}{''.join(found)}</article>"


def test_long_entries_are_read_and_books_are_known_by_address():
    # 17 is al-Fayyūmī here but another book in the index.
    found = entries(
        page(
            entry("a", "dictionary_17", BOOKS[19].slug, "short"),
            entry("b", "longtext dictionary_1", BOOKS[3].slug, "<p>long</p><p>text</p>"),
        )
    )
    assert [(e["book"], e["word"], e["html"]) for e in found] == [
        (19, "أبب", "short"),
        (3, "أبب", "<p>long</p><p>text</p>"),
    ]


def test_other_works_are_not_kept():
    assert entries(page(entry("a", "dictionary_44", "maududi-al-mustalahat-al-arbaa-fi-l-quran", "text"))) == []
    assert not {29, 35, 36, 37, 43, 44, 45, 46, 47, 49} & BOOKS.keys()
