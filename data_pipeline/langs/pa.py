"""Punjabi (pa) offline pack builder.

Ingests ONLY open-source datasets per SPEC.md §9.1 (strictly excluding proprietary datasets):
- Kaikki.org Punjabi Wiktionary (CC BY-SA 4.0 / GFDL) - Gurmukhi & Shahmukhi

Outputs packs/pa.pack/ (< 40 MB).

Punjabi linguistic features:
- Gurmukhi script (U+0A00..U+0A7F) - primary script in India
- Shahmukhi script (Perso-Arabic) - used in Pakistan
- Tonal system (high, mid, low) - unique among Indo-Aryan languages
- Causative suffixes (ਆ, ਵਾ) - productive derivational morphology
- Ergative-absolutive alignment in past tense
- Gender (masc/fem), number (sg/pl), case (direct/oblique/vocative)
"""

from __future__ import annotations

import gzip
import json
import math
import re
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
)

PACK_VERSION = "0.1.0"

PA_DATASETS = [
    DatasetSpec(
        id="kaikki-pa",
        name="Kaikki.org Punjabi Wiktionary (wiktextract)",
        lang="pa",
        url="https://kaikki.org/dictionary/Punjabi/kaikki.org-dictionary-Punjabi.jsonl.gz",
        filename="kaikki.org-dictionary-Punjabi.jsonl.gz",
        license="CC BY-SA 4.0 / GFDL",
        attribution="Wiktionary contributors via Kaikki.org (Tatu Ylonen, wiktextract)",
        pinned_ref="kaikki.org-rolling-2026",
    ),
]

# Gurmukhi Unicode block: U+0A00..U+0A7F
# Shahmukhi uses Arabic/Perso-Arabic block
GURMUKHI_WORD_RE = re.compile(r"^[\u0A00-\u0A7F]+$")
ARABIC_WORD_RE = re.compile(r"^[\u0600-\u06FF\u200C]+$")

# Punjabi tonal markings (used in linguistic analysis)
# High tone (ੁੱ), Mid tone (ੁ), Low tone (ੂ)
# These are represented via consonant aspiration in Gurmukhi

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

# Common Punjabi postpositions (for context analysis)
POSTPOSITIONS = {
    "ਨੇ",  # ergative
    "ਨੂੰ",  # dative/accusative
    "ਤੋਂ",  # ablative
    "ਵਿੱਚ",  # locative
    "ਉੱਤੇ",  # locative
    "ਨਾਲ",  # comitative
    "ਲਈ",  # benefactive
    "ਬਾਰੇ",  # about
    "ਵਾਂਗ",  # like
    "ਬਿਨਾਂ",  # without
}

# Punjabi causative suffixes
CAUSATIVE_SUFFIXES = {
    "ਆ",  # -ā (first causative)
    "ਵਾ",  # -vā (second causative)
    "ਆਉ",  # -āu
    "ਵਾਉ",  # -vāu
}


def normalize_gurmukhi(text: str) -> str:
    """Normalize Gurmukhi text (strip diacritics except tone markers)."""
    # Strip vowel signs except those that mark tone
    out = []
    for ch in text:
        # Keep base consonants and vowels, strip redundant diacritics
        if '\u0A00' <= ch <= '\u0A7F':
            # Strip gemination mark (ੱ) when not part of tone
            if ch == '\u0A71':  # adak bindi
                continue
            out.append(ch)
    return "".join(out)


def normalize_shahmukhi(text: str) -> str:
    """Normalize Shahmukhi (Perso-Arabic) text to standard Urdu/Persian forms."""
    out = []
    for ch in text:
        # Map Arabic presentation forms to standard
        if ch == '\u0643':  # Arabic kaf
            out.append('\u06A9')  # Urdu kaf
        elif ch == '\u064A' or ch == '\u0649':
            out.append('\u06CC')  # Urdu ye
        elif ch == '\u0647':
            out.append('\u06C1')  # Urdu he
        else:
            out.append(ch)
    return "".join(out)


def normalize_pa(text: str) -> str:
    """Normalize Punjabi text (auto-detect script)."""
    # Detect script
    gurmukhi_count = sum(1 for ch in text if '\u0A00' <= ch <= '\u0A7F')
    arabic_count = sum(1 for ch in text if '\u0600' <= ch <= '\u06FF')
    
    if gurmukhi_count >= arabic_count:
        return normalize_gurmukhi(text)
    else:
        return normalize_shahmukhi(text)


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


def _extract_gender(entry: dict) -> str | None:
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


