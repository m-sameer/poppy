"""Classical dictionary articles: cleaning and root matching."""

from data_pipeline.common.classical import clean_article, link_roots


def test_editor_notes_are_removed_and_the_text_kept():
    raw = "الثالث: للاعتقاد.|377- امتلأ الحوض وقَالَ قطني[[الرجز لم يعرف قائله|وهو في اللسان 1/ 23.]] .|الخامس"
    assert clean_article(raw) == "الثالث: للاعتقاد.\nامتلأ الحوض وقَالَ قطني.\nالخامس"


def test_quran_references_stay():
    assert clean_article("﴿كُتِبَ﴾ [البقرة : 183]") == "﴿كُتِبَ﴾ [البقرة: 183]"


def test_dictionary_spellings_reach_the_root():
    rows = [
        ("عد", "(عَدَّ) العين والدال أصل صحيح"),
        ("علا", "علا في المكان يعلو"),
        ("دار", "الدار، والجمع دور"),
        ("انس", "الإنس خلاف الجن"),
    ]
    linked = link_roots(["ع-د-د", "ع-ل-و", "د-و-ر", "أ-ن-س"], rows)
    assert set(linked) == {"ع-د-د", "ع-ل-و", "د-و-ر", "أ-ن-س"}


def test_a_shared_spelling_needs_proof_in_the_article():
    rows = [("دم", "أصل الدَّم دَمَيٌ، وجمعه دِمَاء"), ("دار", "الدار، والجمع دور")]
    assert link_roots(["د-م-م", "د-ي-ر"], rows) == {}


def test_exact_spelling_beats_a_folded_one():
    rows = [("أبن", "أبنه بشيء يأبنه"), ("ابن", "الابن أصله بنو")]
    assert link_roots(["أ-ب-ن"], rows) == {"أ-ب-ن": "أبنه بشيء يأبنه"}


def test_letters_inside_another_word_are_no_proof():
    rows = [("لام", "اللوم عذل الإنسان، والأليم والتعليم والتسليم")]
    assert link_roots(["ل-ي-م"], rows) == {}
