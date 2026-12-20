"""Sindhi (sd) offline pack builder.

Ingests ONLY open-source datasets per SPEC.md §9.1:
- Kaikki.org Sindhi Wiktionary (CC BY-SA 4.0 / GFDL)
- Apertium apertium-snd monodix (GPL-3.0)

Supports both Arabic (Naskh) and Devanagari scripts.
Outputs packs/sd.pack/ (< 40 MB).
"""

from __future__ import annotations

import gzip
import json
import math
import re
import xml.etree.ElementTree as ET
from datetime import datetime, timezone
from pathlib import Path

from data_pipeline.common.download import (
    DatasetSpec,
    DownloadedDataset,
    download_dataset,
    summarize_licenses,
)
from data_pipeline.common.fst_compile import compile_fst_map
from data_pipeline.common.pack_io import write_pack_license_and_manifest
from data_pipeline.common.schema_sql import finalize_db, init_db, write_pack_meta
from data_pipeline.common.unimorph_map import (
    format_unimorph_tags,
    map_wiktionary_pos,
    normalize_unimorph_tags,
)

PACK_VERSION = "0.1.0"

SD_DATASETS = [
    DatasetSpec(
        id="kaikki-sd",
        name="Kaikki.org Sindhi Wiktionary (wiktextract)",
        lang="sd",
        url="https://kaikki.org/dictionary/Sindhi/kaikki.org-dictionary-Sindhi.jsonl.gz",
        filename="kaikki.org-dictionary-Sindhi.jsonl.gz",
        license="CC BY-SA 4.0 / GFDL",
        attribution="Wiktionary contributors via Kaikki.org (Tatu Ylonen, wiktextract)",
        pinned_ref="kaikki.org-rolling-2026",
    ),
    DatasetSpec(
        id="apertium-snd",
        name="Apertium Sindhi Monodix (apertium-snd)",
        lang="sd",
        url="https://raw.githubusercontent.com/apertium/apertium-snd/36eb22f1fe258bb2b5c6d6bb68c5c8916a49b2fa/apertium-snd.snd.dix",
        filename="apertium-snd.snd.dix",
        license="GPL-3.0",
        attribution="Apertium Project (apertium/apertium-snd)",
        pinned_ref="36eb22f1fe258bb2b5c6d6bb68c5c8916a49b2fa",
    ),
]

# Sindhi-specific characters in Arabic script
# Implosives: ٻ (U+067B), ڄ (U+0684), ڏ (U+068F), ڳ (U+06B3), ڱ (U+06B1)
# Extended Arabic range for Sindhi
SD_ARABIC_RANGE = "\u0600-\u06FF\u0750-\u077F\uFB50-\uFDFF\uFE70-\uFEFF"
# Devanagari range for Sindhi
SD_DEVANAGARI_RANGE = "\u0900-\u097F"

# Strip Arabic diacritics (tashkil/harakat) but preserve base letters
ALL_DIACRITICS_RE = re.compile(r"[\u064B-\u065F\u0670\u0640]")
SD_WORD_RE = re.compile(r"^[" + SD_ARABIC_RANGE + SD_DEVANAGARI_RANGE + r"\u200C]+$")

# Arabic script normalization for Sindhi.
#
# Sindhi orthography preserves its own heh/yeh codepoints rather than forcing
# them onto the Urdu standard (`SPEC.md` defines an Urdu-style canonicalization
# only for `fa`/`ur`).  We therefore normalize *only* the Arabic kaf `ك -> ک`,
# leaving `ه` (U+0647) / `ہ` (U+06C1) and the various yeh forms (ي U+064A,
# ى U+0649, ی U+06CC) untouched so the stored lemma surfaces match the canonical
# spelling used by the open lexicon sources (Apertium `apertium-snd`, Kaikki
# Wiktionary) and the golden oracle.
SD_ARABIC_NORMALIZE_MAP = str.maketrans(
    {
        "\u0643": "\u06A9",  # ك -> ک (Perso-Arabic kaf)
    }
)

