"""Urdu (ur) offline pack builder.

Ingests ONLY open-source datasets per SPEC.md §9.1 (strictly excluding CLE Urdu):
- Kaikki.org Urdu Wiktionary (CC BY-SA 4.0 / GFDL)
- UniMorph urd (CC BY-SA 3.0)
- Apertium apertium-urd monodix (GPL-3.0)

Outputs packs/ur.pack/ (< 40 MB).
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
from data_pipeline.common.morph_json import compact_morphemes
from data_pipeline.common.pack_io import write_pack_license_and_manifest
from data_pipeline.common.provenance import romanizations, source_bits, vocalized_headword
from data_pipeline.common.schema_sql import finalize_db, init_db, write_pack_meta
from data_pipeline.common.unimorph_map import (
    format_unimorph_tags,
    infer_upos_from_unimorph,
    map_wiktionary_pos,
    normalize_unimorph_tags,
)

PACK_VERSION = "0.1.0"

UR_DATASETS = [
    DatasetSpec(
        id="kaikki-ur",
        name="Kaikki.org Urdu Wiktionary (wiktextract)",
        lang="ur",
        url="https://kaikki.org/dictionary/Urdu/kaikki.org-dictionary-Urdu.jsonl.gz",
        filename="kaikki.org-dictionary-Urdu.jsonl.gz",
        license="CC BY-SA 4.0 / GFDL",
        attribution="Wiktionary contributors via Kaikki.org (Tatu Ylonen, wiktextract)",
        pinned_ref="kaikki.org-rolling-2026",
    ),
    DatasetSpec(
        id="unimorph-urd",
        name="UniMorph Urdu (urd)",
        lang="ur",
        url="https://raw.githubusercontent.com/unimorph/urd/17b2fb34fac79ba7bc4b90f8e10e6a25bac3d396/urd",
        filename="unimorph_urd.tsv",
        license="CC BY-SA 3.0",
        attribution="UniMorph Project (unimorph/urd)",
        pinned_ref="17b2fb34fac79ba7bc4b90f8e10e6a25bac3d396",
    ),
    DatasetSpec(
        id="apertium-urd",
        name="Apertium Urdu Monodix (apertium-urd)",
        lang="ur",
        url="https://raw.githubusercontent.com/apertium/apertium-urd/8d83e85d124c20697d1a44f0089a93fe34777c5a/apertium-urd.urd.dix",
        filename="apertium-urd.urd.dix",
        license="GPL-3.0",
        attribution="Apertium Project (apertium/apertium-urd)",
        pinned_ref="8d83e85d124c20697d1a44f0089a93fe34777c5a",
    ),
]

# Strip Arabic diacritics EXCEPT we handle ezafe kasra separately when needed
ALL_DIACRITICS_RE = re.compile(r"[\u064B-\u065F\u0670\u0640]")
NON_KASRA_DIACRITICS_RE = re.compile(r"[\u064B-\u064F\u0651-\u065F\u0670\u0640]")
UR_WORD_RE = re.compile(r"^[\u0600-\u06FF\u200C]+$")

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


def normalize_ur(text: str, keep_kasra: bool = False) -> str:
    """Normalize Arabic presentation forms to standard Urdu script."""
    if keep_kasra:
        text = NON_KASRA_DIACRITICS_RE.sub("", text)
    else:
        text = ALL_DIACRITICS_RE.sub("", text)
    return normalize_ur_letters(text)


def normalize_ur_letters(text: str) -> str:
    """Map Arabic letter variants to standard Urdu letters, keeping vowel marks."""
    return (
        text.replace("\u0643", "\u06A9")  # ك -> ک
        .replace("\u064A", "\u06CC")  # ي -> ی
        .replace("\u0649", "\u06CC")  # ى -> ی
        .replace("\u0647", "\u06C1")  # ه -> ہ (Urdu heh goal)
        .strip()
    )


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


def _segment_ur_inflection(
    surface: str, lemma: str, upos: str, gloss: str, tags: list[str]
) -> list[dict[str, str]]:
    """Pre-segment regular Urdu inflected forms."""
    short_gloss = gloss.split(",")[0].split(";")[0].strip()[:32] or lemma
    tag_set = set(tags)

    if upos == "NOUN" and "PL" in tag_set:
        if "OBL" in tag_set and surface.endswith("وں") and len(surface) > 2:
            return [
                {"type": "Stem", "surface": surface[:-2], "gloss": short_gloss},
                {"type": "Suffix", "surface": "وں", "gloss": "PL.OBL"},
            ]
        if "NOM" in tag_set and "FEM" in tag_set and surface.endswith("یں") and len(surface) > 2:
            return [
                {"type": "Stem", "surface": surface[:-2], "gloss": short_gloss},
                {"type": "Suffix", "surface": "یں", "gloss": "FEM.PL.NOM"},
            ]
        if "NOM" in tag_set and "FEM" in tag_set and surface.endswith("یاں") and len(surface) > 3:
            return [
                {"type": "Stem", "surface": surface[:-2], "gloss": short_gloss},
                {"type": "Suffix", "surface": "اں", "gloss": "FEM.PL.NOM"},
            ]

    if upos == "VERB":
        if "IPFV" in tag_set and "V.PTCP" in tag_set:
            for suf in ("تے", "تا", "تی", "تیں"):
                if surface.endswith(suf) and len(surface) > len(suf):
                    return [
                        {"type": "Stem", "surface": surface[: -len(suf)], "gloss": short_gloss},
                        {"type": "Suffix", "surface": suf, "gloss": "IPFV"},
                    ]
        if "SBJV" in tag_set and "1" in tag_set and "SG" in tag_set:
            for suf in ("ؤں", "وں"):
                if surface.endswith(suf) and len(surface) > len(suf):
                    return [
                        {"type": "Stem", "surface": surface[: -len(suf)], "gloss": short_gloss},
                        {"type": "Suffix", "surface": suf, "gloss": "1SG.SBJV"},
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


def _map_apertium_urd_tags(syms: list[str]) -> tuple[str, list[str], str | None]:
    """Map Apertium urd <s n="..."/> symbols to (UPOS, UniMorph tags, gender)."""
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


def _parse_apertium_urd(
    path: Path,
) -> tuple[list[tuple[str, str, str | None]], list[tuple[str, str, str, list[str]]]]:
    """Parse apertium-urd.urd.dix -> (lemmas, expanded_forms)."""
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

            norm_lm = normalize_ur(lm)
            if not norm_lm or " " in norm_lm or not UR_WORD_RE.match(norm_lm):
                continue

            for l_suf, _r_suf, syms in pardefs[par_n]:
                upos, tags, gender = _map_apertium_urd_tags(syms)
                if not upos or upos not in ALLOWED_POS:
                    continue
                if (norm_lm, upos) not in seen_lemmas:
                    seen_lemmas.add((norm_lm, upos))
                    lemmas.append((norm_lm, upos, gender))

                surf = normalize_ur(stem_l + l_suf)
                if surf and " " not in surf and UR_WORD_RE.match(surf):
                    forms.append((surf, norm_lm, upos, tags))

    return lemmas, forms


def build_ur_pack(packs_root: Path, cache_dir: Path | None = None) -> Path:
    """Download datasets and compile packs/ur.pack/ (< 40 MB)."""
    pack_dir = packs_root / "ur.pack"
    pack_dir.mkdir(parents=True, exist_ok=True)
    built_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    downloaded: dict[str, DownloadedDataset] = {}
    for spec in UR_DATASETS:
        downloaded[spec.id] = download_dataset(spec, cache_dir=cache_dir)

    db_path = pack_dir / "lexicon.db"
    conn = init_db(db_path)

    # Keyed by (lemma_norm, upos) -> (lemma_id, gloss, gender, log_freq)
    lemma_map: dict[tuple[str, str], tuple[int, str, str | None, float]] = {}
    lemma_by_word: dict[str, list[tuple[int, str, str, str | None]]] = {}
    lemma_batch: list[tuple] = []
    kaikki_forms: list[tuple[str, int, list[str], float]] = []
    next_lemma_id = 1
    # Readings sharing one spelling and POS but not one etymology (e.g. علم 'ilm "knowledge" and علم 'alam "flag").
    # They get their own lemma row and citation form; inflected forms stay with the first.
    homographs: list[tuple[str, str, str | None, int]] = []
    seen_etymologies: dict[tuple[str, str], set[object]] = {}
    lemma_sources: dict[int, int] = {}
    bits = source_bits(downloaded)

    def register_lemma(
        word: str,
        upos: str,
        gloss: str,
        source: int,
        gender: str | None = None,
        log_freq: float = -7.0,
        etymology: object = None,
        vocalized: str | None = None,
        translit: str | None = None,
    ) -> int:
        nonlocal next_lemma_id
        key = (word, upos)
        seen = seen_etymologies.setdefault(key, set())
        is_homograph = key in lemma_map
        if is_homograph and (etymology is None or etymology in seen):
            lid = lemma_map[key][0]
            lemma_sources[lid] |= source
            return lid
        # Later etymologies rank just below the first, in dictionary order.
        log_freq = round(log_freq - 0.3 * len(seen), 3)
        seen.add(etymology)
        lid = next_lemma_id
        next_lemma_id += 1
        unvoc = normalize_ur(word, keep_kasra=False)
        lemma_sources[lid] = source
        lemma_batch.append((lid, word, unvoc, upos, gloss, None, None, log_freq, vocalized, translit))
        if is_homograph:
            homographs.append((word, upos, gender, lid))
            return lid
        lemma_map[key] = (lid, gloss, gender, log_freq)
        lemma_by_word.setdefault(unvoc, []).append((lid, upos, gloss, gender))
        return lid

    # 1. Stream Kaikki Urdu Wiktionary
    print("[ur] Streaming Kaikki Urdu Wiktionary ...")
    with gzip.open(downloaded["kaikki-ur"].path, "rt", encoding="utf-8") as f:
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
            word_keep_kasra = normalize_ur(raw_word, keep_kasra=True)
            word_unvoc = normalize_ur(raw_word, keep_kasra=False)
            if not word_unvoc or not UR_WORD_RE.match(word_unvoc):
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

            # Preserve explicit kasra for ezafe compounds (e.g. وزیرِاعظم, قابلِتوجہ)
            canonical = word_keep_kasra if "\u0650" in word_keep_kasra else word_unvoc
            marked = vocalized_headword(entry)
            readings = romanizations(entry)
            lid = register_lemma(
                canonical,
                upos,
                gloss,
                bits["kaikki-ur"],
                gender=gender,
                log_freq=log_freq,
                etymology=entry.get("etymology_number") or 1,
                vocalized=normalize_ur_letters(marked) if marked else None,
                translit=readings[0] if readings else None,
            )

            # Extract inflected forms from Kaikki forms list
            for fobj in entry.get("forms") or []:
                f_raw = (fobj.get("form") or "").strip()
                if not f_raw or " " in f_raw:
                    continue
                f_norm = normalize_ur(f_raw, keep_kasra=False)
                if not f_norm or not UR_WORD_RE.match(f_norm):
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

    print(f"[ur] Kaikki yielded {len(lemma_batch)} lemmas and {len(kaikki_forms)} inflected forms.")

    # 2. Parse Apertium apertium-urd.urd.dix
    print("[ur] Parsing Apertium apertium-urd.urd.dix ...")
    ap_lemmas, ap_forms = _parse_apertium_urd(downloaded["apertium-urd"].path)
    for lm, upos, gender in ap_lemmas:
        register_lemma(lm, upos, lm, bits["apertium-urd"], gender=gender, log_freq=-7.5)
    print(f"[ur] Apertium yielded {len(ap_lemmas)} lemmas and {len(ap_forms)} expanded forms.")

    # 3. Parse UniMorph urd
    print("[ur] Reading UniMorph urd ...")
    um_forms_raw: list[tuple[str, str, str, list[str]]] = []
    with downloaded["unimorph-urd"].path.open("r", encoding="utf-8") as f:
        for raw in f:
            line = raw.strip()
            if not line or "\t" not in line:
                continue
            parts = line.split("\t")
            if len(parts) < 3:
                continue
            lemma = normalize_ur(parts[0], keep_kasra=False)
            surface = normalize_ur(parts[1], keep_kasra=False)
            if not lemma or not surface or " " in surface or not UR_WORD_RE.match(surface):
                continue
            tags = normalize_unimorph_tags(parts[2])
            if not tags:
                continue
            upos = infer_upos_from_unimorph(tags)
            if upos not in ALLOWED_POS:
                continue
            if (lemma, upos) in lemma_map or lemma not in lemma_by_word:
                register_lemma(lemma, upos, lemma, bits["unimorph-urd"], log_freq=-7.2)
            um_forms_raw.append((surface, lemma, upos, tags))
    print(f"[ur] UniMorph urd yielded {len(um_forms_raw)} single-word forms.")

    conn.executemany(
        "INSERT INTO lemmas (id, lemma, lemma_unvocalized, pos, gloss, root, pattern, log_freq, "
        "vocalized, translit, source_mask) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        [(*row, lemma_sources[row[0]]) for row in lemma_batch],
    )

    # 4. Build morph_forms
    best_form: dict[tuple[str, int, str], tuple[str, float]] = {}

    form_sources: dict[tuple[str, int, str], int] = {}

    def add_form(
        surface: str,
        lid: int,
        lemma_str: str,
        upos: str,
        gloss: str,
        tags: list[str],
        prior: float,
        source: int,
    ) -> None:
        tags_str = format_unimorph_tags(tags)
        if not tags_str:
            return
        morphs = _segment_ur_inflection(surface, lemma_str, upos, gloss, tags)
        morph_json = (
            json.dumps(morphs, ensure_ascii=False, separators=(",", ":"))
            if len(morphs) > 1
            else "[]"
        )
        k = (surface, lid, tags_str)
        form_sources[k] = form_sources.get(k, 0) | source
        prev = best_form.get(k)
        if prev is None or prior > prev[1]:
            best_form[k] = (morph_json, prior)

    lid_to_info = {
        lid: (word, upos, gloss, gender)
        for (word, upos), (lid, gloss, gender, _lf) in lemma_map.items()
    }

    lid_to_info.update({row[0]: (row[1], row[3], row[4], None) for row in lemma_batch if row[0] not in lid_to_info})

    # Citation forms
    citations = [(word, upos, gender, lid) for (word, upos), (lid, _g, gender, _lf) in lemma_map.items()]
    for word, upos, gender, lid in citations + homographs:
        gloss = lid_to_info[lid][2]
        source = lemma_sources[lid]
        tags = _default_tags_for_pos(upos, gender)
        if "\u0650" in word:
            tags = tags + ["EZ"]
        add_form(normalize_ur(word, keep_kasra=False), lid, word, upos, gloss, tags, 0.35, source)
        if "\u0650" in word:
            add_form(word, lid, word, upos, gloss, tags, 0.45, source)

    # Kaikki inflected forms
    for surf, lid, tags, prior in kaikki_forms:
        word, upos, gloss, _g = lid_to_info[lid]
        add_form(surf, lid, word, upos, gloss, tags, prior, bits["kaikki-ur"])

    # UniMorph forms
    for surf, lemma, upos, tags in um_forms_raw:
        info = lemma_map.get((lemma, upos))
        if info is not None:
            lid, gloss, _g, _lf = info
            add_form(surf, lid, lemma, upos, gloss, tags, 0.55, bits["unimorph-urd"])
        else:
            cands = lemma_by_word.get(lemma)
            if cands:
                lid, actual_upos, gloss, _g = cands[0]
                add_form(surf, lid, lemma, actual_upos, gloss, tags, 0.50, bits["unimorph-urd"])

    # Apertium forms
    for surf, lemma, upos, tags in ap_forms:
        info = lemma_map.get((lemma, upos))
        if info is not None:
            lid, gloss, _g, _lf = info
            add_form(surf, lid, lemma, upos, gloss, tags, 0.45, bits["apertium-urd"])

    form_batch = [
        (
            surface,
            lid,
            tags_str,
            compact_morphemes(morph_json, lid_to_info[lid][0], lid_to_info[lid][2]),
            prior,
            form_sources[(surface, lid, tags_str)],
        )
        for (surface, lid, tags_str), (morph_json, prior) in best_form.items()
    ]
    print(f"[ur] Inserting {len(form_batch)} morph_forms ...")
    conn.executemany(
        "INSERT INTO morph_forms (surface_norm, lemma_id, unimorph_tags, morphemes_json, score_prior, source_mask) "
        "VALUES (?, ?, ?, ?, ?, ?)",
        form_batch,
    )

    ds_list = list(downloaded.values())
    write_pack_meta(
        conn,
        lang="ur",
        pack_version=PACK_VERSION,
        datasets=[ds.to_manifest_dict() for ds in ds_list],
        licenses_summary=summarize_licenses(ds_list),
        built_at=built_at,
    )
    finalize_db(conn)

    # 5. Compile surface.fst
    print("[ur] Compiling surface.fst ...")
    surface_rows = conn.execute(
        "SELECT surface_norm, MIN(id) FROM morph_forms GROUP BY surface_norm"
    ).fetchall()
    n_surf = compile_fst_map(surface_rows, pack_dir / "surface.fst")
    print(f"[ur] surface.fst compiled ({n_surf} keys).")

    # 6. Compile stems.fst
    print("[ur] Compiling stems.fst ...")
    pos_priority = {"NOUN": 0, "VERB": 1, "ADJ": 2, "PRON": 3, "ADV": 4}
    stem_best: dict[str, tuple[int, int]] = {}
    extra_stems: list[tuple[str, int]] = []

    for (word, upos), (lid, _gloss, gender, _lf) in lemma_map.items():
        unvoc = normalize_ur(word, keep_kasra=False)
        code = POS_TO_CODE.get(upos, 1)
        packed = (lid << 8) | code
        prio = pos_priority.get(upos, 9)
        prev = stem_best.get(unvoc)
        if prev is None or prio < prev[0]:
            stem_best[unvoc] = (prio, packed)

        # Index Urdu verb stems (strip infinitive -نا)
        if upos == "VERB" and unvoc.endswith("نا") and len(unvoc) > 3:
            vstem = unvoc[:-2]
            extra_stems.append(("V:" + vstem, (lid << 8) | POS_TO_CODE["VERB_STEM"]))
        # Index masculine -ا noun stems (e.g. لڑکا -> لڑک)
        if upos == "NOUN" and unvoc.endswith("ا") and len(unvoc) > 2 and gender != "FEM":
            nstem = unvoc[:-1]
            extra_stems.append(("NM:" + nstem, (lid << 8) | POS_TO_CODE["NOUN_MASC_A_STEM"]))

    stem_entries = [(stem, packed) for stem, (_p, packed) in stem_best.items()] + extra_stems
    n_stems = compile_fst_map(stem_entries, pack_dir / "stems.fst")
    print(f"[ur] stems.fst compiled ({n_stems} keys).")

    conn.close()

    write_pack_license_and_manifest(
        pack_dir,
        lang="ur",
        pack_version=PACK_VERSION,
        datasets=ds_list,
        built_at=built_at,
    )
    total_mb = sum(p.stat().st_size for p in pack_dir.rglob("*") if p.is_file()) / (1024 * 1024)
    print(f"[ur] Pack ready at {pack_dir} ({total_mb:.2f} MB)")
    return pack_dir
