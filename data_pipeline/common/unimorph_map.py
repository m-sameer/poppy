"""Canonical UniMorph 4.0 tag normalizer for German, Arabic, and shared sources."""

from __future__ import annotations

from collections.abc import Iterable

# Universal POS mapping from Wiktionary / Kaikki / DEMorphy / CAMeL
WIKTIONARY_POS_MAP: dict[str, str] = {
    "noun": "NOUN",
    "verb": "VERB",
    "adj": "ADJ",
    "adjective": "ADJ",
    "adv": "ADV",
    "adverb": "ADV",
    "pron": "PRON",
    "pronoun": "PRON",
    "prep": "ADP",
    "postp": "ADP",
    "adp": "ADP",
    "conj": "CONJ",
    "cconj": "CONJ",
    "sconj": "CONJ",
    "particle": "PART",
    "part": "PART",
    "det": "DET",
    "article": "DET",
    "num": "NUM",
    "numeral": "NUM",
    "name": "PROPN",
    "propn": "PROPN",
    "intj": "INTJ",
    "interjection": "INTJ",
    "aux": "AUX",
    "prefix": "PART",
    "suffix": "PART",
}

UNIMORPH_POS_TO_UPOS: dict[str, str] = {
    "N": "NOUN",
    "V": "VERB",
    "V.PTCP": "VERB",
    "V.MSDR": "NOUN",
    "V.CVB": "VERB",
    "ADJ": "ADJ",
    "ADV": "ADV",
    "PRO": "PRON",
    "PRON": "PRON",
    "ADP": "ADP",
    "CONJ": "CONJ",
    "PART": "PART",
    "DET": "DET",
    "ART": "DET",
    "NUM": "NUM",
    "PROPN": "PROPN",
    "INTJ": "INTJ",
    "AUX": "AUX",
}

# Canonical tag aliases -> UniMorph 4.0 canonical form
TAG_ALIASES: dict[str, str] = {
    "MAS": "MASC",
    "M": "MASC",
    "F": "FEM",
    "NTR": "NEUT",
    "NEU": "NEUT",
    "SIN": "SG",
    "S": "SG",
    "PLU": "PL",
    "P": "PL",
    "D": "DU",
    "DUAL": "DU",
    "COMP": "CMPR",
    "SUP": "SPRL",
    "SUPER": "SPRL",
    "INF": "NFIN",
    "PRES": "PRS",
    "PAST": "PST",
    "PRET": "PST",
    "PTCP": "V.PTCP",
    "PART": "PART",
    "SUBJ": "SBJV",
    "KONJ": "SBJV",
    "INDIC": "IND",
    "IMPV": "IMP",
    "DEF": "DEF",
    "INDF": "INDF",
    "NN": "N",
    "VV": "V",
    "ADJA": "ADJ",
    "ADJD": "ADJ",
    "AKK": "ACC",
    "DAT": "DAT",
    "GEN": "GEN",
    "NOM": "NOM",
}

# DEMorphy tag -> UniMorph 4.0 tag
DEMORPHY_TAG_MAP: dict[str, str] = {
    "NN": "N",
    "NPROP": "PROPN",
    "V": "V",
    "ADJ": "ADJ",
    "ADV": "ADV",
    "ART": "DET",
    "PRO": "PRON",
    "PREP": "ADP",
    "CONJ": "CONJ",
    "PTKL": "PART",
    "INTJ": "INTJ",
    "NUM": "NUM",
    "NOM": "NOM",
    "ACC": "ACC",
    "AKK": "ACC",
    "DAT": "DAT",
    "GEN": "GEN",
    "SIN": "SG",
    "PLU": "PL",
    "MAS": "MASC",
    "FEM": "FEM",
    "NTR": "NEUT",
    "POS": "POS",
    "COMP": "CMPR",
    "SUP": "SPRL",
    "INF": "NFIN",
    "PPART": "V.PTCP",
    "PA1": "V.PTCP",
    "PA2": "V.PTCP",
    "PRES": "PRS",
    "PAST": "PST",
    "IMP": "IMP",
    "IND": "IND",
    "SUB": "SBJV",
    "1": "1",
    "2": "2",
    "3": "3",
}