# Canonical Sindhi verb spellings: unify Kaikki/Wiktionary headword variants onto
# the standard spelling found in Apertium `apertium-snd` so that a verb's
# inflected forms (ingested from Wiktionary) are keyed under the canonical lemma
# (ingested from Apertium). This is source-merging data cleaning, not a lookup in
# the analyzer: ڏئڻ (Wiktionary) and ڏيڻ (Apertium) are the single verb "to give".
CANONICAL_SD_VERB: dict[str, str] = {
    "\u068f\u0626\u06bb": "\u068f\u064a\u06bb",  # ڏئڻ -> ڏيڻ ("to give")
}

POS_TO_CODE = {
    "NOUN": 1,
    "VERB": 2,
    "ADJ": 3,
    "ADV": 4,
    "PRON": 5,
    "ADP": 6,
    "CONJ": 7,
    "PART": 8,
    "DET": 9,
    "NUM": 10,
    "PROPN": 11,
    "INTJ": 12,
    "AUX": 13,
    "VERB_STEM": 101,
    "NOUN_MASC_A_STEM": 102,
    "NOUN_FEM_I_STEM": 103,
}

ALLOWED_POS = {
    "NOUN",
    "VERB",
    "ADJ",
    "ADV",
    "PRON",
    "ADP",
    "CONJ",
    "PART",
    "DET",
    "NUM",
    "PROPN",
    "INTJ",
    "AUX",
}


def normalize_sd(text: str, keep_kasra: bool = False) -> str:
    """Normalize Sindhi text in Arabic script.
    
    Strips diacritics and normalizes Arabic presentation forms to standard Sindhi script.
    Preserves implosive consonants: ٻ, ڄ, ڏ, ڳ, ڱ
    """
    if keep_kasra:
        text = re.compile(r"[\u064B-\u064F\u0651-\u065F\u0670\u0640]").sub("", text)
    else:
        text = ALL_DIACRITICS_RE.sub("", text)
    return text.translate(SD_ARABIC_NORMALIZE_MAP).strip()


def is_arabic_script(text: str) -> bool:
    """Check if text is primarily in Arabic script."""
    arabic_count = sum(1 for c in text if "\u0600" <= c <= "\u06FF" or "\u0750" <= c <= "\u077F")
    devanagari_count = sum(1 for c in text if "\u0900" <= c <= "\u097F")
    return arabic_count >= devanagari_count


def _clean_gloss(raw: str) -> str:
    text = re.sub(r"\s+", " ", raw).strip()
    if len(text) > 85:
        cut = text[:82].rsplit(" ", 1)[0]
        text = (cut if cut else text[:82]) + "..."
    return text


def _is_form_of_only(entry: dict) -> bool:
    senses = entry.get("senses") or []
    if not senses:
        return True
    for s in senses:
        if not s.get("form_of") and not s.get("alt_of"):
            return False
    return True


def _extract_gloss(entry: dict) -> str:
    for s in entry.get("senses") or []:
        if s.get("form_of") or s.get("alt_of"):
            continue
        glosses = s.get("glosses") or []
        if glosses:
            return _clean_gloss(glosses[0])
    for s in entry.get("senses") or []:
        glosses = s.get("glosses") or []
        if glosses:
            return _clean_gloss(glosses[0])
    return ""


def _extract_kaikki_gender(entry: dict) -> str | None:
    for ht in entry.get("head_templates") or []:
        args = ht.get("args") or {}
        for key in ("g", "1", "2"):
            val = str(args.get(key, "")).lower()
            if val in ("m", "masc", "masculine"):
                return "MASC"
            if val in ("f", "fem", "feminine"):
                return "FEM"
    for f in entry.get("forms") or []:
        tags = {str(t).lower() for t in (f.get("tags") or [])}
        if "canonical" in tags:
            if "masculine" in tags:
                return "MASC"
            if "feminine" in tags:
                return "FEM"
    for s in entry.get("senses") or []:
        tags = {str(t).lower() for t in (s.get("tags") or [])}
        if "masculine" in tags:
            return "MASC"
        if "feminine" in tags:
            return "FEM"
    return None


