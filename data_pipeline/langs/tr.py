"""Turkish (tr) offline pack builder.

Ingests:
- UniMorph tur (CC BY-SA 3.0)
- Kaikki Turkish Wiktionary (CC BY-SA 4.0 / GFDL)

Outputs packs/tr.pack/ (< 40 MB).

Turkish is an agglutinative language with vowel harmony:
- Front/back harmony: e, i, ö, ü (front) vs. a, ı, o, u (back)
- Rounded/unrounded harmony: ö, ü, o, u (rounded) vs. e, i, ı, a (unrounded)
- Consonant assimilation (k -> ğ, p -> b, t -> d)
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
    normalize_unimorph_tags,
)

PACK_VERSION = "0.1.0"

# Hard pack-size budget is 40 MB (SPEC.md §5). UniMorph `tur` enumerates a
# combinatorially large agglutinative paradigm, so we cap the number of
# pre-segmented morph_forms retained. UniMorph rows are ordered roughly by
# lemma frequency, so truncating keeps the most common forms.
MAX_MORPH_FORMS = 120_000

TR_DATASETS = [
    DatasetSpec(
        id="kaikki-tr",
        name="Kaikki.org Turkish Wiktionary (wiktextract)",
        lang="tr",
        url="https://kaikki.org/dictionary/Turkish/kaikki.org-dictionary-Turkish.jsonl.gz",
        filename="kaikki.org-dictionary-Turkish.jsonl.gz",
        license="CC BY-SA 4.0 / GFDL",
        attribution="Wiktionary contributors via Kaikki.org (Tatu Ylonen, wiktextract)",
        pinned_ref="kaikki.org-rolling-2026",
    ),
    DatasetSpec(
        id="unimorph-tur",
        name="UniMorph Turkish (tur)",
        lang="tr",
        url="https://raw.githubusercontent.com/unimorph/tur/6c179ace7d2f3d7f3484020e5304c1544d07bb6b/tur",
        filename="unimorph_tur.tsv",
        license="CC BY-SA 3.0",
        attribution="UniMorph Project (unimorph/tur)",
        pinned_ref="6c179ace7d2f3d7f3484020e5304c1544d07bb6b",
    ),
]

# Turkish letters with diacritics
VALID_TR_WORD_RE = re.compile(r"^[A-Za-zÇçĞğİıÖöŞşÜü-]+$")

# Turkish vowel harmony classes
FRONT_VOWELS = {"e", "i", "ö", "ü"}
BACK_VOWELS = {"a", "ı", "o", "u"}
ROUNDED_VOWELS = {"ö", "ü", "o", "u"}
UNROUNDED_VOWELS = {"e", "i", "ı", "a"}

# Common Turkish suffixes with vowel harmony variants
SUFFIX_PATTERNS = {
    # Plural suffixes
    "plural_front": ["ler"],
    "plural_back": ["lar"],
    # Possessive suffixes
    "poss_1sg_front": ["im"],
    "poss_1sg_back": ["ım"],
    "poss_2sg_front": ["in"],
    "poss_2sg_back": ["ın"],
    "poss_3sg_front": ["i", "si"],
    "poss_3sg_back": ["ı", "sı"],
    "poss_1pl_front": ["imiz"],
    "poss_1pl_back": ["ımız"],
    "poss_2pl_front": ["iniz"],
    "poss_2pl_back": ["ınız"],
    "poss_3pl_front": ["leri"],
    "poss_3pl_back": ["ları"],
    # Case suffixes
    "ablative_front": ["den", "ten"],
    "ablative_back": ["dan", "tan"],
    "dative_front": ["ye", "e"],
    "dative_back": ["ya", "a"],
    "accusative_front": ["yi", "i"],
    "accusative_back": ["yı", "ı"],
    "genitive_front": ["nin"],
    "genitive_back": ["nın"],
    "locative_front": ["de", "te"],
    "locative_back": ["da", "ta"],
    # Negation
    "negation": ["me", "ma"],
    # Tense/aspect markers
    "future_front": ["yecek", "ecek"],
    "future_back": ["yacak", "acak"],
    "past_def_front": ["di"],
    "past_def_back": ["dı"],
    "past_indet_front": ["miş"],
    "past_indet_back": ["mış"],
    "progressive": ["yor"],
    # Person markers (past/future)
    "person_1sg": ["im", "ım"],
    "person_2sg": ["in", "ın"],
    "person_3sg": ["", "dir"],
    "person_1pl": ["iz", "ız"],
    "person_2pl": ["iniz", "ınız"],
    "person_3pl": ["ler", "lar"],
    # Derivational suffixes
    "verb_to_noun": ["me", "ma"],  # verbal noun
    "adj_to_noun": ["lik", "lık"],
    "noun_to_adj": ["li", "lı", "siz", "sız"],
    "noun_to_verb": ["la", "le"],
    "causative": ["dir", "tir", "ır", "ir"],
    "passive": ["l", "n"],
    "reflexive": ["in", "ın"],
    "reciprocal": ["iş"],
}

# Consonant mutation rules (k -> ğ, p -> b, t -> d)
MUTATION_PAIRS = {
    "k": "ğ",
    "p": "b",
    "t": "d",
    "ç": "c",
    "ş": "j",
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


def detect_vowel_harmony(word: str) -> str:
    """Detect vowel harmony class of a Turkish word.
    
    Returns: 'front', 'back', or 'mixed'
    """
    vowels = [c.lower() for c in word if c.lower() in FRONT_VOWELS | BACK_VOWELS]
    if not vowels:
        return "back"  # Default to back for consonant-only words
    
    front_count = sum(1 for v in vowels if v in FRONT_VOWELS)
    back_count = sum(1 for v in vowels if v in BACK_VOWELS)
    
    if front_count > 0 and back_count > 0:
        # Mixed - use last vowel for suffix harmony
        return "front" if vowels[-1] in FRONT_VOWELS else "back"
    return "front" if front_count > 0 else "back"


def get_harmonic_suffix(suffix_type: str, word: str) -> list[str]:
    """Get the appropriate suffix variant based on vowel harmony."""
    harmony = detect_vowel_harmony(word)
    patterns = SUFFIX_PATTERNS.get(suffix_type, [])
    
    if harmony == "front":
        key = f"{suffix_type}_front"
    else:
        key = f"{suffix_type}_back"
    
    return SUFFIX_PATTERNS.get(key, patterns)


def strip_turkish_suffix(surface: str) -> list[tuple[str, str, str]]:
    """Strip common Turkish suffixes and return (stem, suffix, gloss) tuples.
    
    Returns list of possible analyses for agglutinative parsing.
    """
    analyses = []
    lower = surface.lower()
    
    # Plural
    if lower.endswith("ler"):
        analyses.append((surface[:-3], "ler", "PL"))
    elif lower.endswith("lar"):
        analyses.append((surface[:-3], "lar", "PL"))
    
    # Possessive 1sg
    if lower.endswith("im") and len(surface) > 3:
        analyses.append((surface[:-2], "im", "POSS.1SG"))
    elif lower.endswith("ım") and len(surface) > 3:
        analyses.append((surface[:-2], "ım", "POSS.1SG"))
    
    # Possessive 2sg
    if lower.endswith("in") and len(surface) > 3:
        analyses.append((surface[:-2], "in", "POSS.2SG"))
    elif lower.endswith("ın") and len(surface) > 3:
        analyses.append((surface[:-2], "ın", "POSS.2SG"))
    
    # Possessive 3sg (with buffer consonant)
    if lower.endswith("si") and len(surface) > 4:
        analyses.append((surface[:-2], "si", "POSS.3SG"))
    elif lower.endswith("sı") and len(surface) > 4:
        analyses.append((surface[:-2], "sı", "POSS.3SG"))
    elif lower.endswith("i") and len(surface) > 2 and surface[-2].lower() not in "aeiouıöüi":
        analyses.append((surface[:-1], "i", "POSS.3SG"))
    elif lower.endswith("ı") and len(surface) > 2 and surface[-2].lower() not in "aeiouıöüi":
        analyses.append((surface[:-1], "ı", "POSS.3SG"))
    
    # Ablative
    if lower.endswith("den") and len(surface) > 4:
        analyses.append((surface[:-3], "den", "ABL"))
    elif lower.endswith("ten") and len(surface) > 4:
        analyses.append((surface[:-3], "ten", "ABL"))
    elif lower.endswith("dan") and len(surface) > 4:
        analyses.append((surface[:-3], "dan", "ABL"))
    elif lower.endswith("tan") and len(surface) > 4:
        analyses.append((surface[:-3], "tan", "ABL"))
    
    # Dative
    if lower.endswith("ye") and len(surface) > 3:
        analyses.append((surface[:-2], "ye", "DAT"))
    elif lower.endswith("e") and len(surface) > 2:
        analyses.append((surface[:-2], "e", "DAT"))
    elif lower.endswith("ya") and len(surface) > 3:
        analyses.append((surface[:-2], "ya", "DAT"))
    elif lower.endswith("a") and len(surface) > 2:
        analyses.append((surface[:-2], "a", "DAT"))
    
    # Accusative
    if lower.endswith("yi") and len(surface) > 3:
        analyses.append((surface[:-2], "yi", "ACC"))
    elif lower.endswith("i") and len(surface) > 2:
        analyses.append((surface[:-1], "i", "ACC"))
    elif lower.endswith("yı") and len(surface) > 3:
        analyses.append((surface[:-2], "yı", "ACC"))
    elif lower.endswith("ı") and len(surface) > 2:
        analyses.append((surface[:-1], "ı", "ACC"))
    
    # Locative
    if lower.endswith("de") and len(surface) > 3:
        analyses.append((surface[:-2], "de", "LOC"))
    elif lower.endswith("te") and len(surface) > 3:
        analyses.append((surface[:-2], "te", "LOC"))
    elif lower.endswith("da") and len(surface) > 3:
        analyses.append((surface[:-2], "da", "LOC"))
    elif lower.endswith("ta") and len(surface) > 3:
        analyses.append((surface[:-2], "ta", "LOC"))
    
    # Genitive
    if lower.endswith("nin") and len(surface) > 4:
        analyses.append((surface[:-3], "nin", "GEN"))
    elif lower.endswith("nın") and len(surface) > 4:
        analyses.append((surface[:-3], "nın", "GEN"))
    
    # Progressive
    if lower.endswith("yor") and len(surface) > 4:
        analyses.append((surface[:-3], "yor", "PROG"))
    
    # Future
    if lower.endswith("ecek") and len(surface) > 5:
        analyses.append((surface[:-4], "ecek", "FUT"))
    elif lower.endswith("acak") and len(surface) > 5:
        analyses.append((surface[:-4], "acak", "FUT"))
    elif lower.endswith("yecek") and len(surface) > 6:
        analyses.append((surface[:-5], "yecek", "FUT"))
    elif lower.endswith("yacak") and len(surface) > 6:
        analyses.append((surface[:-5], "yacak", "FUT"))
    
    # Past definite
    if lower.endswith("di") and len(surface) > 3:
        analyses.append((surface[:-2], "di", "PST"))
    elif lower.endswith("dı") and len(surface) > 3:
        analyses.append((surface[:-2], "dı", "PST"))
    elif lower.endswith("ti") and len(surface) > 3:
        analyses.append((surface[:-2], "ti", "PST"))
    elif lower.endswith("tı") and len(surface) > 3:
        analyses.append((surface[:-2], "tı", "PST"))
    
    # Past indefinite
    if lower.endswith("miş") and len(surface) > 4:
        analyses.append((surface[:-3], "miş", "PST.INDET"))
    elif lower.endswith("mış") and len(surface) > 4:
        analyses.append((surface[:-3], "mış", "PST.INDET"))
    
    # Negation
    if lower.endswith("me") and len(surface) > 3:
        analyses.append((surface[:-2], "me", "NEG"))
    elif lower.endswith("ma") and len(surface) > 3:
        analyses.append((surface[:-2], "ma", "NEG"))
    
    # Person markers (combined with tense)
    if lower.endswith("im") and len(surface) > 3:
        analyses.append((surface[:-2], "im", "1SG"))
    elif lower.endswith("ım") and len(surface) > 3:
        analyses.append((surface[:-2], "ım", "1SG"))
    elif lower.endswith("in") and len(surface) > 3:
        analyses.append((surface[:-2], "in", "2SG"))
    elif lower.endswith("ın") and len(surface) > 3:
        analyses.append((surface[:-2], "ın", "2SG"))
    elif lower.endswith("iz") and len(surface) > 3:
        analyses.append((surface[:-2], "iz", "1PL"))
    elif lower.endswith("ız") and len(surface) > 3:
        analyses.append((surface[:-2], "ız", "1PL"))
    elif lower.endswith("iniz") and len(surface) > 5:
        analyses.append((surface[:-4], "iniz", "2PL"))
    elif lower.endswith("ınız") and len(surface) > 5:
        analyses.append((surface[:-4], "ınız", "2PL"))
    
    # Derivational: noun to adjective (-li/-lı/-siz/-sız)
    if lower.endswith("li") and len(surface) > 3:
        analyses.append((surface[:-2], "li", "ADJ"))
    elif lower.endswith("lı") and len(surface) > 3:
        analyses.append((surface[:-2], "lı", "ADJ"))
    elif lower.endswith("siz") and len(surface) > 4:
        analyses.append((surface[:-3], "siz", "without"))
    elif lower.endswith("sız") and len(surface) > 4:
        analyses.append((surface[:-3], "sız", "without"))
    
    # Derivational: adjective/noun suffix (-lik/-lık)
    if lower.endswith("lik") and len(surface) > 4:
        analyses.append((surface[:-3], "lik", "NMLZ"))
    elif lower.endswith("lık") and len(surface) > 4:
        analyses.append((surface[:-3], "lık", "NMLZ"))
    
    return analyses


def segment_turkish_word(surface: str, lemma: str, upos: str, gloss: str, tags: list[str]) -> list[dict[str, str]]:
    """Build a pre-segmented morpheme list for a Turkish agglutinative form."""
    morphemes = []
    tag_set = set(tags)
    short_gloss = gloss.split(",")[0].split(";")[0].strip()[:32] or lemma
    
    # Try to decompose agglutinative chain
    remaining = surface
    suffix_chain = []
    
    # Iteratively strip suffixes from the end
    max_iterations = 8  # Turkish can have 6+ suffix levels
    for _ in range(max_iterations):
        if len(remaining) <= 2:
            break
        
        analyses = strip_turkish_suffix(remaining)
        if not analyses:
            break
        
        # Take the longest matching suffix (most specific)
        best = max(analyses, key=lambda x: len(x[1]))
        stem, suffix, suffix_gloss = best
        suffix_chain.append((suffix, suffix_gloss))
        remaining = stem
    
    # Build morphemes from stem + suffix chain (in reverse order)
    if remaining and len(remaining) >= 2:
        morphemes.append({
            "type": "Stem",
            "surface": remaining,
            "gloss": short_gloss,
        })
    
    # Add suffixes in order (they were collected in reverse)
    for suffix, gloss_val in reversed(suffix_chain):
        mtype = "Suffix"
        # Classify suffix type
        if gloss_val in ("PL",):
            mtype = "Suffix"
        elif gloss_val.startswith("POSS"):
            mtype = "Enclitic"
        elif gloss_val in ("ABL", "DAT", "ACC", "GEN", "LOC"):
            mtype = "Suffix"
        elif gloss_val in ("NEG",):
            mtype = "Suffix"  # Negation is a suffix in Turkish
        elif gloss_val in ("PROG", "FUT", "PST", "PST.INDET"):
            mtype = "Suffix"
        elif gloss_val in ("1SG", "2SG", "1PL", "2PL"):
            mtype = "Suffix"
        elif gloss_val in ("ADJ", "NMLZ", "without"):
            mtype = "Suffix"
        
        morphemes.append({
            "type": mtype,
            "surface": suffix,
            "gloss": gloss_val,
        })
    
    # If no decomposition worked, return single stem
    if not morphemes:
        morphemes.append({
            "type": "Stem",
            "surface": surface,
            "gloss": short_gloss,
        })
    
    return morphemes


def _clean_gloss(raw: str) -> str:
    """Trim a Wiktionary gloss to a concise single-line English gloss."""
    text = re.sub(r"\s+", " ", raw).strip()
    if len(text) > 85:
        cut = text[:82].rsplit(" ", 1)[0]
        text = (cut if cut else text[:82]) + "..."
    return text


def _is_form_of_only(entry: dict) -> bool:
    """Check if entry is purely an inflectional form without independent lemma status."""
    senses = entry.get("senses") or []
    if not senses:
        return True
    for s in senses:
        if not s.get("form_of") and not s.get("alt_of"):
            return False
    return True


def _extract_gloss(entry: dict) -> str:
    """Extract the primary English gloss from a Kaikki entry."""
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


def build_tr_pack(packs_root: Path, cache_dir: Path | None = None) -> Path:
    """Download datasets and compile packs/tr.pack/."""
    pack_dir = packs_root / "tr.pack"
    pack_dir.mkdir(parents=True, exist_ok=True)
    built_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    downloaded: dict[str, DownloadedDataset] = {}
    for spec in TR_DATASETS:
        downloaded[spec.id] = download_dataset(spec, cache_dir=cache_dir)

    db_path = pack_dir / "lexicon.db"
    conn = init_db(db_path)

    # 1. Stream Kaikki Turkish Wiktionary -> lemmas
    print("[tr] Streaming Kaikki Turkish Wiktionary ...")
    lemma_map: dict[tuple[str, str], tuple[int, str]] = {}
    lemma_by_word: dict[str, list[tuple[int, str, str]]] = {}
    seen_lemmas: set[tuple[str, str]] = set()
    lemma_batch: list[tuple[int, str, None, str, str, None, None, float]] = []
    next_lemma_id = 1

    with gzip.open(downloaded["kaikki-tr"].path, "rt", encoding="utf-8") as gz:
        for line in gz:
            try:
                entry = json.loads(line)
            except json.JSONDecodeError:
                continue
            
            word = (entry.get("word") or "").strip()
            if not word or len(word) > 48 or not VALID_TR_WORD_RE.match(word):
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
            if key in seen_lemmas:
                continue
            seen_lemmas.add(key)
            
            # Frequency proxy: shorter words and more senses = higher frequency
            sense_count = len(entry.get("senses") or [])
            log_freq = -6.0 + min(3.5, math.log1p(sense_count)) - 0.08 * max(0, len(word) - 5)
            
            lid = next_lemma_id
            next_lemma_id += 1
            lemma_map[key] = (lid, gloss)
            lemma_by_word.setdefault(word, []).append((lid, upos, gloss))
            lemma_batch.append((lid, word, None, upos, gloss, None, None, round(log_freq, 3)))

    conn.executemany(
        "INSERT INTO lemmas (id, lemma, lemma_unvocalized, pos, gloss, root, pattern, log_freq) "
        "VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        lemma_batch,
    )
    print(f"[tr] Inserted {len(lemma_batch)} lemmas from Kaikki TR.")

    # 2. Ingest UniMorph tur (agglutinative paradigms)
    print("[tr] Ingesting UniMorph tur ...")
    form_batch: list[tuple[str, int, str, str, float]] = []
    seen_forms: set[tuple[str, int]] = set()

    with downloaded["unimorph-tur"].path.open("r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or "\t" not in line:
                continue
            
            parts = line.split("\t")
            if len(parts) < 3:
                continue
            
            lemma, form, raw_tags = parts[0].strip(), parts[1].strip(), parts[2].strip()
            if not form or not VALID_TR_WORD_RE.match(form):
                continue
            
            candidates = lemma_by_word.get(lemma)
            if not candidates:
                continue
            
            tags = normalize_unimorph_tags(raw_tags)
            if not tags:
                continue
            
            # Match by POS preference
            target_upos = "NOUN" if "N" in tags else ("VERB" if "V" in tags else ("ADJ" if "ADJ" in tags else None))
            matched = None
            for cand in candidates:
                if target_upos is None or cand[1] == target_upos:
                    matched = cand
                    break
            if matched is None:
                matched = candidates[0]
            
            lid, upos, gloss = matched
            tags_str = format_unimorph_tags(tags)
            
            # Segment the agglutinative word
            morphs = segment_turkish_word(form, lemma, upos, gloss, tags)
            morph_json = (
                json.dumps(morphs, ensure_ascii=False, separators=(",", ":"))
                if len(morphs) > 1
                else "[]"
            )
            
            form_key = (form, lid)
            if form_key not in seen_forms:
                seen_forms.add(form_key)
                form_batch.append((form, lid, tags_str, morph_json, 0.4))

    if len(form_batch) > MAX_MORPH_FORMS:
        dropped = len(form_batch) - MAX_MORPH_FORMS
        form_batch = form_batch[:MAX_MORPH_FORMS]
        print(f"[tr] Capped morph_forms to {MAX_MORPH_FORMS} (dropped {dropped} low-priority forms).")

    conn.executemany(
        "INSERT INTO morph_forms (surface_norm, lemma_id, unimorph_tags, morphemes_json, score_prior) "
        "VALUES (?, ?, ?, ?, ?)",
        form_batch,
    )
    print(f"[tr] Inserted {len(form_batch)} UniMorph tur forms.")

    # 3. Write pack_meta and optimize SQLite
    ds_list = list(downloaded.values())
    write_pack_meta(
        conn,
        lang="tr",
        pack_version=PACK_VERSION,
        datasets=[ds.to_manifest_dict() for ds in ds_list],
        licenses_summary=summarize_licenses(ds_list),
        built_at=built_at,
    )
    finalize_db(conn)

    # 4. Compile surface.fst (surface_norm -> first morph_forms.id)
    print("[tr] Compiling surface.fst ...")
    surface_rows = conn.execute(
        "SELECT surface_norm, MIN(id) FROM morph_forms GROUP BY surface_norm"
    ).fetchall()
    n_surf = compile_fst_map(surface_rows, pack_dir / "surface.fst")
    print(f"[tr] surface.fst compiled ({n_surf} keys).")

    # 5. Compile stems.fst (lowercased stem -> (lemma_id << 8) | pos_code)
    print("[tr] Compiling stems.fst ...")
    stem_entries: list[tuple[str, int]] = []
    for (word, upos), (lid, _gloss) in lemma_map.items():
        code = POS_TO_CODE.get(upos, 1)
        packed = (lid << 8) | code
        low = word.lower()
        stem_entries.append((low, packed))
        
        # For verbs, also add stem without infinitive -mek/-mak
        if upos == "VERB":
            if low.endswith("mek") and len(low) > 4:
                stem_entries.append((low[:-3], packed))
            elif low.endswith("mak") and len(low) > 4:
                stem_entries.append((low[:-3], packed))
    
    n_stems = compile_fst_map(stem_entries, pack_dir / "stems.fst")
    print(f"[tr] stems.fst compiled ({n_stems} keys).")

    conn.close()

    # 6. Write LICENSE-tr.txt and manifest.json
    write_pack_license_and_manifest(
        pack_dir,
        lang="tr",
        pack_version=PACK_VERSION,
        datasets=ds_list,
        built_at=built_at,
    )
    total_mb = sum(p.stat().st_size for p in pack_dir.rglob("*") if p.is_file()) / (1024 * 1024)
    print(f"[tr] Pack ready at {pack_dir} ({total_mb:.2f} MB)")
    return pack_dir
