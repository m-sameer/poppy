import json

import pytest

from data_pipeline.common.morph_json import compact_morphemes, expand_morphemes
from data_pipeline.common.provenance import romanizations, source_bits, vocalized_headword


@pytest.mark.parametrize("stem_gloss", ["house", "a different gloss"])
def test_compact_morphemes_is_lossless(stem_gloss):
    morphs = [
        {"type": "Prefix", "surface": "ge", "gloss": "PTCP"},
        {"type": "Stem", "surface": "Haus", "gloss": stem_gloss},
        {"type": "LinkingElement", "surface": "s", "gloss": ""},
    ]
    compact = compact_morphemes(json.dumps(morphs), "Haus", "house, building")
    assert expand_morphemes(compact, "Haus", "house, building") == morphs


def test_compact_morphemes_drops_only_the_repeated_stem_gloss():
    raw = json.dumps([{"type": "Stem", "surface": "Haus", "gloss": "house"}])
    assert compact_morphemes(raw, "Haus", "house, building") == '[["S","Haus"]]'
    assert compact_morphemes("[]", "Haus", "house") == ""


def test_compact_morphemes_rejects_fields_it_would_lose():
    raw = json.dumps([{"type": "Stem", "surface": "x", "gloss": "y", "citation": "z"}])
    with pytest.raises(ValueError):
        compact_morphemes(raw, "x", "y")


def test_source_bits_follow_dataset_order():
    assert source_bits(["a", "b", "c"]) == {"a": 1, "b": 2, "c": 4}


def test_wiktionary_readings():
    entry = {
        "word": "گل",
        "forms": [
            {"form": "گُل", "tags": ["canonical"]},
            {"form": "gul", "tags": ["romanization"]},
            {"form": "gol", "tags": ["romanization"]},
        ],
    }
    assert romanizations(entry) == ["gul", "gol"]
    assert vocalized_headword(entry) == "گُل"
    assert (
        vocalized_headword({"word": "گل", "forms": [{"form": "گُلاب", "tags": ["canonical"]}]})
        is None
    )


def test_arabic_lemma_data_comes_from_counts_and_own_stem(tmp_path) -> None:
    from data_pipeline.langs.ar import read_lemma_logprobs, read_own_glosses

    db = tmp_path / "camel.db"
    db.write_text(
        "###STEMS###\n"
        "مم\tX1\tlex:مِنْ pos:prep gloss:from+what/which pos_lex_logprob:-3.9\n"
        "من\tX2\tlex:مِنْ pos:prep gloss:from pos_lex_logprob:-3.9\n"
        "تب\tX3\tlex:تَبّ pos:noun gloss:perish! pos_lex_logprob:-99\n",
        encoding="utf-8",
    )
    assert read_own_glosses(db)[("مِنْ", "prep")] == "from"
    assert read_lemma_logprobs(db) == {("مِنْ", "ADP"): -3.9}