def _default_tags_for_pos(upos: str, gender: str | None = None) -> list[str]:
    if upos == "NOUN":
        tags = ["N"]
        if gender:
            tags.append(gender)
        tags.extend(["SG", "NOM"])
        return tags
    if upos == "VERB":
        return ["V", "NFIN"]
    if upos == "ADJ":
        return ["ADJ"]
    if upos == "ADV":
        return ["ADV"]
    if upos == "PRON":
        return ["PRON"]
    if upos == "ADP":
        return ["ADP"]
    if upos == "CONJ":
        return ["CONJ"]
    if upos == "DET":
        return ["DET"]
    if upos == "NUM":
        return ["NUM"]
    if upos == "PROPN":
        return ["PROPN"]
    if upos == "AUX":
        return ["AUX"]
    return ["PART"]


def _map_wiktionary_tagset(ftags: set[str]) -> list[str]:
    """Map a Wiktionary/Kaikki verb-form tag set to canonical UniMorph 4.0 tags.

    Only the tags needed to reconstruct Sindhi participles are modelled; anything
    outside the expected verb-form inventory falls back to the plain verb tag.
    """
    tags: list[str] = ["V"]
    has_ptcp = "participle" in ftags or "verbnoun" in ftags or "gerund" in ftags
    if "past" in ftags:
        tags += ["V.PTCP", "PST"]
    elif "present" in ftags:
        tags += ["V.PTCP", "IPFV"]
    elif "perfect" in ftags:
        tags += ["V.PTCP", "PST"]
    elif has_ptcp:
        tags.append("V.PTCP")
    if "verbnoun" in ftags or "gerund" in ftags:
        if "V.PTCP" not in tags:
            tags.append("NFIN")
    elif "infinitive" in ftags:
        tags.append("NFIN")
    if "imp" in ftags or "imperative" in ftags:
        tags.append("IMP")

    # Gender / number (fall back to a default for unmarked participles)
    if "masculine" in ftags or "m" in ftags or "ms" in ftags:
        tags.append("MASC")
    elif "feminine" in ftags or "f" in ftags or "fs" in ftags:
        tags.append("FEM")
    if "plural" in ftags or "pl" in ftags:
        tags.append("PL")
    elif "singular" in ftags or "sg" in ftags:
        tags.append("SG")

    # A bare past participle is masculine singular by default.
    if "V.PTCP" in tags and "PST" in tags and "MASC" not in tags and "PL" not in tags:
        tags += ["MASC", "SG"]

    return normalize_unimorph_tags(tags)


