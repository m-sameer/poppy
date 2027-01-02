"""Tests for the UniMorph-gap verb coverage in the de pack builder.

The pinned UniMorph `deu` file is missing some frequent German verbs (sein,
tun, arbeiten, ...). data_pipeline.langs.de covers the gap from DEMorphy,
bounded by a UD GSD frequency list and a byte-sized row cap
(MAX_UD_GAP_VERB_FORMS). These tests pin the helper semantics.
"""

from __future__ import annotations

from data_pipeline.langs.de import (
    MAX_UD_GAP_VERB_FORMS,
    _german_verb_tags,
    collect_ud_verb_frequencies,
)


# The cap is a byte budget (~1 SQLite page of morph_forms rows), not a
# linguistic preference: keep it single-digit-tens.
def test_gap_cap_is_byte_budget_sized():
    assert 20 <= MAX_UD_GAP_VERB_FORMS <= 45


def test_collect_ud_verb_frequencies_counts_word_only_verbs(tmp_path):
    conllu = tmp_path / "mini.conllu"
    conllu.write_text(
        "# comment line\n"
        "\n"
        "1\tIch\tich\tPRON\t_\t_\t2\tnsubj\t_\t_\n"
        "2\tist\tsein\tVERB\t_\tPerson=3|Number=Sing|Tense=Pres|Mood=Ind\t1\tcopul\t_\t_\n"
        "3\tHund\tHund\tNOUN\t_\t_\t1\tsubj\t_\t_\n"
        "4\t(ist\ner)\t_\t_\t_\t_\t_\t_\t_\t_\t_\n"
        "5\t-\t_\t_\t_\t_\t_\t_\t_\t_\t_\n"
        "6\ter\ter\tPRON\t_\t_\t7\tobj\t_\t_\n"
        "7\tliest\tlesen\tVERB\t_\t_\t1\troot\t_\t_\n",
        encoding="utf-8",
    )
    freq = collect_ud_verb_frequencies([conllu])
    assert freq == {"ist": 1, "liest": 1}


def test_collect_ud_verb_frequencies_ignores_non_verbs_and_bad_rows(tmp_path):
    conllu = tmp_path / "mini2.conllu"
    conllu.write_text(
        "1\tDas\tdas\tDET\t_\t_\t2\tdet\t_\t_\n"
        "2\tBuch\tBuch\tNOUN\t_\t_\t0\troot\t_\t_\n"
        "short\trow\n",
        encoding="utf-8",
    )
    assert collect_ud_verb_frequencies([conllu]) == {}


def test_german_verb_tags_sein_paradigm():
    # DEMorphy German parse strings -> canonical UniMorph 4.0 tag style
    # (matches existing pack rows such as `V;IND;SG;1;PST`).
    cases = {
        "V,3per,sing,pres,ind,<aux>": ["V", "IND", "SG", "3", "PRS"],
        "V,1per,sing,pres,ind,<aux>": ["V", "IND", "SG", "1", "PRS"],
        "V,1per,plu,pres,ind,<aux>": ["V", "IND", "PL", "1", "PRS"],
        "V,1per,sing,past,ind,<aux>": ["V", "IND", "SG", "1", "PST"],
        "V,1per,plu,past,ind,<aux>": ["V", "IND", "PL", "1", "PST"],
        "V,1per,sing,pres,subj,<aux>": ["V", "SBJV", "SG", "1", "PRS"],
        "V,ppast,<aux>": ["V.PTCP", "PST"],
        "V,2per,plu,pres,ind": ["V", "IND", "PL", "2", "PRS"],
        "V,2per,plu,pres,subj": ["V", "SBJV", "PL", "2", "PRS"],
        "V,inf,zu": ["V", "NFIN"],
        "V,imp,plu": ["V", "IMP", "PL"],
    }
    for raw, expected in cases.items():
        parts = [p.strip("<>") for p in raw.split(",") if p.strip()]
        assert _german_verb_tags(parts) == expected, raw


def test_german_verb_tags_rejects_non_verbs():
    assert _german_verb_tags(["N", "sing", "nom"]) is None
    assert _german_verb_tags([]) is None
    assert _german_verb_tags(["ADJ", "comp"]) is None
