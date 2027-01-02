"""Arabic (ar) offline pack builder.

Ingests:
- CAMeL Morph MSA v1.0 (CC BY 4.0 — strictly excluding LDC SAMA calima-msa-s31)
- Apertium apertium-ara (GPL-3.0)
- UniMorph ara (CC BY-SA 3.0)
- Kaikki.org Arabic Wiktionary (CC BY-SA 4.0 / GFDL)
- Three medieval dictionaries (public-domain texts; digital copy GPL-3.0)

Outputs packs/ar.pack/ with 3-part analyzer tables (`arabic_affixes`,
`arabic_stems`, `arabic_compat` AB/BC/AC bitsets), `surface.fst`, and `stems.fst`.
"""

from __future__ import annotations

import gzip
import json
import math
import re
import shutil
import xml.etree.ElementTree as ET
from datetime import UTC, datetime
from pathlib import Path

from data_pipeline.common.classical import add_classical_articles
from data_pipeline.common.download import (
    DatasetSpec,
    DownloadedDataset,
    download_dataset,
    sha256_file,
    summarize_licenses,
)
from data_pipeline.common.fst_compile import compile_fst_map
from data_pipeline.common.gloss_order import GlossOrder
from data_pipeline.common.pack_io import write_pack_license_and_manifest
from data_pipeline.common.provenance import source_bits
from data_pipeline.common.sarf import add_sarf
from data_pipeline.common.schema_sql import finalize_db, init_db, write_pack_meta
from data_pipeline.common.unimorph_map import (
    format_unimorph_tags,
    map_camel_features,
    normalize_unimorph_tags,
)
from data_pipeline.syntax.quranic import SPEC as QURANIC_TREEBANK
from data_pipeline.syntax.stage import stage_syntax
from data_pipeline.vocalize.datasets import ICHKIL

PACK_VERSION = "0.1.0"
VOCALIZE_DIR = Path(__file__).resolve().parents[1] / "vocalize" / "models" / "ar"

