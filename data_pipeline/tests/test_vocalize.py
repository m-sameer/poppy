"""Vowelling pipeline: text reading, comparison rules and the pack gate."""

import json

import pytest

from data_pipeline.common.verify_pack import verify_vocalize_component
from data_pipeline.vocalize.corpus import bare, heard
from data_pipeline.vocalize.export import MODEL_DIR, quantize, seen_filter
from data_pipeline.vocalize.score import agrees


def test_comparison_ignores_spelling_but_not_sound():
    assert bare("الْكِتَابُ") == "الكتاب"
    assert heard("الْكِتَابُ") == heard("الكِتابُ")
    assert heard("الْكِتَابُ") != heard("الْكِتَابِ")


def test_joining_vowel_counts_as_the_same_reading():
    assert agrees("قَالَتِ", "قَالَتْ", "المرأة")
    assert not agrees("قَالَتِ", "قَالَتْ", "هند")


def test_quantized_tensor_and_filter_sizes():
    assert len(quantize(__import__("numpy").ones(5, "float32"))) == 8 + 5
    assert sum(b.bit_count() for b in seen_filter({"كتاب"})) in range(1, 5)


def test_pack_gate_needs_a_good_recorded_score(tmp_path):
    (tmp_path / "vocalize.bin").write_bytes(b"POPVOC1\0")
    good = json.loads((MODEL_DIR / "vocalize_meta.json").read_text())["pack_meta"]
    verify_vocalize_component(tmp_path, {"vocalize": json.dumps(good)})
    for bad in ({**good, "test_engine": {**good["test_engine"], "wer": 20.0}}, {**good, "test_engine": None}):
        with pytest.raises(ValueError):
            verify_vocalize_component(tmp_path, {"vocalize": json.dumps(bad)})
    with pytest.raises(ValueError):
        verify_vocalize_component(tmp_path, {})
