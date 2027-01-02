import gzip
import json

from data_pipeline.common.gloss_order import GlossOrder, vocalized_key


def order(tmp_path) -> GlossOrder:
    path = tmp_path / "en.jsonl.gz"
    entries = [
        ("science", "noun", {"word": "عِلْم", "tags": ["masculine"]}),
        ("science", "noun", {"word": "عِلْم"}),
        ("knowledge", "noun", {"word": "عِلْم"}),
        ("knowing", "noun", {"word": "عِلْم", "tags": ["Egyptian-Arabic"]}),
        ("banner", "noun", {"word": "عَلَم"}),
        ("before", "prep", {"word": "قَبْلَ"}),
    ]
    with gzip.open(path, "wt", encoding="utf-8") as f:
        for word, pos, item in entries:
            item = {"lang": "Arabic", "lang_code": "ar", **item}
            f.write(json.dumps({"word": word, "pos": pos, "translations": [item]}) + "\n")
    result = GlossOrder()
    result.read_translations(path)
    return result


def test_usual_meanings_come_first_and_survive_shortening(tmp_path) -> None:
    raw = "in_view_of_the_fact;knowing;knowledge;science;study_of"
    assert order(tmp_path).gloss("عِلْم", "NOUN", raw) == "science; knowledge; in view of the fact"


def test_word_with_same_letters_does_not_count(tmp_path) -> None:
    assert (
        order(tmp_path).gloss("عَلَم_1", "NOUN", "badge;banner;science") == "banner; badge; science"
    )


def test_class_labelled_differently_still_counts(tmp_path) -> None:
    assert order(tmp_path).gloss("قَبْل", "NOUN", "ago;before") == "before; ago"


def test_wiktionary_sense_order_decides_the_rest() -> None:
    o = GlossOrder()
    o.read_entry(
        {
            "word": "وجه",
            "pos": "noun",
            "head_templates": [{"expansion": "وَجْه • (wajh) m"}],
            "senses": [{"glosses": ["face, countenance"]}, {"glosses": ["front (of a house)"]}],
        }
    )
    assert o.gloss("وَجْه", "NOUN", "angle;aspect;face;front") == "face; front; angle"


def test_without_evidence_nothing_changes() -> None:
    assert GlossOrder().gloss("نَصّ", "NOUN", "text;wording") == "text; wording"
    assert GlossOrder().gloss("نَصّ", "NOUN", "NONE") == ""


def test_spelling_choices_are_ignored() -> None:
    assert vocalized_key("كَتَب-ُ") == vocalized_key("كَتَبَ")
    assert vocalized_key("كِتَاب") == vocalized_key("كِتاب")
    assert vocalized_key("عِلْم") != vocalized_key("عَلَم")