def _segment_pa_inflection(
    surface: str, lemma: str, upos: str, gloss: str, tags: list[str]
) -> list[dict[str, str]]:
    """Pre-segment regular Punjabi inflected forms."""
    short_gloss = gloss.split(",")[0].split(";")[0].strip()[:32] or lemma
    tag_set = set(tags)

    # Noun inflections
    if upos == "NOUN":
        # Oblique plural -ਾਂ (āṁ)
        if "PL" in tag_set and "OBL" in tag_set and surface.endswith("ਾਂ"):
            return [
                {"type": "Stem", "surface": surface[:-2], "gloss": short_gloss},
                {"type": "Suffix", "surface": "ਾਂ", "gloss": "PL.OBL"},
            ]
        # Direct plural -ਏ (e) for masculine
        if "PL" in tag_set and "NOM" in tag_set and surface.endswith("ੇ"):
            return [
                {"type": "Stem", "surface": surface[:-1], "gloss": short_gloss},
                {"type": "Suffix", "surface": "ੇ", "gloss": "MASC.PL.NOM"},
            ]
        # Feminine plural -ਾਂ (āṁ)
        if "PL" in tag_set and "FEM" in tag_set and surface.endswith("ਾਂ"):
            return [
                {"type": "Stem", "surface": surface[:-2], "gloss": short_gloss},
                {"type": "Suffix", "surface": "ਾਂ", "gloss": "FEM.PL"},
            ]

    # Verb inflections
    if upos == "VERB":
        # Imperfective participle -ਦਾ (dā)
        if "IPFV" in tag_set and surface.endswith("ਦਾ"):
            return [
                {"type": "Stem", "surface": surface[:-2], "gloss": short_gloss},
                {"type": "Suffix", "surface": "ਦਾ", "gloss": "IPFV.MASC.SG"},
            ]
        # Past tense -ਿਆ (iā)
        if "PST" in tag_set and surface.endswith("ਿਆ"):
            return [
                {"type": "Stem", "surface": surface[:-2], "gloss": short_gloss},
                {"type": "Suffix", "surface": "ਿਆ", "gloss": "PST.MASC.SG"},
            ]

    return [{"type": "Stem", "surface": surface, "gloss": short_gloss}]


