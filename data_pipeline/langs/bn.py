"""Bengali (bn) offline pack builder.

Ingests ONLY open-source datasets per SPEC.md §9.1 and AGENTS.md §3:
- Kaikki.org Bengali Wiktionary (CC BY-SA 4.0 / GFDL)
- UniMorph ben (CC BY-SA 3.0)
- Apertium apertium-ben monodix (GPL-3.0)

Outputs packs/bn.pack/ (< 40 MB).

Bengali linguistic features:
- Bengali script (U+0980..U+09FF) with conjunct consonant handling
- Classifier system (জন, টা, গুলো, etc.)
- Compound verbs (খেয়ে ফেলা, পড়ে যাওয়া, etc.)
- Progressive, perfect, and habitual aspect marking
- Honorific levels in verbs and pronouns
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
    infer_upos_from_unimorph,
    map_wiktionary_pos,
    normalize_unimorph_tags,
)

PACK_VERSION = "0.1.0"

BN_DATASETS = [
    DatasetSpec(
        id="kaikki-bn",
        name="Kaikki.org Bengali Wiktionary (wiktextract)",
        lang="bn",
        url="https://kaikki.org/dictionary/Bengali/kaikki.org-dictionary-Bengali.jsonl.gz",
        filename="kaikki.org-dictionary-Bengali.jsonl.gz",
        license="CC BY-SA 4.0 / GFDL",
        attribution="Wiktionary contributors via Kaikki.org (Tatu Ylonen, wiktextract)",
        pinned_ref="kaikki.org-rolling-2026",
    ),
    DatasetSpec(
        id="unimorph-ben",
        name="UniMorph Bengali (ben)",
        lang="bn",
        url="https://raw.githubusercontent.com/unimorph/ben/55a44fa60e9b7a3a5ff7acbed66b07571ceefa79/ben",
        filename="unimorph_ben.tsv",
        license="CC BY-SA 3.0",
        attribution="UniMorph Project (unimorph/ben)",
        pinned_ref="55a44fa60e9b7a3a5ff7acbed66b07571ceefa79",
    ),
    DatasetSpec(
        id="apertium-ben",
        name="Apertium Bengali Monodix (apertium-ben)",
        lang="bn",
        url="https://raw.githubusercontent.com/apertium/apertium-ben/e982b8d2b1beef05311b80ef695834cbc78c8230/apertium-ben.ben.dix",
        filename="apertium-ben.ben.dix",
        license="GPL-3.0",
        attribution="Apertium Project (apertium/apertium-ben)",
        pinned_ref="e982b8d2b1beef05311b80ef695834cbc78c8230",
    ),
]

# Bengali script range: U+0980..U+09FF
# Strip diacritics (hasant/virama U+09CD, nukta U+09BC, etc.) for normalization
DIACRITICS_RE = re.compile(r"[\u09BC\u09CD\u09E0\u09E1\u09F2-\u09F9]")
BN_WORD_RE = re.compile(r"^[\u0980-\u09FF]+$")

# Common Bengali classifiers (measure words)
CLASSIFIERS = {
    "টা": "CLF.SG (general)",  # -ṭa (singular, general)
    "টি": "CLF.SG (small)",  # -ṭi (singular, small/affectionate)
    "গুলো": "CLF.PL (general)",  # -gulo (plural, general)
    "গুলি": "CLF.PL (small)",  # -guli (plural, small/formal)
    "জন": "CLF.HUM",  # -jon (human classifier)
    "বার": "CLF.TIMES",  # -bar (times/occasions)
    "খানা": "CLF.OBJ",  # -khana (objects)
    "খানি": "CLF.OBJ.DIM",  # -khani (objects, diminutive)
    "জনকে": "CLF.HUM.OBJ",  # -jonke (human object)
}

# Light verbs / compound verb auxiliaries
LIGHT_VERBS = {
    "ফেলা",  # phela (throw away, completive)
    "যাওয়া",  # jaowa (go, inceptive/completive)
    "দেওয়া",  # deowa (give, benefactive)
    "নেওয়া",  # neowa (take, self-benefactive)
    "পড়া",  # pora (fall, involuntary)
    "ওঠা",  # otha (rise, sudden action)
    "বসা",  # bosha (sit, inceptive)
    "চলা",  # chola (walk, continuous)
    "আসা",  # asha (come, inceptive)
    "করা",  # kora (do, generic)
    "হওয়া",  # howa (become, passive)
    "লাগা",  # laga (attach, inceptive)
    "পাওয়া",  # paowa (get, ability)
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
    # Special stem codes for Bengali verb stems
    "VERB_ROOT": 101,
    "NOUN_CLF": 102,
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


def normalize_bn(text: str) -> str:
    """Normalize Bengali text by stripping diacritics and standardizing forms."""
    text = DIACRITICS_RE.sub("", text)
    # Normalize common variants
    return (
        text.replace("\u0986", "\u0985")  # আ -> অ (optional, for relaxed matching)
        .replace("\u0987", "\u0985")  # ই -> অ
        .replace("\u0988", "\u0985")  # ঈ -> অ
        .replace("\u0989", "\u0985")  # উ -> অ
        .replace("\u098A", "\u0985")  # ঊ -> অ
        .replace("\u098B", "\u0985")  # ঋ -> অ
        .strip()
    )


def strip_hasant(text: str) -> str:
    """Strip hasant/virama (U+09CD) to handle conjunct consonants."""
    return text.replace("\u09CD", "")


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


def _default_tags_for_pos(upos: str) -> list[str]:
    if upos == "NOUN":
        return ["N", "SG"]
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


def _segment_bn_classifier(surface: str, lemma: str, gloss: str) -> list[dict[str, str]]:
    """Segment Bengali classifier constructions."""
    for clf, clf_gloss in CLASSIFIERS.items():
        if surface.endswith(clf):
            stem = surface[: -len(clf)]
            if len(stem) >= 2:
                return [
                    {"type": "Stem", "surface": stem, "gloss": gloss.split(",")[0].strip()[:32] or lemma},
                    {"type": "Suffix", "surface": clf, "gloss": clf_gloss},
                ]
    return [{"type": "Stem", "surface": surface, "gloss": gloss.split(",")[0].strip()[:32] or lemma}]


def _segment_bn_verb(surface: str, lemma: str, gloss: str, tags: list[str]) -> list[dict[str, str]]:
    """Segment Bengali verb forms with aspect markers."""
    tag_set = set(tags)
    short_gloss = gloss.split(",")[0].strip()[:32] or lemma

    # Progressive: -ছি, -ছ, -ছে, -চ্ছ (chi, chho, chhe, chchho)
    for suf, tag_gloss in [
        ("চ্ছি", "1SG.PROG"),
        ("ছি", "1SG.PROG"),
        ("চ্ছ", "2SG.PROG"),
        ("ছ", "2SG.PROG"),
        ("চ্ছে", "3SG.PROG"),
        ("ছে", "3SG.PROG"),
        ("চ্ছিলাম", "1SG.PST.PROG"),
        ("ছিলাম", "1SG.PST.PROG"),
        ("চ্ছিলে", "2SG.PST.PROG"),
        ("ছিলে", "2SG.PST.PROG"),
        ("চ্ছিল", "3SG.PST.PROG"),
        ("ছিল", "3SG.PST.PROG"),
    ]:
        if surface.endswith(suf) and len(surface) > len(suf):
            stem = surface[: -len(suf)]
            return [
                {"type": "Stem", "surface": stem, "gloss": short_gloss},
                {"type": "Suffix", "surface": suf, "gloss": tag_gloss},
            ]

    # Perfect: -েছি, -েছ, -েছে (echi, echo, eche)
    for suf, tag_gloss in [
        ("েছি", "1SG.PR"),
        ("েছ", "2SG.PR"),
        ("েছে", "3SG.PR"),
        ("েছিলাম", "1SG.PST.PR"),
        ("েছিলে", "2SG.PST.PR"),
        ("েছিল", "3SG.PST.PR"),
    ]:
        if surface.endswith(suf) and len(surface) > len(suf):
            stem = surface[: -len(suf)]
            return [
                {"type": "Stem", "surface": stem, "gloss": short_gloss},
                {"type": "Suffix", "surface": suf, "gloss": tag_gloss},
            ]

    # Future: -ব, -বে, -বো (bo, be, bo)
    for suf, tag_gloss in [
        ("ব", "1SG.FUT"),
        ("বে", "3SG.FUT"),
        ("বো", "1PL.FUT"),
        ("বি", "2SG.FUT"),
        ("বেন", "HON.FUT"),
    ]:
        if surface.endswith(suf) and len(surface) > len(suf):
            stem = surface[: -len(suf)]
            return [
                {"type": "Stem", "surface": stem, "gloss": short_gloss},
                {"type": "Suffix", "surface": suf, "gloss": tag_gloss},
            ]

    # Habitual: -ি, - (i, zero)
    if surface.endswith("ি") and len(surface) > 1:
        stem = surface[:-1]
        return [
            {"type": "Stem", "surface": stem, "gloss": short_gloss},
            {"type": "Suffix", "surface": "ি", "gloss": "HAB"},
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


def _map_apertium_bn_tags(syms: list[str]) -> tuple[str, list[str]]:
    """Map Apertium ben <s n="..."/> symbols to (UPOS, UniMorph tags)."""
    if not syms:
        return "NOUN", []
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
        return "", []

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
    for s in syms[1:]:
        if s == "sg":
            tags.append("SG")
        elif s == "pl":
            tags.append("PL")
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
        elif s == "prog":
            tags.append("PROG")
        elif s == "perf":
            tags.append("PRF")
        elif s == "hab":
            tags.append("HAB")
        elif s == "hon":
            tags.append("HON")
        elif s == "f":
            tags.append("FEM")
        elif s == "m":
            tags.append("MASC")
        elif s == "inf":
            tags.append("NFIN")
        elif s == "imp":
            tags.append("IMP")
        elif s == "cond":
            tags.append("COND")
    return upos, normalize_unimorph_tags(tags)


def _parse_apertium_bn(
    path: Path,
) -> tuple[list[tuple[str, str]], list[tuple[str, str, str, list[str]]]]:
    """Parse apertium-ben.ben.dix -> (lemmas, expanded_forms)."""
    lemmas: list[tuple[str, str]] = []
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

            norm_lm = normalize_bn(lm)
            if not norm_lm or " " in norm_lm or not BN_WORD_RE.match(norm_lm):
                continue

            for l_suf, _r_suf, syms in pardefs[par_n]:
                upos, tags = _map_apertium_bn_tags(syms)
                if not upos or upos not in ALLOWED_POS:
                    continue
                if (norm_lm, upos) not in seen_lemmas:
                    seen_lemmas.add((norm_lm, upos))
                    lemmas.append((norm_lm, upos))

                surf = normalize_bn(stem_l + l_suf)
                if surf and " " not in surf and BN_WORD_RE.match(surf):
                    forms.append((surf, norm_lm, upos, tags))

    return lemmas, forms


def build_bn_pack(packs_root: Path, cache_dir: Path | None = None) -> Path:
    """Download datasets and compile packs/bn.pack/ (< 40 MB)."""
    pack_dir = packs_root / "bn.pack"
    pack_dir.mkdir(parents=True, exist_ok=True)
    built_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    downloaded: dict[str, DownloadedDataset] = {}
    for spec in BN_DATASETS:
        downloaded[spec.id] = download_dataset(spec, cache_dir=cache_dir)

    db_path = pack_dir / "lexicon.db"
    conn = init_db(db_path)

    # Keyed by (lemma_norm, upos) -> (lemma_id, gloss, log_freq)
    lemma_map: dict[tuple[str, str], tuple[int, str, float]] = {}
    lemma_by_word: dict[str, list[tuple[int, str, str]]] = {}
    lemma_batch: list[tuple[int, str, str, str, str, None, None, float]] = []
    mwe_rows: list[tuple[str, str, str, str, str]] = []
    seen_mwe: set[tuple[str, str]] = set()
    next_lemma_id = 1

    def register_lemma(word: str, upos: str, gloss: str, log_freq: float = -7.0) -> int:
        nonlocal next_lemma_id
        key = (word, upos)
        if key in lemma_map:
            return lemma_map[key][0]
        lid = next_lemma_id
        next_lemma_id += 1
        unvoc = strip_hasant(word)
        lemma_map[key] = (lid, gloss, log_freq)
        lemma_by_word.setdefault(unvoc, []).append((lid, upos, gloss))
        lemma_batch.append((lid, word, unvoc, upos, gloss, None, None, log_freq))
        return lid

    # 1. Stream Kaikki Bengali Wiktionary
    print("[bn] Streaming Kaikki Bengali Wiktionary ...")
    with gzip.open(downloaded["kaikki-bn"].path, "rt", encoding="utf-8") as f:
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
            word = normalize_bn(raw_word)
            if not word or not BN_WORD_RE.match(word):
                continue

            upos = map_wiktionary_pos(entry.get("pos") or "")
            if upos not in ALLOWED_POS:
                continue
            if _is_form_of_only(entry):
                continue
            gloss = _extract_gloss(entry)
            if not gloss:
                continue

            # Capture 2-word compound verbs (e.g. খেয়ে ফেলা, পড়ে যাওয়া)
            if " " in word:
                parts = word.split()
                if len(parts) == 2 and parts[1] in LIGHT_VERBS and BN_WORD_RE.match(parts[0]):
                    mk = (strip_hasant(parts[0]), parts[1])
                    if mk not in seen_mwe:
                        seen_mwe.add(mk)
                        mwe_rows.append((mk[0], parts[1], f"{parts[0]} {parts[1]}", gloss, "VERB"))
                continue

            n_senses = len(entry.get("senses") or [])
            log_freq = round(-7.0 + min(3.5, math.log1p(n_senses)), 3)
            register_lemma(word, upos, gloss, log_freq=log_freq)

    print(f"[bn] Kaikki yielded {len(lemma_batch)} lemmas and {len(mwe_rows)} compound verbs.")

    # 2. Parse Apertium apertium-ben.ben.dix
    print("[bn] Parsing Apertium apertium-ben.ben.dix ...")
    ap_lemmas, ap_forms = _parse_apertium_bn(downloaded["apertium-ben"].path)
    for lm, upos in ap_lemmas:
        if (lm, upos) not in lemma_map:
            register_lemma(lm, upos, lm, log_freq=-7.5)
    print(f"[bn] Apertium yielded {len(ap_lemmas)} lemmas and {len(ap_forms)} expanded forms.")

    # 3. Parse UniMorph ben
    print("[bn] Reading UniMorph ben ...")
    um_forms_raw: list[tuple[str, str, str, list[str]]] = []
    with downloaded["unimorph-ben"].path.open("r", encoding="utf-8") as f:
        for raw in f:
            line = raw.strip()
            if not line or "\t" not in line:
                continue
            parts = line.split("\t")
            if len(parts) < 3:
                continue
            lemma = normalize_bn(parts[0])
            surface = normalize_bn(parts[1])
            if not lemma or not surface or " " in surface or not BN_WORD_RE.match(surface):
                continue
            tags = normalize_unimorph_tags(parts[2])
            if not tags:
                continue
            upos = infer_upos_from_unimorph(tags)
            if upos not in ALLOWED_POS:
                continue
            if (lemma, upos) not in lemma_map and lemma not in lemma_by_word:
                register_lemma(lemma, upos, lemma, log_freq=-7.2)
            um_forms_raw.append((surface, lemma, upos, tags))
    print(f"[bn] UniMorph ben yielded {len(um_forms_raw)} single-word forms.")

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
        morphs: list[dict[str, str]] = []
        if upos == "VERB":
            morphs = _segment_bn_verb(surface, lemma_str, gloss, tags)
        elif upos == "NOUN":
            morphs = _segment_bn_classifier(surface, lemma_str, gloss)
        if len(morphs) <= 1:
            morphs = [{"type": "Stem", "surface": surface, "gloss": gloss.split(",")[0].strip()[:32] or lemma_str}]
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
        lid: (word, upos, gloss)
        for (word, upos), (lid, gloss, _lf) in lemma_map.items()
    }

    # Citation forms
    for (word, upos), (lid, gloss, _lf) in lemma_map.items():
        tags = _default_tags_for_pos(upos)
        add_form(normalize_bn(word), lid, word, upos, gloss, tags, 0.35)

    # UniMorph forms
    for surf, lemma, upos, tags in um_forms_raw:
        info = lemma_map.get((lemma, upos))
        if info is not None:
            lid, gloss, _lf = info
            add_form(surf, lid, lemma, upos, gloss, tags, 0.55)
        else:
            cands = lemma_by_word.get(lemma)
            if cands:
                lid, actual_upos, gloss = cands[0]
                add_form(surf, lid, lemma, actual_upos, gloss, tags, 0.50)

    # Apertium forms
    for surf, lemma, upos, tags in ap_forms:
        info = lemma_map.get((lemma, upos))
        if info is not None:
            lid, gloss, _lf = info
            add_form(surf, lid, lemma, upos, gloss, tags, 0.45)

    form_batch = [
        (surface, lid, tags_str, morph_json, prior)
        for (surface, lid, tags_str), (morph_json, prior) in best_form.items()
    ]
    print(f"[bn] Inserting {len(form_batch)} morph_forms ...")
    conn.executemany(
        "INSERT INTO morph_forms (surface_norm, lemma_id, unimorph_tags, morphemes_json, score_prior) "
        "VALUES (?, ?, ?, ?, ?)",
        form_batch,
    )

    # Insert compound verb MWEs
    if mwe_rows:
        conn.executemany(
            "INSERT INTO mwe_patterns (head_norm, partner_lemma, combined_lemma, gloss, pos) "
            "VALUES (?, ?, ?, ?, ?)",
            mwe_rows,
        )

    ds_list = list(downloaded.values())
    write_pack_meta(
        conn,
        lang="bn",
        pack_version=PACK_VERSION,
        datasets=[ds.to_manifest_dict() for ds in ds_list],
        licenses_summary=summarize_licenses(ds_list),
        built_at=built_at,
    )
    finalize_db(conn)

    # 5. Compile surface.fst
    print("[bn] Compiling surface.fst ...")
    surface_rows = conn.execute(
        "SELECT surface_norm, MIN(id) FROM morph_forms GROUP BY surface_norm"
    ).fetchall()
    n_surf = compile_fst_map(surface_rows, pack_dir / "surface.fst")
    print(f"[bn] surface.fst compiled ({n_surf} keys).")

    # 6. Compile stems.fst
    print("[bn] Compiling stems.fst ...")
    pos_priority = {"NOUN": 0, "VERB": 1, "ADJ": 2, "PRON": 3, "ADV": 4}
    stem_best: dict[str, tuple[int, int]] = {}
    extra_stems: list[tuple[str, int]] = []

    for (word, upos), (lid, _gloss, _lf) in lemma_map.items():
        code = POS_TO_CODE.get(upos, 1)
        packed = (lid << 8) | code
        prio = pos_priority.get(upos, 9)
        unvoc = strip_hasant(word)
        prev = stem_best.get(unvoc)
        if prev is None or prio < prev[0]:
            stem_best[unvoc] = (prio, packed)

        # Index Bengali verb roots (strip infinitive -া)
        if upos == "VERB" and unvoc.endswith("া") and len(unvoc) > 2:
            vroot = unvoc[:-1]
            extra_stems.append(("V:" + vroot, (lid << 8) | POS_TO_CODE["VERB_ROOT"]))

    stem_entries = [(stem, packed) for stem, (_p, packed) in stem_best.items()] + extra_stems
    n_stems = compile_fst_map(stem_entries, pack_dir / "stems.fst")
    print(f"[bn] stems.fst compiled ({n_stems} keys).")

    conn.close()

    write_pack_license_and_manifest(
        pack_dir,
        lang="bn",
        pack_version=PACK_VERSION,
        datasets=ds_list,
        built_at=built_at,
    )
    total_mb = sum(p.stat().st_size for p in pack_dir.rglob("*") if p.is_file()) / (1024 * 1024)
    print(f"[bn] Pack ready at {pack_dir} ({total_mb:.2f} MB)")
    return pack_dir