# CAMeL POS -> Universal POS & UniMorph POS tag
CAMEL_POS_MAP: dict[str, tuple[str, str]] = {
    "noun": ("NOUN", "N"),
    "noun_prop": ("PROPN", "PROPN"),
    "noun_num": ("NUM", "NUM"),
    "noun_quant": ("NOUN", "N"),
    "adj": ("ADJ", "ADJ"),
    "adj_comp": ("ADJ", "ADJ"),
    "adj_num": ("NUM", "NUM"),
    "adv": ("ADV", "ADV"),
    "adv_interrog": ("ADV", "ADV"),
    "adv_rel": ("ADV", "ADV"),
    "verb": ("VERB", "V"),
    "verb_pseudo": ("PART", "PART"),
    "pron": ("PRON", "PRON"),
    "pron_dem": ("PRON", "PRON"),
    "pron_rel": ("PRON", "PRON"),
    "pron_interrog": ("PRON", "PRON"),
    "pron_exclam": ("PRON", "PRON"),
    "prep": ("ADP", "ADP"),
    "conj": ("CONJ", "CONJ"),
    "conj_sub": ("CONJ", "CONJ"),
    "part": ("PART", "PART"),
    "part_neg": ("PART", "PART"),
    "part_fut": ("PART", "PART"),
    "part_verb": ("PART", "PART"),
    "part_det": ("DET", "DET"),
    "part_interrog": ("PART", "PART"),
    "part_voc": ("PART", "PART"),
    "part_restrict": ("PART", "PART"),
    "part_focus": ("PART", "PART"),
    "interj": ("INTJ", "INTJ"),
    "abbrev": ("NOUN", "N"),
    "digit": ("NUM", "NUM"),
}

# CAMeL enc0 -> UniMorph pronominal enclitic tag
CAMEL_ENC_MAP: dict[str, str] = {
    "1s_poss": "PSS1S",
    "1p_poss": "PSS1P",
    "2ms_poss": "PSS2MS",
    "2fs_poss": "PSS2FS",
    "2d_poss": "PSS2D",
    "2mp_poss": "PSS2MP",
    "2fp_poss": "PSS2FP",
    "3ms_poss": "PSS3MS",
    "3fs_poss": "PSS3FS",
    "3d_poss": "PSS3D",
    "3mp_poss": "PSS3MP",
    "3fp_poss": "PSS3FP",
    "1s_dobj": "ACC1S",
    "1p_dobj": "ACC1P",
    "2ms_dobj": "ACC2MS",
    "2fs_dobj": "ACC2FS",
    "2d_dobj": "ACC2D",
    "2mp_dobj": "ACC2MP",
    "2fp_dobj": "ACC2FP",
    "3ms_dobj": "ACC3MS",
    "3fs_dobj": "ACC3FS",
    "3d_dobj": "ACC3D",
    "3mp_dobj": "ACC3MP",
    "3fp_dobj": "ACC3FP",
    "1s_pron": "ACC1S",
    "1p_pron": "ACC1P",
    "2ms_pron": "ACC2MS",
    "2fs_pron": "ACC2FS",
    "2d_pron": "ACC2D",
    "2mp_pron": "ACC2MP",
    "2fp_pron": "ACC2FP",
    "3ms_pron": "ACC3MS",
    "3fs_pron": "ACC3FS",
    "3d_pron": "ACC3D",
    "3mp_pron": "ACC3MP",
    "3fp_pron": "ACC3FP",
}


def map_wiktionary_pos(pos: str) -> str:
    """Map Wiktionary/Kaikki POS string to Universal POS."""
    return WIKTIONARY_POS_MAP.get(pos.strip().lower(), "NOUN")


