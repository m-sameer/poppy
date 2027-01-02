"""Vowelling pipeline: text reading, comparison rules and the pack gate."""

import json

import numpy as np
import pytest

from data_pipeline.common.verify_pack import verify_vocalize_component
from data_pipeline.vocalize.corpus import bare, heard
from data_pipeline.vocalize.export import MODEL_DIR, floats, quantize
from data_pipeline.vocalize.score import agrees


def test_comparison_ignores_spelling_but_not_sound():
    assert bare("الْكِتَابُ") == "الكتاب"
    assert heard("الْكِتَابُ") == heard("الكِتابُ")
    assert heard("الْكِتَابُ") != heard("الْكِتَابِ")
    assert heard("فِي") == heard("في")
    assert heard("فَيْ") != heard("فِي")
    assert heard("كِتَابًا") == heard("كِتَاباً")
    assert heard("الشَّمْسُ") == heard("الشَمْسُ")
    assert heard("عَلَّمَ") != heard("عَلَمَ")
    assert heard("عَلَى") != heard("عَلًى")


def test_joining_vowel_counts_as_the_same_reading():
    assert agrees("قَالَتِ", "قَالَتْ", "المرأة")
    assert not agrees("قَالَتِ", "قَالَتْ", "هند")


def test_tensor_sizes():
    ones = np.ones((2, 5), "float32")
    assert len(quantize(ones)) == 8 + 2 * 4 + 10
    assert len(floats(ones)) == 4 + 10 * 4


def test_pack_gate_needs_a_good_recorded_score(tmp_path):
    (tmp_path / "vocalize.bin").write_bytes(b"POPVOC2\0")
    good = json.loads((MODEL_DIR / "vocalize_meta.json").read_text())["pack_meta"]
    verify_vocalize_component(tmp_path, {"vocalize": json.dumps(good)})
    for bad in (
        {**good, "test_engine": {**good["test_engine"], "wer": 20.0}},
        {**good, "test_engine": None},
        {**good, "wikinews_engine": None},
    ):
        with pytest.raises(ValueError):
            verify_vocalize_component(tmp_path, {"vocalize": json.dumps(bad)})
    with pytest.raises(ValueError):
        verify_vocalize_component(tmp_path, {})
