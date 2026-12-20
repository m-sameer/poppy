"""Unit tests for canonical UniMorph 4.0 tag normalization."""

from data_pipeline.common.unimorph_map import (
    format_unimorph_tags,
    map_camel_features,
    map_demorphy_tags,
    map_wiktionary_pos,
    normalize_unimorph_tags,
)


def test_normalize_unimorph_aliases():
    assert normalize_unimorph_tags("NN;MAS;SIN;AKK") == ["N", "MASC", "SG", "ACC"]
    assert format_unimorph_tags(["N", "NTR", "PLU", "NOM", "NOM"]) == "N;NEUT;PL;NOM"


def test_map_demorphy_tags():
    assert map_demorphy_tags(["ADJ", "COMP", "AKK", "MAS", "SIN"]) == [
        "ADJ",
        "CMPR",
        "ACC",
        "MASC",
        "SG",
    ]
    assert map_demorphy_tags(["V", "PA2"]) == ["V", "V.PTCP", "PST"]


def test_map_camel_features_noun_possessive():
    upos, tags = map_camel_features(
        {
            "pos": "noun",
            "gen": "m",
            "num": "s",
            "cas": "g",
            "enc0": "3mp_poss",
        }
    )
    assert upos == "NOUN"
    assert tags == ["N", "MASC", "SG", "GEN", "PSS3MP"]


def test_map_camel_features_verb_future():
    upos, tags = map_camel_features(
        {
            "pos": "verb",
            "asp": "i",
            "mod": "i",
            "prc1": "sa_fut",
            "per": "1",
            "num": "s",
            "enc0": "3fs_dobj",
        }
    )
    assert upos == "VERB"
    assert tags == ["V", "IND", "FUT", "1", "SG", "ACC3FS"]


def test_map_wiktionary_pos():
    assert map_wiktionary_pos("noun") == "NOUN"
    assert map_wiktionary_pos("verb") == "VERB"
    assert map_wiktionary_pos("prep") == "ADP"
    assert map_wiktionary_pos("conj") == "CONJ"