def infer_upos_from_unimorph(tags: Iterable[str]) -> str:
    """Infer Universal POS from a UniMorph tag bundle."""
    for t in tags:
        up = t.strip().upper()
        if up in UNIMORPH_POS_TO_UPOS:
            return UNIMORPH_POS_TO_UPOS[up]
    return "NOUN"


def normalize_unimorph_tags(raw: str | Iterable[str]) -> list[str]:
    """Normalize a semicolon-separated string or iterable of tags into canonical UniMorph 4.0 tags."""
    if isinstance(raw, str):
        parts = [p.strip() for p in raw.replace(",", ";").split(";") if p.strip()]
    else:
        parts = [str(p).strip() for p in raw if str(p).strip()]

    out: list[str] = []
    seen: set[str] = set()
    for p in parts:
        upper = p.upper()
        canon = TAG_ALIASES.get(upper, upper)
        if canon and canon not in seen:
            seen.add(canon)
            out.append(canon)
    return out


def format_unimorph_tags(tags: Iterable[str]) -> str:
    """Serialize normalized UniMorph tags to semicolon-delimited SQLite representation."""
    return ";".join(normalize_unimorph_tags(tags))


def map_demorphy_tags(tags: Iterable[str]) -> list[str]:
    """Convert DEMorphy feature tags to canonical UniMorph 4.0 tags."""
    mapped: list[str] = []
    for raw in tags:
        up = raw.strip().upper()
        if up == "PA2":
            mapped.extend(["V.PTCP", "PST"])
        elif up == "PA1":
            mapped.extend(["V.PTCP", "PRS"])
        elif up in DEMORPHY_TAG_MAP:
            mapped.append(DEMORPHY_TAG_MAP[up])
    return normalize_unimorph_tags(mapped)


def map_camel_features(feat: dict[str, str]) -> tuple[str, list[str]]:
    """Map a CAMeL Morph feature dictionary into (UPOS, canonical UniMorph 4.0 tags)."""
    pos_raw = feat.get("pos", "noun")
    upos, um_pos = CAMEL_POS_MAP.get(pos_raw, ("NOUN", "N"))
    tags: list[str] = [um_pos]

    # Aspect / Mood / Voice (verbs)
    asp = feat.get("asp", "na")
    mod = feat.get("mod", "na")
    vox = feat.get("vox", "na")
    prc1 = feat.get("prc1", "0")

    if mod == "i":
        tags.append("IND")
    elif mod == "s":
        tags.append("SBJV")
    elif mod == "j":
        tags.append("JUSS")

    if prc1 in ("sa_fut", "Ha_fut", "ha_fut"):
        tags.append("FUT")
    elif asp == "p":
        tags.append("PST")
    elif asp == "i":
        tags.append("PRS")
    elif asp == "c":
        tags.append("IMP")

    if vox == "p":
        tags.append("PASS")

    # Person
    per = feat.get("per", "na")
    if per in ("1", "2", "3"):
        tags.append(per)

    # Gender
    gen = feat.get("gen", "na")
    if gen == "m":
        tags.append("MASC")
    elif gen == "f":
        tags.append("FEM")

    # Number
    num = feat.get("num", "na")
    if num == "s":
        tags.append("SG")
    elif num == "d":
        tags.append("DU")
    elif num in ("p", "b"):
        tags.append("PL")

    # Case
    cas = feat.get("cas", "na")
    if cas == "n":
        tags.append("NOM")
    elif cas == "a":
        tags.append("ACC")
    elif cas == "g":
        tags.append("GEN")

    # State / Definiteness
    stt = feat.get("stt", "na")
    prc0 = feat.get("prc0", "0")
    if prc0 == "Al_det" or stt == "d":
        tags.append("DEF")
    elif stt == "i":
        tags.append("INDF")

    # Enclitic
    enc0 = feat.get("enc0", "0")
    if enc0 in CAMEL_ENC_MAP:
        tags.append(CAMEL_ENC_MAP[enc0])

    return upos, normalize_unimorph_tags(tags)
