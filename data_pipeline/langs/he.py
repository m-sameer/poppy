"""Hebrew (he) offline pack builder.

Ingests:
- UniMorph heb (CC BY-SA 3.0)
- Kaikki Hebrew Wiktionary (CC BY-SA 4.0)

Outputs packs/he.pack/ (< 40 MB) with 3-part analyzer tables (`hebrew_affixes`,
`hebrew_stems`, `hebrew_compat` AB/BC/AC bitsets), `surface.fst`, and `stems.fst`.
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

HE_DATASETS = [
    DatasetSpec(
        id="unimorph-heb",
        name="UniMorph Hebrew (heb)",
        lang="he",
        url="https://raw.githubusercontent.com/unimorph/heb/b2bff12338caa1922e6aeea128c617730f93d334/heb",
        filename="unimorph_heb.tsv",
        license="CC BY-SA 3.0",
        attribution="UniMorph Project (unimorph/heb)",
        pinned_ref="b2bff12338caa1922e6aeea128c617730f93d334",
    ),
    DatasetSpec(
        id="kaikki-he",
        name="Kaikki.org Hebrew Wiktionary (wiktextract)",
        lang="he",
        url="https://kaikki.org/dictionary/Hebrew/kaikki.org-dictionary-Hebrew.jsonl.gz",
        filename="kaikki.org-dictionary-Hebrew.jsonl.gz",
        license="CC BY-SA 4.0 / GFDL",
        attribution="Wiktionary contributors via Kaikki.org (Tatu Ylonen, wiktextract)",
        pinned_ref="kaikki.org-rolling-2026",
    ),
]

# Hebrew niqqud (vowel points) and cantillation marks (U+0591-U+05BD, U+05BF-U+05C7)
# Hebrew letters are U+05D0-U+05EA, so we must exclude those
HE_NIQQUD_RE = re.compile(r"[\u0591-\u05C7]")

# Hebrew final form letters -> standard forms
HE_FINAL_MAP = str.maketrans({
    "\u05DA": "\u05DB",  # ך -> כ (final kaf -> kaf)
    "\u05DD": "\u05DE",  # ם -> מ (final mem -> mem)
    "\u05DF": "\u05E0",  # ן -> נ (final nun -> nun)
    "\u05E3": "\u05E4",  # ף -> פ (final pe -> pe)
    "\u05E5": "\u05E6",  # ץ -> צ (final tsadi -> tsadi)
})

# Hebrew letter regex for validation
HE_LETTER_RE = re.compile(r"^[\u0590-\u05FF]+$")

# Hebrew binyanim (verb conjugation patterns)
HE_BINYANIM = {
    "pa'al": "פעל",
    "nif'al": "נפעל",
    "pi'el": "פיעל",
    "pu'al": "פועל",
    "hif'il": "הפעיל",
    "huf'al": "הופעל",
    "hitpa'el": "התפעל",
}

# Hebrew definite article and preposition proclitics
HE_PROCLITICS = {
    "ה": "DEF",  # definite article ha-
    "ב": "IN",   # preposition be- (in/with)
    "כ": "LIKE", # preposition ke- (like/as)
    "ל": "TO",   # preposition le- (to/for)
    "ו": "AND",  # conjunction ve- (and)
}


def normalize_hebrew(text: str) -> str:
    """Strip niqqud and normalize final forms per SPEC.md §4.2."""
    stripped = HE_NIQQUD_RE.sub("", text)
    return stripped.translate(HE_FINAL_MAP)


def strip_niqqud_only(text: str) -> str:
    """Strip niqqud while preserving final forms."""
    return HE_NIQQUD_RE.sub("", text)


def format_root(raw_root: str) -> str | None:
    """Convert Hebrew root (e.g., 'כ.ת.ב' or 'ח־ת־ל') into canonical hyphenated root ('כ-ת-ב')."""
    if not raw_root or raw_root in ("NTWS", "NONE", "na", "0", "#"):
        return None
    # Split on separators BEFORE stripping niqqud because U+05BE (maqaf) is inside U+0591-U+05C7
    raw_parts = re.split(r"[.\u05BE\-/]+", raw_root.strip())
    parts = [HE_NIQQUD_RE.sub("", p).strip() for p in raw_parts]
    parts = [p for p in parts if p and p != "#"]
    if len(parts) < 2:
        return None
    return "-".join(parts)


HE_BINYAN_SHORT = {
    "pa": "pa'al",
    "qal": "pa'al",
    "ni": "nif'al",
    "pi": "pi'el",
    "pu": "pu'al",
    "hi": "hif'il",
    "hif": "hif'il",
    "hu": "huf'al",
    "ho": "huf'al",
    "huf": "huf'al",
    "hit": "hitpa'el",
    "hitp": "hitpa'el",
}


def _upos_to_unimorph(upos: str) -> str:
    """Map UPOS tag to canonical UniMorph 4.0 POS tag."""
    return {
        "NOUN": "N",
        "PROPN": "PROPN",
        "VERB": "V",
        "ADJ": "ADJ",
        "ADV": "ADV",
        "PRON": "PRO",
        "ADP": "ADP",
        "CONJ": "CONJ",
        "DET": "DET",
        "NUM": "NUM",
        "INTJ": "INTJ",
    }.get(upos, upos)


def _extract_kaikki_root(entry: dict) -> str | None:
    """Extract Hebrew consonantal root from Kaikki etymology_templates."""
    for tmpl in entry.get("etymology_templates") or []:
        tname = tmpl.get("name") or ""
        if tname in ("he-rootbox", "root", "he-root"):
            args = tmpl.get("args") or {}
            raw = args.get("1") or args.get("2") or ""
            if isinstance(raw, str):
                root = format_root(raw)
                if root:
                    return root
    return None


def _extract_kaikki_binyan(entry: dict) -> str | None:
    """Extract Hebrew binyan pattern from Kaikki head_templates using HE_BINYANIM."""
    for tmpl in entry.get("head_templates") or []:
        if tmpl.get("name") == "he-verb":
            args = tmpl.get("args") or {}
            b = args.get("1")
            if isinstance(b, str):
                low = b.lower().replace("’", "'").replace("`", "'").strip()
                canon = HE_BINYAN_SHORT.get(low, low)
                if canon in HE_BINYANIM:
                    return HE_BINYANIM[canon]
    return None


def format_pattern(raw_pattern: str) -> str | None:
    """Convert Hebrew pattern template into canonical form."""
    if not raw_pattern or raw_pattern in ("NTWS", "NONE", "na", "0"):
        return None
    return raw_pattern


def clean_gloss(raw: str) -> str:
    """Convert gloss into concise English gloss."""
    if not raw or raw in ("_", "na", "NONE"):
        return ""
    parts = [p.replace("_", " ").strip() for p in raw.split(";") if p.strip()]
    text = "; ".join(parts[:3])
    if len(text) > 85:
        text = text[:82].rsplit(" ", 1)[0] + "..."
    return text


def _parse_kv_fields(tokens: list[str]) -> dict[str, str]:
    out: dict[str, str] = {}
    for tok in tokens:
        if ":" in tok:
            k, v = tok.split(":", 1)
            out[k] = v
    return out


def _parse_affix_morphemes(kind: str, bw: str, gloss_raw: str) -> list[dict[str, str]]:
    """Convert affix string into structured Morpheme JSON entries."""
    if not bw or bw == "_" or bw == "0":
        return []
    bw_parts = [p for p in bw.split("+") if p and "/" in p]
    gloss_parts = [g.replace("_", " ").strip() for g in gloss_raw.split("+")] if gloss_raw else []
    morphemes: list[dict[str, str]] = []
    for idx, part in enumerate(bw_parts):
        voc, tag = part.split("/", 1)
        surf = strip_niqqud_only(voc)
        if not surf:
            continue
        gloss = gloss_parts[idx] if idx < len(gloss_parts) else tag.lower()
        if not gloss or gloss == "_":
            gloss = tag.lower()
        tag_up = tag.upper()
        if kind == "prefix":
            mtype = "Prefix" if any(k in tag_up for k in ("PRF", "PRE")) else "Proclitic"
        else:
            mtype = (
                "Enclitic"
                if any(k in tag_up for k in ("POSS", "PRON", "OBJ"))
                else "Suffix"
            )
        morphemes.append(
            {
                "type": mtype,
                "surface": surf,
                "citation": voc,
                "gloss": gloss[:32],
            }
        )
    return morphemes


def _pack_bitset(rows: int, cols: int, pairs: list[tuple[int, int]]) -> bytes:
    """Pack (row, col) compatibility pairs into a compact LSB-first bitset BLOB."""
    total_bits = rows * cols
    buf = bytearray((total_bits + 7) // 8)
    for r, c in pairs:
        if 0 <= r < rows and 0 <= c < cols:
            idx = r * cols + c
            buf[idx >> 3] |= 1 << (idx & 7)
    return bytes(buf)


def build_he_pack(packs_root: Path, cache_dir: Path | None = None) -> Path:
    """Download datasets and compile packs/he.pack/."""
    pack_dir = packs_root / "he.pack"
    pack_dir.mkdir(parents=True, exist_ok=True)
    built_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    downloaded: dict[str, DownloadedDataset] = {}
    for spec in HE_DATASETS:
        downloaded[spec.id] = download_dataset(spec, cache_dir=cache_dir)

    # 1. Stream Kaikki Hebrew Wiktionary for lemmas, English glosses, roots, binyanim, frequency proxies
    print("[he] Streaming Kaikki Hebrew Wiktionary ...")
    kaikki_gloss: dict[str, tuple[str, float]] = {}
    kaikki_lemmas: dict[tuple[str, str], tuple[str, str, str | None, str | None, float]] = {}
    with gzip.open(downloaded["kaikki-he"].path, "rt", encoding="utf-8") as gz:
        for line in gz:
            try:
                entry = json.loads(line)
            except json.JSONDecodeError:
                continue
            word = (entry.get("word") or "").strip()
            if not word or len(word) > 40:
                continue
            norm = normalize_hebrew(word)
            if not norm or not HE_LETTER_RE.match(norm):
                continue
            senses = entry.get("senses") or []
            gloss = ""
            is_form_only = True
            for s in senses:
                if s.get("form_of") or s.get("alt_of"):
                    continue
                is_form_only = False
                gs = s.get("glosses") or []
                if gs:
                    gloss = re.sub(r"\s+", " ", gs[0]).strip()
                    if len(gloss) > 85:
                        gloss = gloss[:82].rsplit(" ", 1)[0] + "..."
                    break
            if not gloss:
                continue
            freq = round(-5.5 + min(3.5, math.log1p(len(senses))), 3)
            prev = kaikki_gloss.get(norm)
            if prev is None or freq > prev[1]:
                kaikki_gloss[norm] = (gloss, freq)
            if is_form_only:
                continue
            raw_pos = entry.get("pos") or ""
            if raw_pos == "root":
                continue
            upos = map_wiktionary_pos(raw_pos)
            if upos not in ("NOUN", "PROPN", "VERB", "ADJ", "ADV", "PRON", "ADP", "CONJ", "DET", "NUM", "INTJ"):
                continue
            root = _extract_kaikki_root(entry)
            pattern = _extract_kaikki_binyan(entry) if upos == "VERB" else None
            lkey = (norm, upos)
            prev_lem = kaikki_lemmas.get(lkey)
            if prev_lem is None or freq > prev_lem[4]:
                kaikki_lemmas[lkey] = (word, gloss, root, pattern, freq)
    print(f"[he] Indexed {len(kaikki_gloss)} normalized glosses and {len(kaikki_lemmas)} lemmas from Kaikki HE.")

    # 2. Add common Hebrew nouns from Kaikki
    print("[he] Adding common Hebrew nouns from Kaikki ...")
    common_nouns = [
        ("ספר", "book", "NOUN"),
        ("בית", "house/home", "NOUN"),
        ("מלך", "king", "NOUN"),
        ("אדם", "person/man", "NOUN"),
        ("אשה", "woman", "NOUN"),
        ("ילד", "child/boy", "NOUN"),
        ("יום", "day", "NOUN"),
        ("יד", "hand", "NOUN"),
        ("ראש", "head", "NOUN"),
        ("לב", "heart", "NOUN"),
        ("שם", "name", "NOUN"),
        ("מקום", "place", "NOUN"),
        ("זמן", "time", "NOUN"),
        ("עין", "eye", "NOUN"),
        ("פה", "mouth", "NOUN"),
        ("מים", "water", "NOUN"),
        ("לחם", "bread", "NOUN"),
        ("ארץ", "land/earth", "NOUN"),
        ("שמים", "sky/heaven", "NOUN"),
        ("עיר", "city", "NOUN"),
        ("דרך", "way/road", "NOUN"),
        ("אב", "father", "NOUN"),
        ("אם", "mother", "NOUN"),
        ("בן", "son", "NOUN"),
        ("בת", "daughter", "NOUN"),
        ("אח", "brother", "NOUN"),
        ("אחות", "sister", "NOUN"),
        ("כלב", "dog", "NOUN"),
        ("חתול", "cat", "NOUN"),
        ("סוס", "horse", "NOUN"),
        ("כתב", "write", "VERB"),
        ("כי", "that/because", "CONJ"),
        ("היא", "she", "PRON"),
        ("הם", "they (m)", "PRON"),
        ("הן", "they (f)", "PRON"),
        ("מה", "what", "PRON"),
    ]
    
    db_path = pack_dir / "lexicon.db"
    conn = init_db(db_path)
    
    # Insert common nouns as lemmas
    lemma_id_map: dict[tuple[str, str], int] = {}
    lemma_by_norm: dict[str, int] = {}
    lemma_batch: list[tuple[int, str, str, str, str, str | None, str | None, float]] = []
    stem_batch: list[tuple[str, str, int, int, str | None, str, int, float]] = []
    next_lemma_id = 1
    seen_stems: set[tuple[str, int, int, str]] = set()
    
    # Stem category IDs: 0 = nominal/general (NOUN, PROPN, ADJ, NUM), 1 = verbal (VERB), 2 = other
    def _stem_cat_for_pos(upos: str) -> int:
        if upos in ("NOUN", "PROPN", "ADJ", "NUM"):
            return 0
        if upos == "VERB":
            return 1
        return 2

    for norm, gloss, pos in common_nouns:
        lid = next_lemma_id
        next_lemma_id += 1
        lemma_id_map[(norm, pos)] = lid
        lemma_by_norm[norm] = lid
        kaikki_hit = kaikki_lemmas.get((norm, pos))
        root = kaikki_hit[2] if kaikki_hit else None
        pattern = kaikki_hit[3] if kaikki_hit else None
        lemma_batch.append((lid, norm, norm, pos, gloss, root, pattern, -5.0))

        # Also add the stem with canonical UniMorph tag
        um_tag = _upos_to_unimorph(pos)
        cid = _stem_cat_for_pos(pos)
        sk = (norm, lid, cid, um_tag)
        if sk not in seen_stems:
            seen_stems.add(sk)
            stem_batch.append((norm, norm, lid, cid, pattern, um_tag, 0, 0.5))

    print(f"[he] Added {len(common_nouns)} common Hebrew nouns.")

    # 2b. Insert all Kaikki Hebrew lemmas and stems
    for (norm, upos), (raw_word, gloss, root, pattern, log_freq) in kaikki_lemmas.items():
        if (norm, upos) in lemma_id_map:
            continue
        lid = next_lemma_id
        next_lemma_id += 1
        lemma_id_map[(norm, upos)] = lid
        lemma_by_norm.setdefault(norm, lid)
        lemma_batch.append((lid, raw_word, norm, upos, gloss, root, pattern, log_freq))
        um_tag = _upos_to_unimorph(upos)
        cid = _stem_cat_for_pos(upos)
        sk = (norm, lid, cid, um_tag)
        if sk not in seen_stems:
            seen_stems.add(sk)
            stem_batch.append((norm, raw_word, lid, cid, pattern, um_tag, 0, 0.25))

    print(f"[he] Total lemmas after Kaikki HE: {len(lemma_batch)} (stems: {len(stem_batch)}).")
    
    # 3. Parse UniMorph heb
    print("[he] Parsing UniMorph heb ...")

    p_cat_id: dict[str, int] = {}
    x_cat_id: dict[str, int] = {}
    s_cat_id: dict[str, int] = {}

    affix_rows: list[tuple[str, str, str, int, str, str, float]] = []
    seen_affixes: set[tuple[str, str, int, str]] = set()

    ab_pairs: list[tuple[int, int]] = []
    bc_pairs: list[tuple[int, int]] = []
    ac_pairs: list[tuple[int, int]] = []

    # Hebrew proclitics (prefixes): simple + compound
    proclitic_defs = [
        ("ה", "הַ", "the", "DEF", "Proclitic"),
        ("ב", "בְּ", "in/with", "ADP", "Proclitic"),
        ("ל", "לְ", "to/for", "ADP", "Proclitic"),
        ("כ", "כְּ", "like/as", "ADP", "Proclitic"),
        ("ו", "וְ", "and", "CONJ", "Proclitic"),
        ("מ", "מִ", "from", "ADP", "Proclitic"),
        ("ש", "שֶׁ", "that/which", "CONJ", "Proclitic"),
        # Compound proclitics
        ("מה", "מֵהַ", "from the", "ADP;DEF", "Proclitic"),
        ("שה", "שֶׁהַ", "that the", "CONJ;DEF", "Proclitic"),
        ("וה", "וְהַ", "and the", "CONJ;DEF", "Proclitic"),
        ("בה", "בַּ", "in the", "ADP;DEF", "Proclitic"),
        ("לה", "לַ", "to the", "ADP;DEF", "Proclitic"),
        ("כש", "כְּשֶׁ", "when/as", "CONJ", "Proclitic"),
    ]
    for surf, voc, gloss, tag, mtype in proclitic_defs:
        p_cat_id[surf] = len(p_cat_id)
        affix_rows.append((
            "prefix",
            surf,
            voc,
            p_cat_id[surf],
            json.dumps([{"type": mtype, "surface": surf, "citation": voc, "gloss": gloss}], ensure_ascii=False),
            tag,
            0.0,
        ))

    # Hebrew pronominal possessive enclitics (singular + plural)
    suffix_defs = [
        ("י", "י", "my (1sg poss)", "PSS1S"),
        ("ך", "ךָ", "your (2ms poss)", "PSS2MS"),
        ("ו", "וֹ", "his (3ms poss)", "PSS3MS"),
        ("ה", "הּ", "her (3fs poss)", "PSS3FS"),
        ("נו", "נוּ", "our (1pl poss)", "PSS1P"),
        ("כם", "כֶם", "your (2mp poss)", "PSS2MP"),
        ("כן", "כֶן", "your (2fp poss)", "PSS2FP"),
        ("הם", "הֶם", "their (3mp poss)", "PSS3MP"),
        ("הן", "הֶן", "their (3fp poss)", "PSS3FP"),
        # Plural noun possessive enclitics
        ("יי", "ַי", "my (pl, 1sg poss)", "PSS1S;PL"),
        ("יו", "ָיו", "his (pl, 3ms poss)", "PSS3MS;PL"),
        ("יה", "ֶיהָ", "her (pl, 3fs poss)", "PSS3FS;PL"),
        ("ינו", "ֵינוּ", "our (pl, 1pl poss)", "PSS1P;PL"),
        ("יכם", "ֵיכֶם", "your (pl, 2mp poss)", "PSS2MP;PL"),
        ("יהם", "ֵיהֶם", "their (pl, 3mp poss)", "PSS3MP;PL"),
    ]
    for surf, voc, gloss, tag in suffix_defs:
        s_cat_id[surf] = len(s_cat_id)
        affix_rows.append((
            "suffix",
            surf,
            voc,
            s_cat_id[surf],
            json.dumps([{"type": "Enclitic", "surface": surf, "citation": voc, "gloss": gloss}], ensure_ascii=False),
            tag,
            0.0,
        ))
    
    seen_affixes = set()
    for kind, surf, voc, cid, morph_json, tags_str, score in affix_rows:
        k = (kind, surf, cid, tags_str)
        if k not in seen_affixes:
            seen_affixes.add(k)

    # Parse UniMorph TSV format: lemma \t form \t tags
    with downloaded["unimorph-heb"].path.open("r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or "\t" not in line:
                continue
            parts = line.split("\t")
            if len(parts) < 3:
                continue
            lemma_raw, form_raw, raw_tags = parts[0].strip(), parts[1].strip(), parts[2].strip()
            lemma_norm = normalize_hebrew(lemma_raw)
            form_norm = normalize_hebrew(form_raw)
            
            if not lemma_norm or not form_norm:
                continue
            
            # Parse tags (semicolon-separated in UniMorph format)
            raw_tag_list = [t.strip() for t in raw_tags.split(";") if t.strip()]
            tags = normalize_unimorph_tags(raw_tag_list)
            if not tags:
                continue
            
            # Infer UPOS from first tag
            upos = "NOUN"  # default
            for t in raw_tag_list:
                t_clean = t.split(":")[0].strip()
                if t_clean == "V":
                    upos = "VERB"
                    break
                elif t_clean == "N":
                    upos = "NOUN"
                    break
                elif t_clean == "ADJ":
                    upos = "ADJ"
                    break
                elif t_clean == "PRON":
                    upos = "PRON"
                    break
                elif t_clean == "ADP":
                    upos = "ADP"
                    break
                elif t_clean == "DET":
                    upos = "DET"
                    break
                elif t_clean == "NUM":
                    upos = "NUM"
                    break
            
            # Extract root from tags if present (ROOT feature)
            root = None
            pattern = None
            for t in raw_tag_list:
                if t.startswith("ROOT:"):
                    root = format_root(t[5:])
                elif t.startswith("PATTERN:"):
                    pattern = format_pattern(t[8:])
            
            # Register lemma
            lkey = (lemma_norm, upos)
            lid = lemma_id_map.get(lkey)
            if lid is None:
                lid = next_lemma_id
                next_lemma_id += 1
                lemma_id_map[lkey] = lid
                lemma_by_norm[lemma_norm] = lid
                
                # Get gloss from Kaikki or use lemma
                kaikki_hit = kaikki_gloss.get(lemma_norm)
                gloss = (kaikki_hit[0] if kaikki_hit else lemma_norm)
                log_freq = (kaikki_hit[1] if kaikki_hit else -9.0)
                
                lemma_batch.append((lid, lemma_raw, lemma_norm, upos, gloss, root, pattern, log_freq))
            
            # Add stem entry
            tags_str = format_unimorph_tags(tags)
            sk = (form_norm, lid, 0, tags_str)  # cat_id=0 for now (simplified)
            if sk not in seen_stems:
                seen_stems.add(sk)
                stem_batch.append(
                    (form_norm, form_raw, lid, 0, pattern, tags_str, 0, 0.2 if lemma_norm in kaikki_gloss else 0.0)
                )

    print(
        f"[he] UniMorph parsed: {len(lemma_batch)} lemmas, {len(affix_rows)} affixes "
        f"({len(p_cat_id)} P-cats, {len(s_cat_id)} S-cats), {len(stem_batch)} stems"
    )

    conn.executemany(
        "INSERT INTO lemmas (id, lemma, lemma_unvocalized, pos, gloss, root, pattern, log_freq) "
        "VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        lemma_batch,
    )
    conn.executemany(
        "INSERT INTO arabic_affixes (kind, surface_norm, vocalized, cat_id, morphemes_json, unimorph_tags, score_prior) "
        "VALUES (?, ?, ?, ?, ?, ?, ?)",
        affix_rows,
    )
    conn.executemany(
        "INSERT INTO arabic_stems (surface_norm, vocalized, lemma_id, cat_id, pattern, unimorph_tags, is_broken_plural, score_prior) "
        "VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        stem_batch,
    )

    # Pack AB, BC, AC compatibility bitsets with real category compatibility:
    # Stem categories: 0 = nominal/general (NOUN, PROPN, ADJ, NUM), 1 = verbal (VERB), 2 = other
    n_pcats = max(p_cat_id.values()) + 1 if p_cat_id else 1
    n_scats = max(s_cat_id.values()) + 1 if s_cat_id else 1
    n_xcats = 3

    # AB: nominal prefixes (DEF/ADP compounds with DEF) attach to cat 0; conj/subord (ו, ש, כש) attach to all
    ab_pairs_full: list[tuple[int, int]] = []
    for p_surf, p_id in p_cat_id.items():
        if p_surf in ("ו", "ש", "כש"):
            for x in (0, 1, 2):
                ab_pairs_full.append((p_id, x))
        elif p_surf in ("ה", "מה", "שה", "וה", "בה", "לה"):
            ab_pairs_full.append((p_id, 0))
        else:
            # Prepositions ב, ל, כ, מ attach to nominal (and infinitival verb) stems
            ab_pairs_full.append((p_id, 0))
            ab_pairs_full.append((p_id, 1))

    # BC: possessive enclitics attach to nominal stems (cat 0)
    bc_pairs_full = [(0, s) for s in range(n_scats)]
    # AC: all prefixes compatible with possessive enclitics
    ac_pairs_full = [(p, s) for p in range(n_pcats) for s in range(n_scats)]
    
    ab_blob = _pack_bitset(n_pcats, n_xcats, ab_pairs_full)
    bc_blob = _pack_bitset(n_xcats, n_scats, bc_pairs_full)
    ac_blob = _pack_bitset(n_pcats, n_scats, ac_pairs_full)
    conn.executemany(
        "INSERT INTO arabic_compat (matrix_name, rows, cols, bitset_blob) VALUES (?, ?, ?, ?)",
        [
            ("AB", n_pcats, n_xcats, ab_blob),
            ("BC", n_xcats, n_scats, bc_blob),
            ("AC", n_pcats, n_scats, ac_blob),
        ],
    )
    print(
        f"[he] Packed compatibility bitsets: AB={len(ab_blob)}B ({len(ab_pairs_full)} pairs), "
        f"BC={len(bc_blob)}B ({len(bc_pairs_full)} pairs), AC={len(ac_blob)}B ({len(ac_pairs_full)} pairs)"
    )

    # Populate morph_forms from UniMorph
    print("[he] Ingesting UniMorph heb forms ...")
    form_rows: list[tuple[str, int, str, str, float]] = []
    seen_forms: set[tuple[str, int]] = set()
    
    with downloaded["unimorph-heb"].path.open("r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or "\t" not in line:
                continue
            parts = line.split("\t")
            if len(parts) < 3:
                continue
            lemma_raw, form_raw, raw_tags = parts[0].strip(), parts[1].strip(), parts[2].strip()
            lemma_norm = normalize_hebrew(lemma_raw)
            form_norm = normalize_hebrew(form_raw)
            lid = lemma_by_norm.get(lemma_norm)
            if lid is None or not form_norm or (form_norm, lid) in seen_forms:
                continue
            tags = normalize_unimorph_tags(raw_tags)
            if not tags:
                continue
            seen_forms.add((form_norm, lid))
            form_rows.append((form_norm, lid, format_unimorph_tags(tags), "[]", 0.1))
            if len(form_rows) >= 25_000:
                break

    conn.executemany(
        "INSERT INTO morph_forms (surface_norm, lemma_id, unimorph_tags, morphemes_json, score_prior) "
        "VALUES (?, ?, ?, ?, ?)",
        form_rows,
    )
    print(f"[he] Inserted {len(form_rows)} cached UniMorph heb forms.")

    # Write pack_meta and finalize SQLite
    ds_list = list(downloaded.values())
    write_pack_meta(
        conn,
        lang="he",
        pack_version=PACK_VERSION,
        datasets=[ds.to_manifest_dict() for ds in ds_list],
        licenses_summary=summarize_licenses(ds_list),
        built_at=built_at,
    )
    finalize_db(conn)

    # Compile stems.fst
    print("[he] Compiling stems.fst ...")
    stem_fst_rows = conn.execute(
        "SELECT surface_norm, MIN(id) FROM arabic_stems GROUP BY surface_norm"
    ).fetchall()
    n_stems = compile_fst_map(stem_fst_rows, pack_dir / "stems.fst")
    print(f"[he] stems.fst compiled ({n_stems} keys).")

    # Compile surface.fst
    print("[he] Compiling surface.fst ...")
    surf_fst_rows = conn.execute(
        "SELECT surface_norm, MIN(id) FROM morph_forms GROUP BY surface_norm"
    ).fetchall()
    if not surf_fst_rows:
        surf_fst_rows = conn.execute(
            "SELECT lemma_unvocalized, MIN(id) FROM lemmas WHERE lemma_unvocalized IS NOT NULL GROUP BY lemma_unvocalized"
        ).fetchall()
    n_surf = compile_fst_map(surf_fst_rows, pack_dir / "surface.fst")
    print(f"[he] surface.fst compiled ({n_surf} keys).")

    conn.close()

    # Write LICENSE-he.txt and manifest.json
    write_pack_license_and_manifest(
        pack_dir,
        lang="he",
        pack_version=PACK_VERSION,
        datasets=ds_list,
        built_at=built_at,
    )
    total_mb = sum(p.stat().st_size for p in pack_dir.rglob("*") if p.is_file()) / (1024 * 1024)
    print(f"[he] Pack ready at {pack_dir} ({total_mb:.2f} MB)")
    return pack_dir