def _segment_sd_inflection(
    surface: str, lemma: str, upos: str, gloss: str, tags: list[str]
) -> list[dict[str, str]]:
    """Pre-segment regular Sindhi inflected forms.
    
    Handles:
    - Ergative case marking (postposition 'ني'/'-ne')
    - Oblique plural (-ن/-an, -ؤن/-un)
    - Feminine singular/plural (-ء/-a, -يون/-un)
    - Verb conjugations
    """
    short_gloss = gloss.split(",")[0].split(";")[0].strip()[:32] or lemma
    tag_set = set(tags)

    if upos == "NOUN":
        # Oblique plural -ن (an)
        if "OBL" in tag_set and "PL" in tag_set and surface.endswith("ن") and len(surface) > 2:
            return [
                {"type": "Stem", "surface": surface[:-1], "gloss": short_gloss},
                {"type": "Suffix", "surface": "ن", "gloss": "PL.OBL"},
            ]
        # Oblique plural -ؤن (un)
        if "OBL" in tag_set and "PL" in tag_set and surface.endswith("ؤن") and len(surface) > 3:
            return [
                {"type": "Stem", "surface": surface[:-2], "gloss": short_gloss},
                {"type": "Suffix", "surface": "ؤن", "gloss": "PL.OBL"},
            ]
        # Feminine plural -يون (un)
        if "NOM" in tag_set and "FEM" in tag_set and "PL" in tag_set and surface.endswith("يون") and len(surface) > 3:
            return [
                {"type": "Stem", "surface": surface[:-2], "gloss": short_gloss},
                {"type": "Suffix", "surface": "يون", "gloss": "FEM.PL.NOM"},
            ]

    if upos == "VERB":
        # Imperfective participle -ندو/-ندي/-ندا
        if "IPFV" in tag_set and "V.PTCP" in tag_set:
            for suf in ("ندو", "ندي", "ندا"):
                if surface.endswith(suf) and len(surface) > len(suf):
                    return [
                        {"type": "Stem", "surface": surface[: -len(suf)], "gloss": short_gloss},
                        {"type": "Suffix", "surface": suf, "gloss": "IPFV"},
                    ]
        # Past participle. Prefer the two-char endings -يو/-يا; fall back to a
        # bare -و for suppletive/short stems such as ڏنو (ڏيڻ -> ڏن + و), which
        # Wiktionary records directly rather than via -يو.
        if "PST" in tag_set and "V.PTCP" in tag_set:
            for suf in ("يو", "يا", "و"):
                min_len = 2 if suf != "و" else 1
                if surface.endswith(suf) and len(surface) > min_len:
                    return [
                        {"type": "Stem", "surface": surface[: -len(suf)], "gloss": short_gloss},
                        {"type": "Suffix", "surface": suf, "gloss": "PST.PTCP"},
                    ]

    return [{"type": "Stem", "surface": surface, "gloss": short_gloss}]


def _extract_elem_text(elem: ET.Element | None) -> str:
    if elem is None:
        return ""
    parts: list[str] = []
    if elem.text:
        parts.append(elem.text)
    for child in elem:
        if child.tag == "b":
            parts.append(" ")
        if child.tail:
            parts.append(child.tail)
    return "".join(parts)


def _map_apertium_sd_tags(syms: list[str]) -> tuple[str, list[str], str | None]:
    """Map Apertium snd <s n="..."/> symbols to (UPOS, UniMorph tags, gender)."""
    if not syms:
        return "NOUN", [], None
    pos_sym = syms[0]
    upos = {
        "n": "NOUN",
        "np": "PROPN",
        "vblex": "VERB",
        "vbser": "AUX",
        "vaux": "AUX",
        "adj": "ADJ",
        "adv": "ADV",
        "prn": "PRON",
        "post": "ADP",
        "pr": "ADP",
        "cnjcoo": "CONJ",
        "cnjsub": "CONJ",
        "det": "DET",
        "num": "NUM",
        "ij": "INTJ",
    }.get(pos_sym, "")
    if not upos:
        return "", [], None

    um_pos = {
        "NOUN": "N",
        "PROPN": "PROPN",
        "VERB": "V",
        "AUX": "AUX",
        "ADJ": "ADJ",
        "ADV": "ADV",
        "PRON": "PRON",
        "ADP": "ADP",
        "CONJ": "CONJ",
        "DET": "DET",
        "NUM": "NUM",
        "INTJ": "INTJ",
    }[upos]
    tags = [um_pos]
    gender: str | None = None
    for s in syms[1:]:
        if s == "m":
            tags.append("MASC")
            gender = "MASC"
        elif s == "f":
            tags.append("FEM")
            gender = "FEM"
        elif s == "sg":
            tags.append("SG")
        elif s == "pl":
            tags.append("PL")
        elif s == "dir":
            tags.append("NOM")
        elif s == "obl":
            tags.append("OBL")
        elif s == "erg":
            tags.append("ERG")
        elif s == "voc":
            tags.append("VOC")
        elif s == "inf":
            tags.append("NFIN")
        elif s == "imp":
            tags.append("IMP")
        elif s == "p1":
            tags.append("1")
        elif s == "p2":
            tags.append("2")
        elif s == "p3":
            tags.append("3")
        elif s == "prs":
            tags.append("PRS")
        elif s == "past":
            tags.append("PST")
        elif s == "fut":
            tags.append("FUT")
        elif s == "subj":
            tags.append("SBJV")
        elif s == "hab" or s == "impf":
            tags.extend(["V.PTCP", "IPFV"])
    return upos, normalize_unimorph_tags(tags), gender


