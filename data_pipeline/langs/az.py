"""Azerbaijani (az) offline pack builder.

Ingests:
- Kaikki.org Azerbaijani Wiktionary (CC BY-SA 4.0 / GFDL)
- UniMorph aze (CC BY-SA 3.0)

Supports both Latin (official) and Cyrillic scripts.
Outputs packs/az.pack/ (< 40 MB).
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
    normalize_unimorph_tags,
    map_wiktionary_pos,
)

PACK_VERSION = "0.1.0"

AZ_DATASETS = [
    DatasetSpec(
        id="kaikki-az",
        name="Kaikki.org Azerbaijani Wiktionary (wiktextract)",
        lang="az",
        url="https://kaikki.org/dictionary/Azerbaijani/kaikki.org-dictionary-Azerbaijani.jsonl.gz",
        filename="kaikki.org-dictionary-Azerbaijani.jsonl.gz",
        license="CC BY-SA 4.0 / GFDL",
        attribution="Wiktionary contributors via Kaikki.org (Tatu Ylonen, wiktextract)",
        pinned_ref="kaikki.org-rolling-2026",
    ),
    DatasetSpec(
        id="unimorph-aze",
        name="UniMorph Azerbaijani (aze)",
        lang="az",
        url="https://raw.githubusercontent.com/unimorph/aze/fd9fa8f004be414c1a837bf0845697cc94f553a1/aze",
        filename="unimorph_aze.tsv",
        license="CC BY-SA 3.0",
        attribution="UniMorph Project (unimorph/aze)",
        pinned_ref="fd9fa8f004be414c1a837bf0845697cc94f553a1",
    ),
]

# Azerbaijani Latin script characters (official alphabet)
VALID_AZ_LATIN_RE = re.compile(r"^[A-Za-zƏəĞğİıÖöŞşÜüÇç'-]+$")

# Azerbaijani Cyrillic script characters
VALID_AZ_CYRILLIC_RE = re.compile(r"^[А-Яа-яЁёӘәҒғӨөҮүЧчЖжҺһ'-]+$")

# Vowel harmony groups
FRONT_VOWELS = {"e", "ə", "i", "ö", "ü"}
BACK_VOWELS = {"a", "ı", "o", "u"}

# Azerbaijani case suffixes (with vowel harmony variants)
CASE_SUFFIXES = {
    "nominative": [],  # zero-marked
    "accusative": ["-nı", "-ni", "-nu", "-nü", "-ı", "-i", "-u", "-ü"],
    "genitive": ["-nıŋ", "-niŋ", "-nuŋ", "-nüŋ", "-ın", "-in", "-un", "-ün"],
    "dative": ["-a", "-ə"],
    "locative": ["-da", "-də"],
    "ablative": ["-dan", "-dən"],
}

# Possessive suffixes (1st, 2nd, 3rd person singular/plural)
POSSESSIVE_SUFFIXES = {
    "1sg": ["-m", "-ım", "-im", "-um", "-üm"],
    "2sg": ["-n", "-ın", "-in", "-un", "-ün"],
    "3sg": ["-sı", "-si", "-su", "-sü", "-ı", "-i", "-u", "-ü"],
    "1pl": ["-mız", "-miz", "-muz", "-müz", "-ımız", "-imiz", "-imum", "-ümüz"],
    "2pl": ["-nız", "-niz", "-nuz", "-nüz", "-ınız", "-iniz", "-unuz", "-ünüz"],
    "3pl": ["-ları", "-ləri"],
}

# Plural suffixes
PLURAL_SUFFIXES = ["-lar", "-lər"]

# Negation suffix
NEGATION_SUFFIX = ["-ma", "-mə"]

# Evidentiality marker (reported/hearsay)
EVIDENTIAL_SUFFIX = ["-mıș", "-miş", "-muş", "-müş"]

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
    "INTJ",
    "AUX",
}


def _clean_gloss(raw: str) -> str:
    """Trim a Wiktionary gloss to a concise single-line English gloss."""
    text = re.sub(r"\s+", " ", raw).strip()
    if len(text) > 85:
        cut = text[:82].rsplit(" ", 1)[0]
        text = (cut if cut else text[:82]) + "..."
    return text


def _is_form_of_only(entry: dict) -> bool:
    """Check if entry only has form-of glosses (inflected form without independent meaning)."""
    senses = entry.get("senses") or []
    if not senses:
        return True
    for s in senses:
        if not s.get("form_of") and not s.get("alt_of"):
            return False
    return True


def _extract_gloss(entry: dict) -> str:
    """Extract the primary English gloss from a Wiktionary entry."""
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


def _detect_az_script(word: str) -> str:
    """Detect whether word is in Latin or Cyrillic Azerbaijani script."""
    if VALID_AZ_LATIN_RE.match(word):
        return "Latin"
    if VALID_AZ_CYRILLIC_RE.match(word):
        return "Cyrillic"
    return "Unknown"


def _normalize_az_cyrillic_to_latin(word: str) -> str:
    """Normalize Azerbaijani Cyrillic to Latin script for unified lookup."""
    cyrillic_to_latin = {
        "А": "A", "а": "a",
        "Б": "B", "б": "b",
        "В": "V", "в": "v",
        "Г": "Q", "г": "q",  # Azerbaijani Latin uses Q for /g/
        "Ғ": "Ğ", "ғ": "ğ",
        "Д": "D", "д": "d",
        "Е": "E", "е": "e",
        "Ё": "Yo", "ё": "yo",
        "Ә": "Ə", "ә": "ə",
        "Ж": "J", "ж": "j",
        "З": "Z", "з": "z",
        "И": "İ", "и": "i",
        "Ы": "I", "ы": "ı",
        "Й": "Y", "й": "y",
        "К": "K", "к": "k",
        "Л": "L", "l": "l",
        "М": "M", "м": "m",
        "Н": "N", "н": "n",
        "О": "O", "о": "o",
        "Ө": "Ö", "ө": "ö",
        "П": "P", "п": "p",
        "Р": "R", "р": "r",
        "С": "S", "с": "s",
        "Т": "T", "т": "t",
        "У": "U", "у": "u",
        "Ү": "Ü", "ү": "ü",
        "Ф": "F", "ф": "f",
        "Х": "X", "х": "x",
        "Һ": "H", "һ": "h",
        "Ч": "Ç", "ч": "ç",
        "Ҹ": "C", "ҹ": "c",
        "Ш": "Ş", "ш": "ş",
        "Щ": "Ş", "щ": "ş",
        "Ъ": "", "ъ": "",
        "Э": "E", "э": "e",
        "Ю": "Yu", "ю": "yu",
        "Я": "Ya", "я": "ya",
    }
    result = []
    for char in word:
        result.append(cyrillic_to_latin.get(char, char))
    return "".join(result)


def _turkic_lower(text: str) -> str:
    """Lowercase text using Turkic casing rules (İ->i, I->ı)."""
    return text.replace("İ", "i").replace("I", "ı").lower()


def _get_vowel_harmony_type(word: str) -> str:
    """Determine vowel harmony type (front/back) for a word."""
    word_lower = _turkic_lower(word)
    has_front = any(v in word_lower for v in FRONT_VOWELS)
    has_back = any(v in word_lower for v in BACK_VOWELS)
    
    if has_front and not has_back:
        return "front"
    elif has_back and not has_front:
        return "back"
    else:
        # Default to back harmony for mixed or no vowels
        return "back"


def _get_appropriate_suffix(suffixes: list[str], harmony_type: str) -> str:
    """Select appropriate suffix variant based on vowel harmony."""
    if harmony_type == "front":
        # Prefer front vowel variants
        for suf in suffixes:
            if any(v in suf.lower() for v in FRONT_VOWELS):
                return suf
    # Default to first/back variant
    return suffixes[0] if suffixes else ""


def _segment_az_inflection(
    surface: str, lemma: str, upos: str, gloss: str, tags: list[str]
) -> list[dict[str, str]]:
    """Build a compact pre-segmented morpheme list for an inflected Azerbaijani form."""
    short_gloss = gloss.split(",")[0].split(";")[0].strip()[:32] or lemma
    tag_set = set(tags)
    morphemes = []
    
    surface_lower = _turkic_lower(surface)
    lemma_lower = _turkic_lower(lemma)
    
    # Detect script and normalize to Latin for analysis
    script = _detect_az_script(surface)
    if script == "Cyrillic":
        surface_norm = _normalize_az_cyrillic_to_latin(surface)
        lemma_norm = _normalize_az_cyrillic_to_latin(lemma)
    else:
        surface_norm = surface_lower
        lemma_norm = lemma_lower
    
    harmony_type = _get_vowel_harmony_type(surface_norm)
    
    # Handle plural + possession + case stacking (typical Turkic agglutination order)
    # Order: STEM + (PLURAL) + (POSSESSION) + (CASE)
    
    remaining = surface_lower
    stem_end = len(lemma_lower)

    # Stop suffix stripping when surface equals citation lemma
    if remaining == lemma_lower:
        return [{"type": "Stem", "surface": surface, "gloss": short_gloss}]
    
    # Check for case suffixes
    case_suffix = None
    for case_name, suffixes in CASE_SUFFIXES.items():
        for suf in suffixes:
            clean_suf = suf.lstrip("-")
            if clean_suf and remaining.endswith(clean_suf) and len(remaining) > len(clean_suf):
                case_suffix = (case_name, clean_suf)
                remaining = remaining[:-len(clean_suf)]
                break
        if case_suffix:
            break
    
    # Check for possessive suffixes
    poss_suffix = None
    for poss_name, suffixes in POSSESSIVE_SUFFIXES.items():
        for suf in suffixes:
            clean_suf = suf.lstrip("-")
            if clean_suf and remaining.endswith(clean_suf) and len(remaining) > len(clean_suf):
                poss_suffix = (poss_name, clean_suf)
                remaining = remaining[:-len(clean_suf)]
                break
        if poss_suffix:
            break
    
    # Check for plural suffix
    plural_suffix = None
    for suf in PLURAL_SUFFIXES:
        clean_suf = suf.lstrip("-")
        if clean_suf and remaining.endswith(clean_suf) and len(remaining) > len(clean_suf):
            plural_suffix = clean_suf
            remaining = remaining[:-len(clean_suf)]
            break
    
    # Check for negation (verbs)
    negation = None
    if upos == "VERB":
        for suf in NEGATION_SUFFIX:
            clean_suf = suf.lstrip("-")
            if clean_suf and remaining.endswith(clean_suf) and len(remaining) > len(clean_suf):
                negation = clean_suf
                remaining = remaining[:-len(clean_suf)]
                break
    
    # Build morpheme list
    # Stem
    if remaining:
        morphemes.append({
            "type": "Stem",
            "surface": remaining,
            "gloss": short_gloss,
        })
    
    # Negation (for verbs)
    if negation:
        morphemes.append({
            "type": "Suffix",
            "surface": negation,
            "gloss": "NEG",
        })
    
    # Plural
    if plural_suffix:
        morphemes.append({
            "type": "Suffix",
            "surface": plural_suffix,
            "gloss": "PL",
        })
    
    # Possession
    if poss_suffix:
        poss_name, poss_suf = poss_suffix
        poss_gloss_map = {
            "1sg": "my (PSS1S)",
            "2sg": "your (PSS2S)",
            "3sg": "his/her/its (PSS3S)",
            "1pl": "our (PSS1P)",
            "2pl": "your (PSS2P)",
            "3pl": "their (PSS3P)",
        }
        morphemes.append({
            "type": "Suffix",
            "surface": poss_suf,
            "gloss": poss_gloss_map.get(poss_name, poss_name),
        })
    
    # Case
    if case_suffix:
        case_name, case_suf = case_suffix
        case_gloss_map = {
            "accusative": "ACC",
            "genitive": "GEN",
            "dative": "DAT",
            "locative": "LOC",
            "ablative": "ABL",
            "nominative": "NOM",
        }
        morphemes.append({
            "type": "Suffix",
            "surface": case_suf,
            "gloss": case_gloss_map.get(case_name, case_name),
        })
    
    return morphemes if morphemes else [{"type": "Stem", "surface": surface, "gloss": short_gloss}]


def build_az_pack(packs_root: Path, cache_dir: Path | None = None) -> Path:
    """Download datasets and compile packs/az.pack/."""
    pack_dir = packs_root / "az.pack"
    pack_dir.mkdir(parents=True, exist_ok=True)
    built_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    downloaded: dict[str, DownloadedDataset] = {}
    for spec in AZ_DATASETS:
        downloaded[spec.id] = download_dataset(spec, cache_dir=cache_dir)

    db_path = pack_dir / "lexicon.db"
    conn = init_db(db_path)

    # 1. Stream Kaikki Azerbaijani Wiktionary -> lemmas
    print("[az] Streaming Kaikki Azerbaijani Wiktionary ...")
    lemma_map: dict[tuple[str, str], tuple[int, str, str | None]] = {}
    lemma_by_word: dict[str, list[tuple[int, str, str, str | None]]] = {}
    seen_forms: set[tuple[str, int]] = set()
    kaikki_forms: list[tuple[str, int, str, str, float]] = []

    next_lemma_id = 1
    lemma_batch: list[tuple[int, str, None, str, str, None, None, float]] = []

    with gzip.open(downloaded["kaikki-az"].path, "rt", encoding="utf-8") as gz:
        for line in gz:
            try:
                entry = json.loads(line)
            except json.JSONDecodeError:
                continue
            
            word = (entry.get("word") or "").strip()
            if not word or len(word) > 48:
                continue
            
            # Accept both Latin and Cyrillic scripts
            script = _detect_az_script(word)
            if script == "Unknown":
                continue
            
            if _is_form_of_only(entry):
                continue

            upos = map_wiktionary_pos(entry.get("pos") or "")
            if upos not in ALLOWED_POS:
                continue
            
            gloss = _extract_gloss(entry)
            if not gloss:
                continue

            key = (word, upos)
            if key in lemma_map:
                continue

            # Higher frequency proxy for shorter, more common words
            sense_count = len(entry.get("senses") or [])
            log_freq = -6.0 + min(3.5, math.log1p(sense_count)) - 0.08 * max(0, len(word) - 6)

            lid = next_lemma_id
            next_lemma_id += 1
            lemma_map[key] = (lid, gloss, None)  # No gender in Azerbaijani
            lemma_by_word.setdefault(word, []).append((lid, upos, gloss, None))
            lemma_batch.append((lid, word, None, upos, gloss, None, None, round(log_freq, 3)))

            # Record citation form in morph_forms
            base_tags = ["N"] if upos == "NOUN" else (["V", "NFIN"] if upos == "VERB" else [upos])
            tag_str = format_unimorph_tags(base_tags)
            seen_forms.add((word, lid))
            kaikki_forms.append((word, lid, tag_str, "[]", 0.2))

    conn.executemany(
        "INSERT INTO lemmas (id, lemma, lemma_unvocalized, pos, gloss, root, pattern, log_freq) "
        "VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        lemma_batch,
    )
    print(f"[az] Inserted {len(lemma_batch)} lemmas from Kaikki AZ.")

    # 2. Ingest UniMorph aze (canonical UniMorph 4.0 paradigms)
    print("[az] Ingesting UniMorph aze ...")
    best_form: dict[tuple[str, int], tuple[str, str, float, int]] = {}

    def _tag_rank(tags: list[str]) -> int:
        s = set(tags)
        score = 0
        if "PL" in s:
            score += 10
        if "POSS" in str(s):
            score += 15
        if any(c in str(s) for c in ["ACC", "GEN", "DAT", "LOC", "ABL"]):
            score += 5
        return score

    def add_form(surface: str, lid: int, tags_list: list[str], morph_json: str, prior: float) -> None:
        tags_str = format_unimorph_tags(tags_list)
        k = (surface, lid)
        rk = _tag_rank(tags_list)
        prev = best_form.get(k)
        if prev is None or rk > prev[3]:
            best_form[k] = (tags_str, morph_json, prior, rk)

    # Add Kaikki forms first
    for surface, lid, tag_str, morph_json, prior in kaikki_forms:
        add_form(surface, lid, tag_str.split(";"), morph_json, prior)

    unimorph_added = 0
    try:
        with downloaded["unimorph-aze"].path.open("r", encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if not line or "\t" not in line:
                    continue
                parts = line.split("\t")
                if len(parts) < 3:
                    continue
                lemma, form, raw_tags = parts[0].strip(), parts[1].strip(), parts[2].strip()
                if not form:
                    continue
                
                # Accept both scripts
                script = _detect_az_script(form)
                if script == "Unknown":
                    continue
                
                tags = normalize_unimorph_tags(raw_tags)
                if not tags:
                    continue
                
                target_upos = "NOUN" if "N" in tags else ("VERB" if "V" in tags else ("ADJ" if "ADJ" in tags else None))

                matched = None
                candidates = lemma_by_word.get(lemma)
                if not candidates:
                    # Try normalized form (Cyrillic -> Latin)
                    lemma_latin = _normalize_az_cyrillic_to_latin(lemma)
                    candidates = lemma_by_word.get(lemma_latin)
                
                if candidates:
                    for cand in candidates:
                        if target_upos is None or cand[1] == target_upos:
                            matched = cand
                            break
                    if matched is None:
                        matched = candidates[0]
                    
                    lid, upos, gloss, _ = matched
                    morphs = _segment_az_inflection(form, lemma, upos, gloss, tags)
                    morph_json = (
                        json.dumps(morphs, ensure_ascii=False, separators=(",", ":"))
                        if len(morphs) > 1
                        else "[]"
                    )
                    add_form(form, lid, tags, morph_json, 0.4)
                    unimorph_added += 1
    except FileNotFoundError:
        print("[az] Warning: UniMorph aze file not found, skipping.")

    print(f"[az] Processed {unimorph_added} UniMorph aze forms.")

    # Write all forms to database
    form_batch = [
        (surface, lid, tags_str, morph_json, prior)
        for (surface, lid), (tags_str, morph_json, prior, _rk) in best_form.items()
    ]
    print(f"[az] Total morph_forms={len(form_batch)}.")

    conn.executemany(
        "INSERT INTO morph_forms (surface_norm, lemma_id, unimorph_tags, morphemes_json, score_prior) "
        "VALUES (?, ?, ?, ?, ?)",
        form_batch,
    )

    # 3. Write pack_meta and optimize SQLite
    ds_list = list(downloaded.values())
    write_pack_meta(
        conn,
        lang="az",
        pack_version=PACK_VERSION,
        datasets=[ds.to_manifest_dict() for ds in ds_list],
        licenses_summary=summarize_licenses(ds_list),
        built_at=built_at,
    )
    finalize_db(conn)

    # 4. Compile surface.fst (surface_norm -> first morph_forms.id)
    print("[az] Compiling surface.fst ...")
    surface_rows = conn.execute(
        "SELECT surface_norm, MIN(id) FROM morph_forms GROUP BY surface_norm"
    ).fetchall()
    n_surf = compile_fst_map(surface_rows, pack_dir / "surface.fst")
    print(f"[az] surface.fst compiled ({n_surf} keys).")

    # 5. Compile stems.fst (lowercased stem -> (lemma_id << 8) | pos_code)
    print("[az] Compiling stems.fst ...")
    stem_entries: list[tuple[str, int]] = []
    for (word, upos), (lid, _gloss, _gender) in lemma_map.items():
        code = POS_TO_CODE.get(upos, 1)
        packed = (lid << 8) | code
        
        # Add both original and normalized forms
        if _detect_az_script(word) == "Cyrillic":
            latin_form = _normalize_az_cyrillic_to_latin(word)
            stem_entries.append((_turkic_lower(latin_form), packed))
        else:
            stem_entries.append((_turkic_lower(word), packed))
        
        # For verbs, also add stem without infinitive suffix
        if upos == "VERB":
            w_lower = _turkic_lower(word)
            if w_lower.endswith("mək") or w_lower.endswith("maq"):
                verb_stem = w_lower[:-3]
                stem_entries.append((verb_stem, packed))
    
    n_stems = compile_fst_map(stem_entries, pack_dir / "stems.fst")
    print(f"[az] stems.fst compiled ({n_stems} keys).")

    conn.close()

    # 6. Write LICENSE-az.txt and manifest.json
    write_pack_license_and_manifest(
        pack_dir,
        lang="az",
        pack_version=PACK_VERSION,
        datasets=ds_list,
        built_at=built_at,
    )
    total_mb = sum(p.stat().st_size for p in pack_dir.rglob("*") if p.is_file()) / (1024 * 1024)
    print(f"[az] Pack ready at {pack_dir} ({total_mb:.2f} MB)")
    return pack_dir