AR_DATASETS = [
    DatasetSpec(
        id="camel-morph-msa-v1.0",
        name="CAMeL Morph MSA v1.0 (LREC-COLING 2024 open MSA DB)",
        lang="ar",
        url="https://raw.githubusercontent.com/CAMeL-Lab/camel_morph/aaa39653c2a53ebacf087f0b98e7f7cfb55cca81/official_releases/lrec-coling2024_release/databases/camel-morph-msa/camel_morph_msa_v1.0.db",
        filename="camel_morph_msa_v1.0.db",
        license="CC BY 4.0",
        attribution="CAMeL Lab, NYU Abu Dhabi (CAMeL-Lab/camel_morph, LREC-COLING 2024)",
        pinned_ref="aaa39653c2a53ebacf087f0b98e7f7cfb55cca81",
    ),
    DatasetSpec(
        id="apertium-ara",
        name="Apertium Arabic Morphological Dictionary (apertium-ara)",
        lang="ar",
        url="https://raw.githubusercontent.com/apertium/apertium-ara/e60e50b7dbf59668290c4e63ae3ccb5a374e544c/apertium-ara.ara.dix",
        filename="apertium-ara.ara.dix",
        license="GPL-3.0",
        attribution="Apertium Project (apertium/apertium-ara)",
        pinned_ref="e60e50b7dbf59668290c4e63ae3ccb5a374e544c",
    ),
    DatasetSpec(
        id="unimorph-ara",
        name="UniMorph Arabic (ara)",
        lang="ar",
        url="https://raw.githubusercontent.com/unimorph/ara/e9b7521ab75e3a7da6f996a428031164993e6f19/ara",
        filename="unimorph_ara.tsv",
        license="CC BY-SA 3.0",
        attribution="UniMorph Project (unimorph/ara)",
        pinned_ref="e9b7521ab75e3a7da6f996a428031164993e6f19",
    ),
    DatasetSpec(
        id="kaikki-ar",
        name="Kaikki.org Arabic Wiktionary (wiktextract)",
        lang="ar",
        url="https://kaikki.org/dictionary/Arabic/kaikki.org-dictionary-Arabic.jsonl.gz",
        filename="kaikki.org-dictionary-Arabic.jsonl.gz",
        license="CC BY-SA 4.0 / GFDL",
        attribution="Wiktionary contributors via Kaikki.org (Tatu Ylonen, wiktextract)",
        pinned_ref="kaikki.org-rolling-2026",
    ),
    # Only three medieval dictionaries are read from this file (common/classical.py).
    DatasetSpec(
        id="classical-arabic",
        name="Maqāyīs al-Lugha, al-Ṣiḥāḥ, Mufradāt Alfāẓ al-Qurʾān",
        lang="ar",
        # wizsk/arabic_lexicons was taken offline (December 2026); these forks hold the same commit.
        url="https://raw.githubusercontent.com/hezqiel/arabic_lexicons/c716f2230283cd0ce5d8ecd8f0ccee3015c10733/assets/data/db/db.sqlite.zip",
        filename="arabic_lexicons_db.sqlite.zip",
        license="GPL-3.0",
        attribution="Public-domain texts by Ibn Fāris, al-Jawharī and al-Rāghib al-Iṣfahānī; digital copy from wizsk/arabic_lexicons",
        pinned_ref="c716f2230283cd0ce5d8ecd8f0ccee3015c10733",
        sha256="cea0a1f44a58198018dfac7c5e87c5c6f3d23b077d63148f275091a57a2dbd2d",
        mirrors=(
            "https://raw.githubusercontent.com/true-bilal/arabic_lexicons/c716f2230283cd0ce5d8ecd8f0ccee3015c10733/assets/data/db/db.sqlite.zip",
            "https://raw.githubusercontent.com/gaoypChina/arabic_lexicons/c716f2230283cd0ce5d8ecd8f0ccee3015c10733/assets/data/db/db.sqlite.zip",
        ),
    ),
    # The committed vowelling model (data_pipeline/vocalize/) is made from it.
    ICHKIL,
    # Trained the committed sentence-link parser (data_pipeline/syntax/); recorded likewise.
    QURANIC_TREEBANK,
    # Its Arabic translations decide which meaning comes first (common/gloss_order.py).
    # `lang="en"` shares the download with the English pack.
    DatasetSpec(
        id="kaikki-en",
        name="Kaikki.org English Wiktionary (wiktextract)",
        lang="en",
        url="https://kaikki.org/dictionary/English/kaikki.org-dictionary-English.jsonl.gz",
        filename="kaikki.org-dictionary-English.jsonl.gz",
        license="CC BY-SA 4.0 / GFDL",
        attribution="Wiktionary contributors via Kaikki.org (Tatu Ylonen, wiktextract)",
        pinned_ref="kaikki.org-rolling-2026",
    ),
]

# Arabic diacritics (tashkil/harakat) + tatweel
AR_DIACRITICS_RE = re.compile(r"[\u064B-\u065F\u0670\u0640]")
AR_ALIF_MAP = str.maketrans(
    {
        "\u0623": "\u0627",  # أ -> ا
        "\u0625": "\u0627",  # إ -> ا
        "\u0622": "\u0627",  # آ -> ا
        "\u0671": "\u0627",  # ٱ -> ا
        "\u0649": "\u064a",  # ى -> ي
    }
)
AR_WAZN_MAP = str.maketrans({"1": "ف", "2": "ع", "3": "ل", "4": "ل", "5": "ل", "\u0671": "\u0627"})
# Log-probability for a lemma CAMeL never saw in its corpus. Its rarest seen lemma is -13.13
# (one occurrence); a Wiktionary or Apertium entry makes an unseen lemma slightly likelier.
UNSEEN_LOGPROB = -15.0
UNSEEN_BUT_LISTED_LOGPROB = -14.0

AR_LETTER_RE = re.compile(r"^[\u0621-\u064A\u0671]+$")


def normalize_arabic(text: str) -> str:
    """Strip diacritics/tatweel and normalize alif/alif-maqsura per SPEC.md §4.2."""
    stripped = AR_DIACRITICS_RE.sub("", text)
    return stripped.translate(AR_ALIF_MAP)


def strip_diacritics_only(text: str) -> str:
    """Strip diacritics/tatweel while preserving hamza and alif maqsura."""
    return AR_DIACRITICS_RE.sub("", text)