def build_pa_pack(packs_root: Path, cache_dir: Path | None = None) -> Path:
    """Download datasets and compile packs/pa.pack/ (< 40 MB)."""
    pack_dir = packs_root / "pa.pack"
    pack_dir.mkdir(parents=True, exist_ok=True)
    built_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    downloaded: dict[str, DownloadedDataset] = {}
    for spec in PA_DATASETS:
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
        unvoc = normalize_pa(word)
        lemma_map[key] = (lid, gloss, gender, log_freq)
        lemma_by_word.setdefault(unvoc, []).append((lid, upos, gloss, gender))
        lemma_batch.append((lid, word, unvoc, upos, gloss, None, None, log_freq))
        return lid

    # 1. Stream Kaikki Punjabi Wiktionary
    print("[pa] Streaming Kaikki Punjabi Wiktionary ...")
    with gzip.open(downloaded["kaikki-pa"].path, "rt", encoding="utf-8") as f:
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
            word = normalize_pa(raw_word)
            if not word:
                continue

            upos = map_wiktionary_pos(entry.get("pos") or "")
            if upos not in ALLOWED_POS:
                continue
            if _is_form_of_only(entry):
                continue
            gloss = _extract_gloss(entry)
            if not gloss:
                continue
            gender = _extract_gender(entry)
            n_senses = len(entry.get("senses") or [])
            log_freq = round(-7.0 + min(3.5, math.log1p(n_senses)), 3)

            lid = register_lemma(word, upos, gloss, gender=gender, log_freq=log_freq)

            # Extract inflected forms from Kaikki forms list
            for fobj in entry.get("forms") or []:
                f_raw = (fobj.get("form") or "").strip()
                if not f_raw or " " in f_raw:
                    continue
                f_norm = normalize_pa(f_raw)
                if not f_norm:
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
                    um = ["V"]
                    if "past" in ftags:
                        um.append("PST")
                    elif "present" in ftags:
                        um.append("PRS")
                    if "participle" in ftags:
                        um.append("V.PTCP")
                    if "habitual" in ftags:
                        um.append("IPFV")
                    if "causative" in ftags:
                        um.append("CAUS")
                    if len(um) >= 2:
                        kaikki_forms.append((f_norm, lid, um, 0.50))

    print(f"[pa] Kaikki yielded {len(lemma_batch)} lemmas and {len(kaikki_forms)} inflected forms.")

    # 2. Citation forms and inflected forms (Kaikki)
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
        morphs = _segment_pa_inflection(surface, lemma_str, upos, gloss, tags)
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
        add_form(normalize_pa(word), lid, word, upos, gloss, tags, 0.35)

    # Kaikki inflected forms
    for surf, lid, tags, prior in kaikki_forms:
        word, upos, gloss, _g = lid_to_info[lid]
        add_form(surf, lid, word, upos, gloss, tags, prior)

    form_batch = [
        (surface, lid, tags_str, morph_json, prior)
        for (surface, lid, tags_str), (morph_json, prior) in best_form.items()
    ]
    print(f"[pa] Inserting {len(form_batch)} morph_forms ...")
    conn.executemany(
        "INSERT INTO morph_forms (surface_norm, lemma_id, unimorph_tags, morphemes_json, score_prior) "
        "VALUES (?, ?, ?, ?, ?)",
        form_batch,
    )

    ds_list = list(downloaded.values())
    write_pack_meta(
        conn,
        lang="pa",
        pack_version=PACK_VERSION,
        datasets=[ds.to_manifest_dict() for ds in ds_list],
        licenses_summary=summarize_licenses(ds_list),
        built_at=built_at,
    )
    finalize_db(conn)

    # 5. Compile surface.fst
    print("[pa] Compiling surface.fst ...")
    surface_rows = conn.execute(
        "SELECT surface_norm, MIN(id) FROM morph_forms GROUP BY surface_norm"
    ).fetchall()
    n_surf = compile_fst_map(surface_rows, pack_dir / "surface.fst")
    print(f"[pa] surface.fst compiled ({n_surf} keys).")

    # 6. Compile stems.fst
    print("[pa] Compiling stems.fst ...")
    pos_priority = {"NOUN": 0, "VERB": 1, "ADJ": 2, "PRON": 3, "ADV": 4}
    stem_best: dict[str, tuple[int, int]] = {}
    extra_stems: list[tuple[str, int]] = []

    for (word, upos), (lid, _gloss, gender, _lf) in lemma_map.items():
        unvoc = normalize_pa(word)
        code = POS_TO_CODE.get(upos, 1)
        packed = (lid << 8) | code
        prio = pos_priority.get(upos, 9)
        prev = stem_best.get(unvoc)
        if prev is None or prio < prev[0]:
            stem_best[unvoc] = (prio, packed)

        # Index Punjabi verb stems (strip infinitive -ਣਾ / -نا)
        if upos == "VERB":
            if unvoc.endswith("ਣਾ"):  # Gurmukhi infinitive
                vstem = unvoc[:-2]
                extra_stems.append(("V:" + vstem, (lid << 8) | POS_TO_CODE["VERB_STEM"]))
            elif unvoc.endswith("نا"):  # Shahmukhi infinitive
                vstem = unvoc[:-2]
                extra_stems.append(("V:" + vstem, (lid << 8) | POS_TO_CODE["VERB_STEM"]))
        # Index masculine -ਾ noun stems
        if upos == "NOUN" and unvoc.endswith("ਾ") and len(unvoc) > 2 and gender != "FEM":
            nstem = unvoc[:-1]
            extra_stems.append(("NM:" + nstem, (lid << 8) | POS_TO_CODE["NOUN_MASC_A_STEM"]))
        # Index feminine -ੀ noun stems
        if upos == "NOUN" and unvoc.endswith("ੀ") and len(unvoc) > 2 and gender == "FEM":
            nstem = unvoc[:-1]
            extra_stems.append(("NF:" + nstem, (lid << 8) | POS_TO_CODE["NOUN_FEM_I_STEM"]))

    stem_entries = [(stem, packed) for stem, (_p, packed) in stem_best.items()] + extra_stems
    n_stems = compile_fst_map(stem_entries, pack_dir / "stems.fst")
    print(f"[pa] stems.fst compiled ({n_stems} keys).")

    conn.close()

    write_pack_license_and_manifest(
        pack_dir,
        lang="pa",
        pack_version=PACK_VERSION,
        datasets=ds_list,
        built_at=built_at,
    )
    total_mb = sum(p.stat().st_size for p in pack_dir.rglob("*") if p.is_file()) / (1024 * 1024)
    print(f"[pa] Pack ready at {pack_dir} ({total_mb:.2f} MB)")
    return pack_dir
