"""Splitting Shamela dictionaries into entries."""

from data_pipeline.lexica.segment import Entry, heading, segment, spellings


def heads(pages, layout, roots=frozenset()):
    return [(e.head, e.root) for e in segment(pages, layout, roots)]


def test_headings():
    assert heading("(وطح)") == ("وطح", True)
    assert heading("مقلوبه: (هـ ي ر)") == ("هير", True)
    assert heading("الْهَاء والشين وَالْيَاء") == ("هشي", True)
    assert heading("(١٧) خ ور [خوار]") == ("خور", True)
    assert heading("أبيدة:") == ("أبيدة", True)
    assert heading("(وادى القصور)") == ("وادى القصور", False)
    assert heading("الضاد والراء والنون ر ض ن") == ("رضن", True)
    assert heading("(ف ق هـ") == ("فقه", True)
    assert heading("بَابُ: عذر") == ("عذر", True)
    assert heading("(٢٣) السُّنَّة") == ("السنة", False)
    for part in (
        "مقلوبه",
        "باب العين",
        "فصل الشين المعجمة",
        "بَابُ الهاء والكاف",
        "الذال مع النون",
        "٤",
        "ف",
    ):
        assert heading(part) is None


def test_a_line_opens_an_entry_only_when_its_text_uses_the_root():
    page = "قنبر: قَنْبَرُ، بالفتح: اسم رجل من الناس.\rقوله: هذا كلام ليس بمدخل.\rوالقُنْبُرَةُ: طائر صغير.\rقنثر: القَنْثَرُ: القصير من الرجال."
    found = segment([page], "line")
    assert [e.head for e in found] == ["قنبر", "قنثر"]
    assert found[0].text[-1].startswith("والقُنْبُرَةُ")
    assert heads(["سعيد: ذهب إلى البيت مع أخيه."], "line") == []


def test_editors_signs_are_removed_and_pages_joined():
    found = segment(["هكر «٣» : الهَكْرُ: مُنْتَهَى العَجَب (¬١) في كلام", "العرب كلهم.<hr>"], "line")
    assert found[0].text == ["الهَكْرُ: مُنْتَهَى العَجَب في كلام العرب كلهم."]


def test_qamus_finds_the_root_from_chapter_section_and_word():
    page = (
        '<span data-type="title" id=toc-1>بابُ الصَّاد</span>\r<span data-type="title" id=toc-2>فَصْلُ الغَيْن</span>\r'
        "• الغَبَصُ، محركةً: الغَمَصُ في العين.\rوغَبِصَتْ عَيْنُهُ.\r• الغُصَّةُ، بالضم: الشَّجا في الحلق."
    )
    assert heads([page], "qamus", {"غبص", "غصص", "غمص", "قصص"}) == [("غبص", True), ("غصص", True)]


def test_spellings_of_weak_and_doubled_roots():
    assert "عدد" in spellings(Entry("عد", True))
    assert {"رمو", "رمي"} <= spellings(Entry("رمى", True)) | {"رمى"}
    assert "أكل" in spellings(Entry("ءكل", True))
    assert "حكمة" in spellings(Entry("الحكمة", False))
    assert not spellings(Entry("كتب", True))


def test_a_root_on_its_own_line():
    assert heads(["خزر:\rالخَزَرُ: جيل من الناس.\rزخر:\rزَخَرَ البحر: طما مده."], "line") == [
        ("خزر", True),
        ("زخر", True),
    ]
    page = "وب ر\rوبر البعير: كثر وبره.\rوب ر\rالوبر: صوف الإبل.\rر ح ب\rرحب المكان: اتسع."
    assert heads([page], "letters") == [("وبر", True), ("رحب", True)]


def test_an_entry_at_the_top_of_a_page_is_not_glued_to_the_last_one():
    found = segment(["صندق: الصُّنْدوق: الجُوالِق وهو", "فهك: امْرَأَةٌ فَيْهَك: حمقاء."], "line")
    assert [e.head for e in found] == ["صندق", "فهك"]


def test_introductions_are_left_out_of_root_dictionaries():
    page = (
        '<span data-type="title" id=toc-1>شيوخه</span>\rقرأ على جماعة من العلماء.\r'
        '<span data-type="title" id=toc-2>(وطح)</span>\rالوَطْحُ: ما تعلق بالأظلاف.'
    )
    assert [e.head for e in segment([page], "heading", roots_only=True)] == ["وطح"]


def test_signs_for_sources_are_not_roots():
    page = '<span data-type="title" id=toc-1>(وطح)</span>\r(هـ س) فيه ذكر الوطيح وهو حصن.\r(ق ل ب) ليس بعنوان.'
    assert heads([page], "heading") == [("وطح", True)]
    page = '<span data-type="title" id=toc-1>(مقلوبه)</span>\r[ر م د] الرمد: وجع العين.'
    assert heads([page], "heading") == [("رمد", True)]


def test_vowelled_root_in_lisan():
    assert heads(["جَفَنَ: الجَفْنُ: جَفْنُ العَين."], "line") == [("جفن", True)]