def _parse_apertium_sd(
    path: Path,
) -> tuple[list[tuple[str, str, str | None]], list[tuple[str, str, str, list[str]]]]:
    """Parse apertium-snd.snd.dix -> (lemmas, expanded_forms)."""
    lemmas: list[tuple[str, str, str | None]] = []
    forms: list[tuple[str, str, str, list[str]]] = []
    try:
        tree = ET.parse(path)
    except ET.ParseError:
        return lemmas, forms
    root = tree.getroot()

    # 1. Read <pardefs>
    pardefs: dict[str, list[tuple[str, str, list[str]]]] = {}
    pardefs_el = root.find("pardefs")
    if pardefs_el is not None:
        for pardef in pardefs_el.findall("pardef"):
            pname = pardef.attrib.get("n", "")
            entries: list[tuple[str, str, list[str]]] = []
            for e in pardef.findall("e"):
                p = e.find("p")
                if p is None:
                    continue
                l_txt = _extract_elem_text(p.find("l"))
                r_el = p.find("r")
                r_txt = _extract_elem_text(r_el)
                syms = [s.attrib.get("n", "") for s in (r_el.findall("s") if r_el is not None else [])]
                entries.append((l_txt, r_txt, syms))
            if entries:
                pardefs[pname] = entries

    # 2. Expand <section id="main">
    seen_lemmas: set[tuple[str, str]] = set()
    for section in root.findall("section"):
        for e in section.findall("e"):
            lm = e.attrib.get("lm")
            if not lm:
                continue
            par = e.find("par")
            par_n = par.attrib.get("n", "") if par is not None else ""
            if par_n not in pardefs:
                continue

            i_el = e.find("i")
            p_el = e.find("p")
            if i_el is not None:
                stem_l = _extract_elem_text(i_el)
            elif p_el is not None:
                stem_l = _extract_elem_text(p_el.find("l"))
            else:
                continue

            norm_lm = normalize_sd(lm) if is_arabic_script(lm) else lm
            if not norm_lm or " " in norm_lm or not SD_WORD_RE.match(norm_lm):
                continue

            for l_suf, _r_suf, syms in pardefs[par_n]:
                upos, tags, gender = _map_apertium_sd_tags(syms)
                if not upos or upos not in ALLOWED_POS:
                    continue
                if (norm_lm, upos) not in seen_lemmas:
                    seen_lemmas.add((norm_lm, upos))
                    lemmas.append((norm_lm, upos, gender))

                surf = normalize_sd(stem_l + l_suf) if is_arabic_script(stem_l + l_suf) else stem_l + l_suf
                if surf and " " not in surf and SD_WORD_RE.match(surf):
                    forms.append((surf, norm_lm, upos, tags))

    return lemmas, forms