def format_root(raw_root: str) -> str | None:
    """Convert CAMeL root ('ك.ت.ب') into canonical hyphenated root ('ك-ت-ب')."""
    if not raw_root or raw_root in ("NTWS", "NONE", "na", "0", "#"):
        return None
    parts = [p for p in raw_root.split(".") if p and p != "#"]
    if len(parts) < 2:
        return None
    return "-".join(parts)


def format_pattern(raw_pattern: str) -> str | None:
    """Convert CAMeL numbered pattern ('1ِ2َا3') into Arabic wazn ('فِعَال')."""
    # NTWS ("no template word stem") marks foreign words, also with endings: NTWS+ِيّ.
    if not raw_pattern or raw_pattern in ("NONE", "na", "0") or "NTWS" in raw_pattern:
        return None
    return raw_pattern.translate(AR_WAZN_MAP)


def _parse_kv_fields(tokens: list[str]) -> dict[str, str]:
    out: dict[str, str] = {}
    for tok in tokens:
        if ":" in tok:
            k, v = tok.split(":", 1)
            out[k] = v
    return out


def _parse_affix_morphemes(kind: str, bw: str, gloss_raw: str) -> list[dict[str, str]]:
    """Convert CAMeL bw+gloss affix string into structured Morpheme JSON entries."""
    if not bw or bw == "_" or bw == "0":
        return []
    bw_parts = [p for p in bw.split("+") if p and "/" in p]
    gloss_parts = [g.replace("_", " ").strip() for g in gloss_raw.split("+")] if gloss_raw else []
    morphemes: list[dict[str, str]] = []
    for idx, part in enumerate(bw_parts):
        voc, tag = part.split("/", 1)
        surf = strip_diacritics_only(voc)
        if not surf:
            continue
        gloss = gloss_parts[idx] if idx < len(gloss_parts) else tag.lower()
        if not gloss or gloss == "_":
            gloss = tag.lower()
        tag_up = tag.upper()
        if kind == "prefix":
            mtype = (
                "Prefix"
                if any(k in tag_up for k in ("IV1", "IV2", "IV3", "IVPREF"))
                else "Proclitic"
            )
        else:
            mtype = (
                "Enclitic"
                if any(k in tag_up for k in ("POSS_PRON", "DOBJ", "PRON", "OBJ"))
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


def read_lemma_logprobs(path: Path) -> dict[tuple[str, str], float]:
    """`(lex, UPOS) -> log P` from CAMeL's `pos_lex_logprob` stem fields.

    Several CAMeL classes share one UPOS (`part_neg` and `part` are both PART), so their
    probabilities are added. `-99` marks a lemma without corpus counts and is left out.
    Numbered homographs (`مِثْل_1`, `مِثْل_2`) all carry the count of their shared spelling.
    Sharing it out equally was tried and ranks worse: usually one of them is the common word.
    """
    by_class: dict[tuple[str, str], float] = {}
    in_stems = False
    with path.open("r", encoding="utf-8") as f:
        for line in f:
            if line.startswith("###"):
                in_stems = line.startswith("###STEMS###")
                continue
            parts = line.split("\t")
            if not in_stems or len(parts) < 3:
                continue
            feat = _parse_kv_fields(parts[2].split())
            logprob = float(feat.get("pos_lex_logprob", "-99"))
            if logprob > -99:
                by_class[(feat.get("lex", ""), feat.get("pos", "noun"))] = logprob
    totals: dict[tuple[str, str], float] = {}
    for (lex, pos), logprob in by_class.items():
        key = (lex.replace("\u0671", "\u0627"), map_camel_features({"pos": pos})[0])
        totals[key] = totals.get(key, 0.0) + math.exp(logprob)
    return {key: round(math.log(total), 3) for key, total in totals.items()}


def read_own_glosses(path: Path) -> dict[tuple[str, str], str]:
    """`(lex, CAMeL class) -> raw gloss` of the first stem spelled like the lemma itself.

    A lemma's stems include fused words: `مِنْ` has `مِمَّا` ("from+what/which") and `مَا` has
    `فِيمَا` ("while"). Those glosses describe the fused word, not the lemma.
    """
    own: dict[tuple[str, str], str] = {}
    in_stems = False
    with path.open("r", encoding="utf-8") as f:
        for line in f:
            if line.startswith("###"):
                in_stems = line.startswith("###STEMS###")
                continue
            parts = line.split("\t")
            if not in_stems or len(parts) < 3:
                continue
            feat = _parse_kv_fields(parts[2].split())
            lex = feat.get("lex", "").replace("\u0671", "\u0627")
            gloss = feat.get("gloss", "")
            if gloss not in ("", "_", "na", "NONE") and normalize_arabic(
                parts[0]
            ) == normalize_arabic(re.split("[-_]", lex)[0]):
                own.setdefault((lex, feat.get("pos", "noun")), gloss)
    return own


def build_ar_pack(packs_root: Path, cache_dir: Path | None = None) -> Path:
    """Download datasets and compile packs/ar.pack/."""
    pack_dir = packs_root / "ar.pack"
    pack_dir.mkdir(parents=True, exist_ok=True)
    built_at = datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")

    downloaded: dict[str, DownloadedDataset] = {}
    for spec in AR_DATASETS:
        downloaded[spec.id] = download_dataset(spec, cache_dir=cache_dir)

    # 1. Stream Kaikki Arabic Wiktionary for English glosses
    print("[ar] Streaming Kaikki Arabic Wiktionary ...")
    kaikki_gloss: dict[str, tuple[str, int]] = {}
    gloss_order = GlossOrder()
    gloss_order.read_translations(downloaded["kaikki-en"].path)
    with gzip.open(downloaded["kaikki-ar"].path, "rt", encoding="utf-8") as gz:
        for line in gz:
            try:
                entry = json.loads(line)
            except json.JSONDecodeError:
                continue
            word = (entry.get("word") or "").strip()
            if not word or len(word) > 40:
                continue
            norm = normalize_arabic(word)
            if not norm or not AR_LETTER_RE.match(norm):
                continue
            gloss_order.read_entry(entry)
            senses = entry.get("senses") or []
            gloss = ""
            for s in senses:
                if s.get("form_of") or s.get("alt_of"):
                    continue
                gs = s.get("glosses") or []
                if gs:
                    gloss = re.sub(r"\s+", " ", gs[0]).strip()
                    if len(gloss) > 85:
                        gloss = gloss[:82].rsplit(" ", 1)[0] + "..."
                    break
            if not gloss:
                continue
            prev = kaikki_gloss.get(norm)
            if prev is None or len(senses) > prev[1]:
                kaikki_gloss[norm] = (gloss, len(senses))
    print(f"[ar] Indexed {len(kaikki_gloss)} normalized lemmas from Kaikki AR.")

    # 2. Parse Apertium apertium-ara.ara.dix to extract closed-class / verified lemma set
    apertium_lemmas: set[str] = set()
    try:
        tree = ET.parse(downloaded["apertium-ara"].path)
        for e in tree.getroot().iter("e"):
            lm = e.attrib.get("lm")
            if lm:
                norm = normalize_arabic(lm)
                if norm:
                    apertium_lemmas.add(norm)
    except ET.ParseError:
        pass
    print(f"[ar] Indexed {len(apertium_lemmas)} lemmas from apertium-ara.")

    # 3. Parse CAMeL Morph MSA v1.0 DB
    print("[ar] Parsing CAMeL Morph MSA v1.0 DB ...")
    lemma_logprobs = read_lemma_logprobs(downloaded["camel-morph-msa-v1.0"].path)
    own_glosses = read_own_glosses(downloaded["camel-morph-msa-v1.0"].path)
    print(f"[ar] {len(lemma_logprobs)} lemmas have corpus frequencies.")
    db_path = pack_dir / "lexicon.db"
    conn = init_db(db_path)

    p_cat_id: dict[str, int] = {}
    x_cat_id: dict[str, int] = {}
    s_cat_id: dict[str, int] = {}

    affix_rows: list[tuple[str, str, str, int, str, str, float]] = []
    seen_affixes: set[tuple[str, str, int, str]] = set()

    # Lemmas keyed by (lemma_vocalized, upos) -> lemma_id
    bits = source_bits(downloaded)
    lemma_id_map: dict[tuple[str, str], int] = {}
    lemma_by_unvoc: dict[str, int] = {}
    lemma_batch: list[tuple] = []
    next_lemma_id = 1

    stem_batch: list[tuple[str, str, int, int, str | None, str, int, float]] = []
    seen_stems: set[tuple[str, int, int, str]] = set()
    elatives: set[int] = set()

    ab_pairs: list[tuple[int, int]] = []
    bc_pairs: list[tuple[int, int]] = []
    ac_pairs: list[tuple[int, int]] = []

    section = ""
    with downloaded["camel-morph-msa-v1.0"].path.open("r", encoding="utf-8") as f:
        for raw_line in f:
            line = raw_line.rstrip("\r\n")
            if not line:
                continue
            if line.startswith("###"):
                section = line.strip()
                continue

            if section == "###PREFIXES###":
                parts = line.split("\t")
                if len(parts) < 3:
                    continue
                surf_raw, cat_name, feat_str = parts[0], parts[1], parts[2]
                cid = p_cat_id.setdefault(cat_name, len(p_cat_id))
                feat = _parse_kv_fields(feat_str.split())
                surf_norm = normalize_arabic(surf_raw)
                voc = feat.get("diac", "")
                bw = feat.get("bw", "")
                gloss = feat.get("gloss", "")
                morphs = _parse_affix_morphemes("prefix", bw, gloss)
                morph_json = json.dumps(morphs, ensure_ascii=False, separators=(",", ":"))
                _, tags = map_camel_features(feat)
                # Strip default N pos from prefix-only tags
                tags = [t for t in tags if t != "N"]
                tags_str = format_unimorph_tags(tags)
                k = ("prefix", surf_norm, cid, tags_str)
                if k not in seen_affixes:
                    seen_affixes.add(k)
                    affix_rows.append(("prefix", surf_norm, voc, cid, morph_json, tags_str, 0.0))

            elif section == "###SUFFIXES###":
                parts = line.split("\t")
                if len(parts) < 3:
                    continue
                surf_raw, cat_name, feat_str = parts[0], parts[1], parts[2]
                cid = s_cat_id.setdefault(cat_name, len(s_cat_id))
                feat = _parse_kv_fields(feat_str.split())
                surf_norm = normalize_arabic(surf_raw)
                voc = feat.get("diac", "")
                bw = feat.get("bw", "")
                gloss = feat.get("gloss", "")
                morphs = _parse_affix_morphemes("suffix", bw, gloss)
                morph_json = json.dumps(morphs, ensure_ascii=False, separators=(",", ":"))
                _, tags = map_camel_features(feat)
                tags = [t for t in tags if t != "N"]
                tags_str = format_unimorph_tags(tags)
                k = ("suffix", surf_norm, cid, tags_str)
                if k not in seen_affixes:
                    seen_affixes.add(k)
                    affix_rows.append(("suffix", surf_norm, voc, cid, morph_json, tags_str, 0.0))

            elif section == "###STEMS###":
                parts = line.split("\t")
                if len(parts) < 3:
                    continue
                surf_raw, cat_name, feat_str = parts[0], parts[1], parts[2]
                feat = _parse_kv_fields(feat_str.split())
                pos_raw = feat.get("pos", "noun")
                # Exclude massive 68k proper-noun list to stay comfortably < 40 MB
                if pos_raw == "noun_prop":
                    continue
                cid = x_cat_id.setdefault(cat_name, len(x_cat_id))
                surf_norm = normalize_arabic(surf_raw)
                if not surf_norm:
                    continue
                voc = feat.get("diac", surf_raw).replace("\u0671", "\u0627")
                lex = feat.get("lex", voc).replace("\u0671", "\u0627")
                lex_unvoc = normalize_arabic(lex)
                upos, tags = map_camel_features(feat)
                root = format_root(feat.get("root", ""))
                pattern = format_pattern(feat.get("pattern_abstract") or feat.get("pattern") or "")
                kaikki_hit = kaikki_gloss.get(lex_unvoc)
                raw_gloss = own_glosses.get((lex, pos_raw), feat.get("gloss", ""))
                camel_gloss = gloss_order.gloss(lex, upos, raw_gloss)
                gloss = camel_gloss or (kaikki_hit[0] if kaikki_hit else lex_unvoc)
                listed = kaikki_hit is not None or lex_unvoc in apertium_lemmas
                log_freq = lemma_logprobs.get(
                    (lex, upos), UNSEEN_BUT_LISTED_LOGPROB if listed else UNSEEN_LOGPROB
                )

                lkey = (lex, upos)
                lid = lemma_id_map.get(lkey)
                if lid is None:
                    lid = next_lemma_id
                    next_lemma_id += 1
                    lemma_id_map[lkey] = lid
                    lemma_by_unvoc.setdefault(lex_unvoc, lid)
                    # The gloss comes from Wiktionary only when CAMeL has none.
                    mask = bits["camel-morph-msa-v1.0"]
                    if kaikki_hit and not camel_gloss:
                        mask |= bits["kaikki-ar"]
                    lemma_batch.append(
                        (
                            lid,
                            lex,
                            lex_unvoc,
                            upos,
                            gloss,
                            root,
                            pattern,
                            log_freq,
                            None,
                            None,
                            mask,
                        )
                    )

                if pos_raw == "adj_comp":
                    elatives.add(lid)

                bw = feat.get("bw", "")
                num_val = feat.get("num", "na")
                is_broken = (
                    1
                    if (
                        upos == "NOUN"
                        and num_val in ("p", "b")
                        and "NSUFF_MASC_PL" not in bw
                        and "NSUFF_FEM_PL" not in bw
                    )
                    else 0
                )
                tags_str = format_unimorph_tags(tags)
                sk = (surf_norm, lid, cid, tags_str)
                if sk not in seen_stems:
                    seen_stems.add(sk)
                    stem_batch.append((surf_norm, voc, lid, cid, pattern, tags_str, is_broken, 0.0))

            elif section == "###TABLE AB###":
                parts = line.split()
                if len(parts) == 2 and parts[0] in p_cat_id and parts[1] in x_cat_id:
                    ab_pairs.append((p_cat_id[parts[0]], x_cat_id[parts[1]]))

            elif section == "###TABLE BC###":
                parts = line.split()
                if len(parts) == 2 and parts[0] in x_cat_id and parts[1] in s_cat_id:
                    bc_pairs.append((x_cat_id[parts[0]], s_cat_id[parts[1]]))

            elif section == "###TABLE AC###":
                parts = line.split()
                if len(parts) == 2 and parts[0] in p_cat_id and parts[1] in s_cat_id:
                    ac_pairs.append((p_cat_id[parts[0]], s_cat_id[parts[1]]))

    print(
        f"[ar] CAMeL parsed: {len(lemma_batch)} lemmas, {len(affix_rows)} affixes "
        f"({len(p_cat_id)} P-cats, {len(s_cat_id)} S-cats), {len(stem_batch)} stems ({len(x_cat_id)} X-cats)"
    )

    conn.executemany(
        "INSERT INTO lemmas (id, lemma, lemma_unvocalized, pos, gloss, root, pattern, log_freq, "
        "vocalized, translit, source_mask) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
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

    # 3b. Medieval dictionary articles, by root
    for title, count in add_classical_articles(conn, downloaded["classical-arabic"].path).items():
        print(f"[ar] {title}: {count} roots")

    # 3c. Verbal nouns, participles and verb vowels for traditional morphology
    print(f"[ar] sarf: {add_sarf(conn, downloaded['kaikki-ar'].path, elatives)}")

    # 4. Pack AB, BC, AC compatibility bitsets
    ab_blob = _pack_bitset(len(p_cat_id), len(x_cat_id), ab_pairs)
    bc_blob = _pack_bitset(len(x_cat_id), len(s_cat_id), bc_pairs)
    ac_blob = _pack_bitset(len(p_cat_id), len(s_cat_id), ac_pairs)
    conn.executemany(
        "INSERT INTO arabic_compat (matrix_name, rows, cols, bitset_blob) VALUES (?, ?, ?, ?)",
        [
            ("AB", len(p_cat_id), len(x_cat_id), ab_blob),
            ("BC", len(x_cat_id), len(s_cat_id), bc_blob),
            ("AC", len(p_cat_id), len(s_cat_id), ac_blob),
        ],
    )
    print(
        f"[ar] Packed compatibility bitsets: AB={len(ab_blob)}B ({len(ab_pairs)} pairs), "
        f"BC={len(bc_blob)}B ({len(bc_pairs)} pairs), AC={len(ac_blob)}B ({len(ac_pairs)} pairs)"
    )

    # 5. Populate high-frequency inflected cache in morph_forms from UniMorph ara
    print("[ar] Ingesting UniMorph ara high-frequency cache ...")
    um_forms: list[tuple[str, int, str, str, float]] = []
    seen_um: set[tuple[str, int]] = set()
    with downloaded["unimorph-ara"].path.open("r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or "\t" not in line:
                continue
            parts = line.split("\t")
            if len(parts) < 3:
                continue
            lemma_raw, form_raw, raw_tags = parts[0].strip(), parts[1].strip(), parts[2].strip()
            lemma_norm = normalize_arabic(lemma_raw)
            form_norm = normalize_arabic(form_raw)
            lid = lemma_by_unvoc.get(lemma_norm)
            if lid is None or not form_norm or (form_norm, lid) in seen_um:
                continue
            tags = normalize_unimorph_tags(raw_tags)
            if not tags:
                continue
            seen_um.add((form_norm, lid))
            um_forms.append(
                (form_norm, lid, format_unimorph_tags(tags), "", 0.1, bits["unimorph-ara"])
            )
            if len(um_forms) >= 25_000:
                break

    conn.executemany(
        "INSERT INTO morph_forms (surface_norm, lemma_id, unimorph_tags, morphemes_json, score_prior, source_mask) "
        "VALUES (?, ?, ?, ?, ?, ?)",
        um_forms,
    )
    print(f"[ar] Inserted {len(um_forms)} cached UniMorph ara forms.")

    # 6. Write pack_meta and finalize SQLite
    ds_list = list(downloaded.values())
    write_pack_meta(
        conn,
        lang="ar",
        pack_version=PACK_VERSION,
        datasets=[ds.to_manifest_dict() for ds in ds_list],
        licenses_summary=summarize_licenses(ds_list),
        built_at=built_at,
    )
    vocalize_bin = VOCALIZE_DIR / "vocalize.bin"
    vocalize_meta = json.loads((VOCALIZE_DIR / "vocalize_meta.json").read_text(encoding="utf-8"))
    if sha256_file(vocalize_bin) != vocalize_meta["sha256"]:
        raise RuntimeError(
            f"{vocalize_bin} does not match vocalize_meta.json: rerun data_pipeline.vocalize.export"
        )
    conn.execute(
        "INSERT OR REPLACE INTO pack_meta (key, value) VALUES (?, ?)",
        ("vocalize", json.dumps(vocalize_meta["pack_meta"], sort_keys=True)),
    )
    conn.commit()
    shutil.copyfile(vocalize_bin, pack_dir / "vocalize.bin")
    stage_syntax(conn, pack_dir, "ar")
    finalize_db(conn)

    # 7. Compile stems.fst (normalized Arabic stem -> first arabic_stems.id)
    print("[ar] Compiling stems.fst ...")
    stem_fst_rows = conn.execute(
        "SELECT surface_norm, MIN(id) FROM arabic_stems GROUP BY surface_norm"
    ).fetchall()
    n_stems = compile_fst_map(stem_fst_rows, pack_dir / "stems.fst")
    print(f"[ar] stems.fst compiled ({n_stems} keys).")

    # 8. Compile surface.fst (normalized surface from morph_forms + lemmas -> row id)
    print("[ar] Compiling surface.fst ...")
    surf_fst_rows = conn.execute(
        "SELECT surface_norm, MIN(id) FROM morph_forms GROUP BY surface_norm"
    ).fetchall()
    if not surf_fst_rows:
        surf_fst_rows = conn.execute(
            "SELECT lemma_unvocalized, MIN(id) FROM lemmas WHERE lemma_unvocalized IS NOT NULL GROUP BY lemma_unvocalized"
        ).fetchall()
    n_surf = compile_fst_map(surf_fst_rows, pack_dir / "surface.fst")
    print(f"[ar] surface.fst compiled ({n_surf} keys).")

    conn.close()

    # 9. Write LICENSE-ar.txt and manifest.json
    write_pack_license_and_manifest(
        pack_dir,
        lang="ar",
        pack_version=PACK_VERSION,
        datasets=ds_list,
        built_at=built_at,
    )
    total_mb = sum(p.stat().st_size for p in pack_dir.rglob("*") if p.is_file()) / (1024 * 1024)
    print(f"[ar] Pack ready at {pack_dir} ({total_mb:.2f} MB)")
    return pack_dir
