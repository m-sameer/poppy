"""Unit tests for etymology and literary example extraction + leak guards."""

from __future__ import annotations

import zlib

from data_pipeline.common.etymology import clean_etymology_text, extract_etymology
from data_pipeline.common.examples import extract_examples_for_entry


def test_clean_etymology_strips_tree_and_json_leaks() -> None:
    raw = (
        "Etymology tree\n"
        "Proto-Indo-European *deyḱ-\n"
        "▲\n"
        "Latin dīcō\n\n"
        "From Medieval Latin dictiōnārium."
    )
    assert clean_etymology_text(raw) == "From Medieval Latin dictiōnārium."
    assert clean_etymology_text('{"terms": [{"id": 1}]} data-id="foo"') == ""


def test_extract_etymology_ignores_expansion_and_compresses() -> None:
    entry = {
        "word": "frei",
        "etymology_text": "From Middle High German vrî.",
        "etymology_templates": [
            {
                "name": "inh",
                "args": {"1": "de", "2": "gmh", "3": "vrî"},
                "expansion": "data-id='LEAK' " * 100,
            }
        ],
    }
    res = extract_etymology(entry)
    assert res is not None
    origin_lang, summary_z, steps_z = res
    assert origin_lang == "Middle High German"
    assert zlib.decompress(summary_z).decode("utf-8") == "From Middle High German vrî."
    assert steps_z is not None
    steps_raw = zlib.decompress(steps_z).decode("utf-8")
    assert "LEAK" not in steps_raw
    assert "vrî" in steps_raw


def test_clean_etymology_strips_cross_reference_stubs() -> None:
    stub = "See the etymology of the corresponding lemma form."
    assert clean_etymology_text(stub) == ""
    assert (
        clean_etymology_text(stub + " Compare also Dutch bezopen.") == "Compare also Dutch bezopen."
    )


def test_extract_etymology_stub_only_entry_falls_back_to_steps() -> None:
    entry = {
        "word": "x",
        "etymology_text": "See the etymology of the corresponding lemma form.",
        "etymology_templates": [
            {"name": "bor", "args": {"1": "de", "2": "fr", "3": "botte", "t": "boot"}},
        ],
    }
    res = extract_etymology(entry)
    assert res is not None
    _origin, summary_z, _steps_z = res
    assert zlib.decompress(summary_z).decode("utf-8") == "Borrowed from French botte (“boot”)."

    # Stub-only entry without templates stores nothing (no filler card).
    stub_only = {
        "word": "y",
        "etymology_text": "See the etymology of the corresponding lemma form.",
    }
    assert extract_etymology(stub_only) is None


def test_extract_examples_filters_placeholders_and_script_mismatch() -> None:
    entry = {
        "word": "زبان",
        "pos": "noun",
        "senses": [
            {
                "examples": [
                    {
                        "text": "بر زبان نام حق و در جان او\nگندها از فکر بی‌ایمان او",
                        "english": "On his tongue the name of God.",
                        "ref": "Rumi, Masnavi",
                    },
                    {
                        "text": "שלום עולם",
                        "english": "Hebrew mismatch on fa entry",
                        "ref": "Old text",
                    },
                    {
                        "text": "یک جمله ساده",
                        "english": "(please add an English translation of this quotation)",
                    },
                ]
            }
        ],
    }
    exs = extract_examples_for_entry(entry, lang="fa", max_per_entry=2)
    assert len(exs) == 2
    assert exs[0][1] == "couplet"
    assert exs[0][4] == "Rumi, Masnavi"
    assert exs[1][3] is None  # placeholder translation stripped