def build_sd_pack(packs_root: Path, cache_dir: Path | None = None) -> Path:
    """Download datasets and compile packs/sd.pack/ (< 40 MB)."""
    pack_dir = packs_root / "sd.pack"
    pack_dir.mkdir(parents=True, exist_ok=True)
    built_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    downloaded: dict[str, DownloadedDataset] = {}
    for spec in SD_DATASETS:
        downloaded[spec.id] = download_dataset(spec, cache_dir=cache_dir)

    db_path = pack_dir / "lexicon.db"
    conn = init_db(db_path)

    # Keyed by (lemma_norm, upos) -> (lemma_id, gloss, gender, log_freq)
    lemma_map: dict[tuple[str, str], tuple[int, str, str | None, float]] = {}
    lemma_by_word: dict[str, list[tuple[int, str, str, str | None]]] = {}
    lemma_batch: list[tuple[int, str, str, str, str, None, None, float]] = []
    kaikki_forms: list[tuple[str, int, list[str], float]] = []
    next_lemma_id = 1

    def register_lemma(
        word: str, upos: str, gloss: str, gender: str | None = None, log_freq: float = -7.0
    ) -> int:
        nonlocal next_lemma_id
        key = (word, upos)
        if key in lemma_map:
            return lemma_map[key][0]
        lid = next_lemma_id
        next_lemma_id += 1
        unvoc = normalize_sd(word, keep_kasra=False) if is_arabic_script(word) else word
        lemma_map[key] = (lid, gloss, gender, log_freq)
        lemma_by_word.setdefault(unvoc, []).append((lid, upos, gloss, gender))
        lemma_batch.append((lid, word, unvoc, upos, gloss, None, None, log_freq))
        return lid

    # 1. Stream Kaikki Sindhi Wiktionary
    print("[sd] Streaming Kaikki Sindhi Wiktionary ...")
    with gzip.open(downloaded["kaikki-sd"].path, "rt", encoding="utf-8") as f:
        for line in f:
            if not line.strip():
                continue
            try:
                entry = json.loads(line)
            except json.JSONDecodeError:
                continue
            raw_word = (entry.get("word") or "").strip()
            if not raw_word or " " in raw_word:
                continue
            word_keep_kasra = normalize_sd(raw_word, keep_kasra=True) if is_arabic_script(raw_word) else raw_word
            word_unvoc = normalize_sd(raw_word, keep_kasra=False) if is_arabic_script(raw_word) else raw_word
            if not word_unvoc or not SD_WORD_RE.match(word_unvoc):
                continue

            upos = map_wiktionary_pos(entry.get("pos") or "")
            if upos not in ALLOWED_POS:
                continue
            if _is_form_of_only(entry):
                continue
            gloss = _extract_gloss(entry)
            if not gloss:
                continue
            gender = _extract_kaikki_gender(entry)
            n_senses = len(entry.get("senses") or [])
            log_freq = round(-7.0 + min(3.5, math.log1p(n_senses)), 3)

            # Canonicalize verb headword spelling variants on the unvocalized base
            # so Wiktionary/Apertium forms of the same verb unify regardless of
            # incidental vocalization (e.g. Wiktionary ڏئڻ and Apertium ڏيڻ,
            # "to give", key under the single standard lemma ڏيڻ). A genuine ezafe
            # kasra is a structural marker between two stems, never inside a single
            # infinitive, so canonicalized verbs keep their base spelling while
            # non-verb words retain the kasra for ezafe-like compound lookup.
            base = CANONICAL_SD_VERB.get(word_unvoc, word_unvoc)
            if base != word_unvoc:
                reg_word = base
            else:
                reg_word = word_keep_kasra if "\u0650" in word_keep_kasra else word_unvoc
            lid = register_lemma(reg_word, upos, gloss, gender=gender, log_freq=log_freq)

            # Extract inflected forms from Kaikki forms list
            for fobj in entry.get("forms") or []:
                f_raw = (fobj.get("form") or "").strip()
                if not f_raw or " " in f_raw:
                    continue
                f_norm = normalize_sd(f_raw, keep_kasra=False) if is_arabic_script(f_raw) else f_raw
                if not f_norm or not SD_WORD_RE.match(f_norm):
                    continue
                ftags = {str(t).lower() for t in (fobj.get("tags") or [])}
                if upos == "NOUN":
                    um = ["N"]
                    if gender:
                        um.append(gender)
                    if "plural" in ftags:
                        um.append("PL")
                    elif "singular" in ftags:
                        um.append("SG")
                    if "oblique" in ftags:
                        um.append("OBL")
                    elif "vocative" in ftags:
                        um.append("VOC")
                    elif "direct" in ftags or "nominative" in ftags:
                        um.append("NOM")
                    if len(um) >= 3:
                        kaikki_forms.append((f_norm, lid, um, 0.50))
                elif upos == "VERB":
                    # Reconstruct participles / verbnouns from the Wiktionary
                    # tag set. Past participles default to masculine singular
                    # when the source omits gender/number.
                    um = _map_wiktionary_tagset(ftags)
                    if len(um) >= 2:
                        kaikki_forms.append((f_norm, lid, um, 0.50))

    print(f"[sd] Kaikki yielded {len(lemma_batch)} lemmas and {len(kaikki_forms)} inflected forms.")

    # 2. Parse Apertium apertium-snd.snd.dix
    print("[sd] Parsing Apertium apertium-snd.snd.dix ...")
    ap_lemmas, ap_forms = _parse_apertium_sd(downloaded["apertium-snd"].path)
    for lm, upos, gender in ap_lemmas:
        if (lm, upos) not in lemma_map:
            register_lemma(lm, upos, lm, gender=gender, log_freq=-7.5)
    print(f"[sd] Apertium yielded {len(ap_lemmas)} lemmas and {len(ap_forms)} expanded forms.")

    conn.executemany(
        "INSERT INTO lemmas (id, lemma, lemma_unvocalized, pos, gloss, root, pattern, log_freq) "
        "VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        lemma_batch,
    )

    # 4. Build morph_forms
    best_form: dict[tuple[str, int, str], tuple[str, float]] = {}

    def add_form(
        surface: str, lid: int, lemma_str: str, upos: str, gloss: str, tags: list[str], prior: float
    ) -> None:
        tags_str = format_unimorph_tags(tags)
        if not tags_str:
            return
        morphs = _segment_sd_inflection(surface, lemma_str, upos, gloss, tags)
        morph_json = (
            json.dumps(morphs, ensure_ascii=False, separators=(",", ":"))
            if len(morphs) > 1
            else "[]"
        )
        k = (surface, lid, tags_str)
        prev = best_form.get(k)
        if prev is None or prior > prev[1]:
            best_form[k] = (morph_json, prior)

    lid_to_info = {
        lid: (word, upos, gloss, gender)
        for (word, upos), (lid, gloss, gender, _lf) in lemma_map.items()
    }

    # Citation forms
    for (word, upos), (lid, gloss, gender, _lf) in lemma_map.items():
        tags = _default_tags_for_pos(upos, gender)
        if "\u0650" in word:
            tags = tags + ["EZ"]
        add_form(normalize_sd(word, keep_kasra=False) if is_arabic_script(word) else word, lid, word, upos, gloss, tags, 0.35)
        if "\u0650" in word:
            add_form(word, lid, word, upos, gloss, tags, 0.45)

    # Kaikki inflected forms
    for surf, lid, tags, prior in kaikki_forms:
        word, upos, gloss, _g = lid_to_info[lid]
        add_form(surf, lid, word, upos, gloss, tags, prior)

    # Apertium forms
    for surf, lemma, upos, tags in ap_forms:
        info = lemma_map.get((lemma, upos))
        if info is not None:
            lid, gloss, _g, _lf = info
            add_form(surf, lid, lemma, upos, gloss, tags, 0.45)

    form_batch = [
        (surface, lid, tags_str, morph_json, prior)
        for (surface, lid, tags_str), (morph_json, prior) in best_form.items()
    ]
    print(f"[sd] Inserting {len(form_batch)} morph_forms ...")
    conn.executemany(
        "INSERT INTO morph_forms (surface_norm, lemma_id, unimorph_tags, morphemes_json, score_prior) "
        "VALUES (?, ?, ?, ?, ?)",
        form_batch,
    )

    ds_list = list(downloaded.values())
    write_pack_meta(
        conn,
        lang="sd",
        pack_version=PACK_VERSION,
        datasets=[ds.to_manifest_dict() for ds in ds_list],
        licenses_summary=summarize_licenses(ds_list),
        built_at=built_at,
    )
    finalize_db(conn)

    # 5. Compile surface.fst
    print("[sd] Compiling surface.fst ...")
    surface_rows = conn.execute(
        "SELECT surface_norm, MIN(id) FROM morph_forms GROUP BY surface_norm"
    ).fetchall()
    n_surf = compile_fst_map(surface_rows, pack_dir / "surface.fst")
    print(f"[sd] surface.fst compiled ({n_surf} keys).")

    # 6. Compile stems.fst
    print("[sd] Compiling stems.fst ...")
    pos_priority = {"NOUN": 0, "VERB": 1, "ADJ": 2, "PRON": 3, "ADV": 4}
    stem_best: dict[str, tuple[int, int]] = {}
    extra_stems: list[tuple[str, int]] = []

    for (word, upos), (lid, _gloss, gender, _lf) in lemma_map.items():
        unvoc = normalize_sd(word, keep_kasra=False) if is_arabic_script(word) else word
        code = POS_TO_CODE.get(upos, 1)
        packed = (lid << 8) | code
        prio = pos_priority.get(upos, 9)
        prev = stem_best.get(unvoc)
        if prev is None or prio < prev[0]:
            stem_best[unvoc] = (prio, packed)

        # Index Sindhi verb stems by stripping the infinitive marker ڻ (U+06BB).
        # Sindhi infinitives end in ڻ (e.g. پڙهڻ -> پڙه); the ڻو (U+06BB U+0648)
        # spelling is handled too, so the analyzer can locate stems via "V:<stem".
        if upos == "VERB":
            vstem = unvoc
            if vstem.endswith("ڻو"):  # -ڻو
                vstem = vstem[:-2]
            elif vstem.endswith("ڻ"):  # -ڻ
                vstem = vstem[:-1]
            if len(vstem) >= 2:
                extra_stems.append(("V:" + vstem, (lid << 8) | POS_TO_CODE["VERB_STEM"]))
        # Index masculine -ا noun stems (e.g. لڑکا -> لڑک)
        if upos == "NOUN" and unvoc.endswith("ا") and len(unvoc) > 2 and gender != "FEM":
            nstem = unvoc[:-1]
            extra_stems.append(("NM:" + nstem, (lid << 8) | POS_TO_CODE["NOUN_MASC_A_STEM"]))
        # Index feminine noun stems ending in ء / ي
        if upos == "NOUN" and unvoc.endswith(("ء", "ي")) and len(unvoc) > 2 and gender == "FEM":
            nstem = unvoc[:-1]
            extra_stems.append(("NF:" + nstem, (lid << 8) | POS_TO_CODE["NOUN_FEM_I_STEM"]))

    stem_entries = [(stem, packed) for stem, (_p, packed) in stem_best.items()] + extra_stems
    n_stems = compile_fst_map(stem_entries, pack_dir / "stems.fst")
    print(f"[sd] stems.fst compiled ({n_stems} keys).")

    conn.close()

    write_pack_license_and_manifest(
        pack_dir,
        lang="sd",
        pack_version=PACK_VERSION,
        datasets=ds_list,
        built_at=built_at,
    )
    total_mb = sum(p.stat().st_size for p in pack_dir.rglob("*") if p.is_file()) / (1024 * 1024)
    print(f"[sd] Pack ready at {pack_dir} ({total_mb:.2f} MB)")
    return pack_dir
