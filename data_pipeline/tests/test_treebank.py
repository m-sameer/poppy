"""Treebank sentences carried over to Poppy's own words (`data_pipeline/syntax/treebank.py`)."""

from __future__ import annotations

from pathlib import Path

from data_pipeline.syntax.conllu import ConlluSentence, ConlluToken
from data_pipeline.syntax.treebank import align, read, with_object_marker

SENTENCE = """\
# text = I don't own 3 cats.
1\tI\ti\tPRON\t_\t_\t4\tnsubj\t_\t_
2-3\tdon't\t_\t_\t_\t_\t_\t_\t_\t_
2\tdo\tdo\tAUX\t_\t_\t4\taux\t_\t_
3\tn't\tnot\tPART\t_\t_\t4\tadvmod\t_\t_
4\town\town\tVERB\t_\t_\t0\troot\t_\t_
5\t3\t3\tNUM\t_\t_\t6\tnummod\t_\t_
6\tcats\tcat\tNOUN\t_\t_\t4\tobj\t_\tSpaceAfter=No
7\t.\t.\tPUNCT\t_\t_\t4\tpunct\t_\t_
"""


def _raw(tmp_path: Path):
    path = tmp_path / "x.conllu"
    path.write_text(SENTENCE + "\n", encoding="utf-8")
    return read(path)[0]


def test_merged_words_take_the_outer_link_and_missing_words_are_skipped(tmp_path: Path) -> None:
    raw = _raw(tmp_path)
    assert raw.text.strip() == "I don't own 3 cats."
    spans = [(0, 1), (2, 7), (8, 11), (14, 18)]  # Poppy has no word for "3" or the full stop
    sentence = align(raw, spans)
    assert sentence is not None
    assert [(t.form, t.head, t.dep) for t in sentence.tokens] == [
        ("I", 3, "nsubj"),
        ("don't", 3, "aux"),
        ("own", 0, "root"),
        ("cats", 3, "obj"),
    ]


def test_a_treebank_word_cut_in_two_drops_the_sentence(tmp_path: Path) -> None:
    assert align(_raw(tmp_path), [(0, 1), (2, 7), (8, 9), (9, 11), (14, 18)]) is None


def test_the_persian_object_marker_is_not_a_preposition() -> None:
    rows = [
        ("در", 2, "case"),
        ("خانه", 5, "obl"),
        ("کتاب", 5, "obj"),
        ("را", 3, "case"),
        ("خواند", 0, "root"),
    ]
    tokens = [
        ConlluToken(i, (i,), form, "_", "_", "_", head, dep)
        for i, (form, head, dep) in enumerate(rows, 1)
    ]
    marked = with_object_marker(ConlluSentence(tokens=tokens, metadata={}))
    assert [t.dep for t in marked.tokens] == ["case", "obl", "obj", "case:acc", "root"]
