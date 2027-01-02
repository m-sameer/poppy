"""Persian (fa) offline pack builder.

Ingests:
- Kaikki.org Persian Wiktionary (CC BY-SA 4.0 / GFDL)
- Hazm verbs.dat & words.dat (MIT)
- UniMorph fas (CC BY-SA 3.0)
- Apertium apertium-pes monodix (GPL-3.0)

Outputs packs/fa.pack/.
"""

from __future__ import annotations

import gzip
import json
import math
import re
import xml.etree.ElementTree as ET
from collections import Counter
from datetime import UTC, datetime
from pathlib import Path

from data_pipeline.common.download import (
    DatasetSpec,
    DownloadedDataset,
    download_dataset,
    summarize_licenses,
)
from data_pipeline.common.fst_compile import compile_fst_map
from data_pipeline.common.pack_io import write_pack_license_and_manifest
from data_pipeline.common.provenance import romanizations, source_bits, vocalized_headword
from data_pipeline.common.schema_sql import finalize_db, init_db, write_pack_meta
from data_pipeline.common.unimorph_map import (
    format_unimorph_tags,
    infer_upos_from_unimorph,
    map_wiktionary_pos,
    normalize_unimorph_tags,
)
from data_pipeline.syntax.download import treebank_specs
from data_pipeline.syntax.stage import stage_syntax

PACK_VERSION = "0.1.0"

FA_DATASETS = [
    DatasetSpec(
        id="kaikki-fa",
        name="Kaikki.org Persian Wiktionary (wiktextract)",
        lang="fa",
        url="https://kaikki.org/dictionary/Persian/kaikki.org-dictionary-Persian.jsonl.gz",
        filename="kaikki.org-dictionary-Persian.jsonl.gz",
        license="CC BY-SA 4.0 / GFDL",
        attribution="Wiktionary contributors via Kaikki.org (Tatu Ylonen, wiktextract)",
        pinned_ref="kaikki.org-rolling-2026",
    ),
    DatasetSpec(
        id="hazm-verbs",
        name="Hazm Persian Verb Stems (verbs.dat)",
        lang="fa",
        url="https://raw.githubusercontent.com/roshan-research/hazm/a399c8293c5165544aaef76ead78bda9f4275888/hazm/data/verbs.dat",
        filename="hazm_verbs.dat",
        license="MIT",
        attribution="Roshan Research / Sobhe (roshan-research/hazm)",
        pinned_ref="a399c8293c5165544aaef76ead78bda9f4275888",
    ),
    DatasetSpec(
        id="hazm-words",
        name="Hazm Persian Word Frequency Lexicon (words.dat)",
        lang="fa",
        url="https://raw.githubusercontent.com/roshan-research/hazm/a399c8293c5165544aaef76ead78bda9f4275888/hazm/data/words.dat",
        filename="hazm_words.dat",
        license="MIT",
        attribution="Roshan Research / Sobhe (roshan-research/hazm)",
        pinned_ref="a399c8293c5165544aaef76ead78bda9f4275888",
    ),
    DatasetSpec(
        id="unimorph-fas",
        name="UniMorph Persian (fas)",
        lang="fa",
        url="https://raw.githubusercontent.com/unimorph/fas/b0e4f832b6ffe5fc2457b8549c02525955b2ff97/fas",
        filename="unimorph_fas.tsv",
        license="CC BY-SA 3.0",
        attribution="UniMorph Project (unimorph/fas)",
        pinned_ref="b0e4f832b6ffe5fc2457b8549c02525955b2ff97",
    ),
    DatasetSpec(
        id="apertium-pes",
        name="Apertium Persian Monodix (apertium-pes)",
        lang="fa",
        url="https://raw.githubusercontent.com/apertium/apertium-pes/16757db6a56aca9ab8b7c9391ebbaf8c1f939604/apertium-pes.pes.dix",
        filename="apertium-pes.pes.dix",
        license="GPL-3.0",
        attribution="Apertium Project (apertium/apertium-pes)",
        pinned_ref="16757db6a56aca9ab8b7c9391ebbaf8c1f939604",
    ),
    # Trained the committed sentence-link parser (data_pipeline/syntax/). Last, because the position
    # of a dataset is its bit in source masks.
    *treebank_specs("fa"),
]

DIACRITICS_RE = re.compile(r"[\u064B-\u065F\u0670\u0640]")
FA_WORD_RE = re.compile(r"^[\u0600-\u06FF\u200C]+$")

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
    # Special stem codes for Persian verb past/present stems in stems.fst
    "VERB_PST_STEM": 101,
    "VERB_PRS_STEM": 102,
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

LIGHT_VERBS = {
    "کردن",
    "شدن",
    "دادن",
    "گرفتن",
    "داشتن",
    "زدن",
    "آمدن",
    "آوردن",
    "بردن",
    "یافتن",
    "نمودن",
    "ساختن",
    "کشیدن",
    "خوردن",
    "رفتن",
    "گذاشتن",
    "فرمودن",
}


def normalize_fa(text: str) -> str:
    """Normalize Arabic presentation forms to standard Persian (SPEC.md §4.3)."""
    text = DIACRITICS_RE.sub("", text)
    return (
        text.replace("\u0643", "\u06a9")  # ك -> ک
        .replace("\u064a", "\u06cc")  # ي -> ی
        .replace("\u0649", "\u06cc")  # ى -> ی
        .replace("\u06c0", "\u0647\u200c\u06cc")  # ۀ -> ه‌ی
        .replace("\u0629", "\u0647")  # ة -> ه
        .strip()
    )


def strip_zwnj(text: str) -> str:
    return text.replace("\u200c", "")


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


def _parse_hazm_words(path: Path) -> dict[str, tuple[int, str]]:
    """Parse Hazm words.dat -> {normalized_word: (freq, pos_str)}."""
    out: dict[str, tuple[int, str]] = {}
    with path.open("r", encoding="utf-8") as f:
        for raw in f:
            parts = raw.strip().split("\t")
            if len(parts) < 3:
                continue
            word = normalize_fa(parts[0])
            if not word or " " in word or not FA_WORD_RE.match(word):
                continue
            try:
                freq = int(parts[1])
            except ValueError:
                freq = 0
            pos_raw = parts[2].split(",")[0].strip().upper()
            upos = {
                "N": "NOUN",
                "AJ": "ADJ",
                "AJe": "ADJ",
                "V": "VERB",
                "ADV": "ADV",
                "PRO": "PRON",
                "P": "ADP",
                "CONJ": "CONJ",
                "DET": "DET",
                "NUM": "NUM",
            }.get(pos_raw, "NOUN")
            prev = out.get(word)
            if prev is None or freq > prev[0]:
                out[word] = (freq, upos)
    return out


def _parse_hazm_verbs(path: Path) -> list[tuple[str, str, str]]:
    """Parse Hazm verbs.dat -> list of (infinitive, past_stem, present_stem)."""
    verbs: list[tuple[str, str, str]] = []
    with path.open("r", encoding="utf-8") as f:
        for raw in f:
            line = raw.strip()
            if not line or "#" not in line:
                continue
            past_raw, pres_raw = line.split("#", 1)
            past = normalize_fa(past_raw)
            if not past:
                # "#هست": هستن "to be" has a present only.
                pres = normalize_fa(pres_raw)
                verbs.append((pres + "ن", "", pres))
                continue
            if not past or " " in past or not FA_WORD_RE.match(past):
                continue
            inf = past + "ن" if not past.endswith("ن") else past
            for pres_alt in pres_raw.split(" یا "):
                pres = normalize_fa(pres_alt)
                if pres and " " not in pres and FA_WORD_RE.match(pres):
                    verbs.append((inf, past, pres))
    return verbs


def _parse_apertium_pes_lemmas(path: Path) -> list[tuple[str, str]]:
    """Extract (lemma, upos) pairs from Apertium apertium-pes.pes.dix."""
    out: list[tuple[str, str]] = []
    seen: set[tuple[str, str]] = set()
    try:
        tree = ET.parse(path)
    except ET.ParseError:
        return out
    root = tree.getroot()
    for elem in root.iter("e"):
        lm = elem.attrib.get("lm")
        if not lm:
            continue
        word = normalize_fa(lm)
        if not word or " " in word or not FA_WORD_RE.match(word):
            continue
        par = elem.find("par")
        par_n = par.attrib.get("n", "") if par is not None else ""
        if "__vblex" in par_n or "__vbser" in par_n or "__vbmod" in par_n:
            upos = "VERB"
        elif "__adj" in par_n:
            upos = "ADJ"
        elif "__adv" in par_n:
            upos = "ADV"
        elif "__prn" in par_n:
            upos = "PRON"
        elif "__pr" in par_n:
            upos = "ADP"
        elif "__cnj" in par_n:
            upos = "CONJ"
        elif "__n" in par_n:
            upos = "NOUN"
        else:
            continue
        k = (word, upos)
        if k not in seen:
            seen.add(k)
            out.append(k)
    return out


def _usually_past(path: Path) -> set[str]:
    """Words that the training split of the Persian treebank mostly uses as the bare past of a verb.

    The treebank's base form of a verb is its past stem, so کند "does" (base کرد) is not one."""
    balance: Counter[str] = Counter()
    with path.open(encoding="utf-8") as f:
        for line in f:
            fields = line.split("\t")
            if len(fields) == 10 and fields[0].isdigit():
                balance[normalize_fa(fields[1])] += (
                    1 if fields[3] in ("VERB", "AUX") and fields[2] == fields[1] else -1
                )
    return {word for word, count in balance.items() if count > 0}


def build_fa_pack(packs_root: Path, cache_dir: Path | None = None) -> Path:
    """Download datasets and compile packs/fa.pack/."""
    pack_dir = packs_root / "fa.pack"
    pack_dir.mkdir(parents=True, exist_ok=True)
    built_at = datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")

    downloaded: dict[str, DownloadedDataset] = {}
    for spec in FA_DATASETS:
        downloaded[spec.id] = download_dataset(spec, cache_dir=cache_dir)

    # 1. Load Hazm frequency lexicon & verb stems
    print("[fa] Parsing Hazm words.dat & verbs.dat ...")
    hazm_words = _parse_hazm_words(downloaded["hazm-words"].path)
    hazm_verbs = _parse_hazm_verbs(downloaded["hazm-verbs"].path)
    print(f"[fa] Hazm loaded: {len(hazm_words)} words, {len(hazm_verbs)} verb stem pairs.")

    db_path = pack_dir / "lexicon.db"
    conn = init_db(db_path)

    # Keyed by (lemma_norm, upos) -> (lemma_id, gloss, log_freq)
    lemma_map: dict[tuple[str, str], tuple[int, str, float]] = {}
    lemma_by_word: dict[str, list[tuple[int, str, str]]] = {}
    lemma_batch: list[tuple] = []
    mwe_rows: list[tuple[str, str, str, str, str]] = []
    seen_mwe: set[tuple[str, str]] = set()
    next_lemma_id = 1
    # Readings sharing one spelling and POS but not one etymology (e.g. گل gol "flower" and گل gel "clay").
    # They get their own lemma row and citation form; inflected forms stay with the first.
    homographs: list[tuple[str, str, int]] = []
    seen_etymologies: dict[tuple[str, str], set[object]] = {}
    lemma_sources: dict[int, int] = {}
    bits = source_bits(downloaded)

    def register_lemma(
        word: str,
        upos: str,
        gloss: str,
        source: int,
        freq_boost: float = 0.0,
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
        hz = hazm_words.get(word) or hazm_words.get(strip_zwnj(word))
        base_lf = -8.0
        if hz and hz[0] > 0:
            # Map raw corpus frequency to roughly [-8.0, -1.0]
            base_lf = max(-8.0, min(-1.0, -10.5 + math.log10(hz[0] + 1)))
        # Later etymologies rank just below the first, in dictionary order.
        log_freq = round(base_lf + freq_boost - 0.3 * len(seen), 3)
        seen.add(etymology)
        lid = next_lemma_id
        next_lemma_id += 1
        unvoc = strip_zwnj(word)
        lemma_sources[lid] = source
        lemma_batch.append(
            (lid, word, unvoc, upos, gloss, None, None, log_freq, vocalized, translit)
        )
        if is_homograph:
            homographs.append((word, upos, lid))
            return lid
        lemma_map[key] = (lid, gloss, log_freq)
        lemma_by_word.setdefault(word, []).append((lid, upos, gloss))
        if unvoc != word:
            lemma_by_word.setdefault(unvoc, []).append((lid, upos, gloss))
        return lid

    # 2. Stream Kaikki Persian Wiktionary
    print("[fa] Streaming Kaikki Persian Wiktionary ...")
    with gzip.open(downloaded["kaikki-fa"].path, "rt", encoding="utf-8") as f:
        for line in f:
            if not line.strip():
                continue
            try:
                entry = json.loads(line)
            except json.JSONDecodeError:
                continue
            raw_word = (entry.get("word") or "").strip()
            if not raw_word:
                continue
            word = normalize_fa(raw_word)
            upos = map_wiktionary_pos(entry.get("pos") or "")
            if upos not in ALLOWED_POS:
                continue
            if _is_form_of_only(entry):
                continue
            gloss = _extract_gloss(entry)
            if not gloss:
                continue

            # Capture 2-word light-verb MWEs (e.g. انجام دادن, شروع کردن)
            if " " in word:
                parts = word.split()
                if len(parts) == 2 and parts[1] in LIGHT_VERBS and FA_WORD_RE.match(parts[0]):
                    mk = (strip_zwnj(parts[0]), parts[1])
                    if mk not in seen_mwe:
                        seen_mwe.add(mk)
                        mwe_rows.append((mk[0], parts[1], f"{parts[0]} {parts[1]}", gloss, "VERB"))
                continue

            if not FA_WORD_RE.match(word):
                continue
            n_senses = len(entry.get("senses") or [])
            # Wiktionary lists Classical first, then Iranian; show the modern Iranian one.
            readings = romanizations(entry)
            register_lemma(
                word,
                upos,
                gloss,
                bits["kaikki-fa"],
                freq_boost=min(1.5, 0.3 * math.log1p(n_senses)),
                etymology=entry.get("etymology_number") or 1,
                vocalized=vocalized_headword(entry),
                translit=readings[-1] if readings else None,
            )

    print(f"[fa] Kaikki yielded {len(lemma_batch)} lemmas and {len(mwe_rows)} light-verb MWEs.")

    # 3. Supplement with Hazm verbs, high-frequency Hazm words, and Apertium lemmas
    verb_stems: list[tuple[str, int, str]] = []  # (stem, lemma_id, "PST" | "PRS")
    for inf, past, pres in hazm_verbs:
        lid = register_lemma(inf, "VERB", inf, bits["hazm-verbs"])
        if past:
            verb_stems.append((past, lid, "PST"))
        verb_stems.append((pres, lid, "PRS"))

    # Add top Hazm words not in Kaikki (with frequency >= 500) so stems.fst has broad coverage
    for word, (freq, upos) in hazm_words.items():
        if freq >= 500 and word not in lemma_by_word:
            register_lemma(word, upos, word, bits["hazm-words"])

    apertium_lemmas = _parse_apertium_pes_lemmas(downloaded["apertium-pes"].path)
    for word, upos in apertium_lemmas:
        if (word, upos) not in lemma_map and word not in lemma_by_word:
            register_lemma(word, upos, word, bits["apertium-pes"])

    print(f"[fa] Total lemmas after Hazm + Apertium merge: {len(lemma_batch)}")

    # 4. Ingest UniMorph fas (both single-word inflections & 2-word light-verb MWEs)
    best_form: dict[tuple[str, int, str], tuple[str, float]] = {}

    form_sources: dict[tuple[str, int, str], int] = {}

    def add_form(
        surface: str, lid: int, tags: list[str], morph_json: str, prior: float, source: int
    ) -> None:
        tags_str = format_unimorph_tags(tags)
        if not tags_str:
            return
        for variant in {surface, strip_zwnj(surface)}:
            if not variant:
                continue
            k = (variant, lid, tags_str)
            form_sources[k] = form_sources.get(k, 0) | source
            prev = best_form.get(k)
            if prev is None or prior > prev[1]:
                best_form[k] = (morph_json, prior)

    # Citation forms
    for (word, upos), (lid, _gloss, _lf) in lemma_map.items():
        add_form(word, lid, _default_tags_for_pos(upos), "", 0.35, lemma_sources[lid])
    for word, upos, lid in homographs:
        add_form(word, lid, _default_tags_for_pos(upos), "", 0.35, lemma_sources[lid])

    um_forms = 0
    with downloaded["unimorph-fas"].path.open("r", encoding="utf-8") as f:
        for raw in f:
            line = raw.strip()
            if not line or "\t" not in line:
                continue
            parts = line.split("\t")
            if len(parts) < 3:
                continue
            lemma = normalize_fa(parts[0])
            surface = normalize_fa(parts[1])
            tags = normalize_unimorph_tags(parts[2])
            if not lemma or not surface or not tags:
                continue
            # Light-verb MWEs in UniMorph fas (e.g. "انجام دادن")
            if " " in lemma:
                lparts = lemma.split()
                if len(lparts) == 2 and lparts[1] in LIGHT_VERBS and FA_WORD_RE.match(lparts[0]):
                    mk = (strip_zwnj(lparts[0]), lparts[1])
                    if mk not in seen_mwe:
                        seen_mwe.add(mk)
                        mwe_rows.append(
                            (
                                mk[0],
                                lparts[1],
                                f"{lparts[0]} {lparts[1]}",
                                f"{lparts[0]} ({lparts[1]})",
                                "VERB",
                            )
                        )
                continue
            if " " in surface or not FA_WORD_RE.match(surface):
                continue
            upos = infer_upos_from_unimorph(tags)
            info = lemma_map.get((lemma, upos))
            if info is None:
                cands = lemma_by_word.get(lemma)
                if not cands:
                    continue
                lid = cands[0][0]
            else:
                lid = info[0]
            add_form(surface, lid, tags, "", 0.45, bits["unimorph-fas"])
            um_forms += 1

    # A bare past stem can also be another word, which the engine shows first (مرد "man"). Where the
    # past is the usual reading (دید "saw"), it is listed with a prior above any other's.
    usually_past = _usually_past(downloaded["ud-fa-perdt-train"].path)
    for stem, lid, kind in verb_stems:
        if kind == "PST" and stem in usually_past:
            add_form(stem, lid, ["V", "PST", "3", "SG"], "", 2.5, bits["ud-fa-perdt-train"])

    conn.executemany(
        "INSERT INTO lemmas (id, lemma, lemma_unvocalized, pos, gloss, root, pattern, log_freq, "
        "vocalized, translit, source_mask) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        [(*row, lemma_sources[row[0]]) for row in lemma_batch],
    )
    if mwe_rows:
        conn.executemany(
            "INSERT INTO mwe_patterns (head_norm, partner_lemma, combined_lemma, gloss, pos) "
            "VALUES (?, ?, ?, ?, ?)",
            mwe_rows,
        )

    form_batch = [
        (surface, lid, tags_str, morph_json, prior, form_sources[(surface, lid, tags_str)])
        for (surface, lid, tags_str), (morph_json, prior) in best_form.items()
    ]
    print(
        f"[fa] Inserting {len(form_batch)} morph_forms ({um_forms} UniMorph) and {len(mwe_rows)} MWEs ..."
    )
    conn.executemany(
        "INSERT INTO morph_forms (surface_norm, lemma_id, unimorph_tags, morphemes_json, score_prior, source_mask) "
        "VALUES (?, ?, ?, ?, ?, ?)",
        form_batch,
    )

    ds_list = list(downloaded.values())
    write_pack_meta(
        conn,
        lang="fa",
        pack_version=PACK_VERSION,
        datasets=[ds.to_manifest_dict() for ds in ds_list],
        licenses_summary=summarize_licenses(ds_list),
        built_at=built_at,
    )
    stage_syntax(conn, pack_dir, "fa")
    finalize_db(conn)

    # 5. Compile surface.fst
    print("[fa] Compiling surface.fst ...")
    surface_rows = conn.execute(
        "SELECT surface_norm, MIN(id) FROM morph_forms GROUP BY surface_norm"
    ).fetchall()
    n_surf = compile_fst_map(surface_rows, pack_dir / "surface.fst")
    print(f"[fa] surface.fst compiled ({n_surf} keys).")

    # 6. Compile stems.fst:
    # - Normal stems: stem -> (lemma_id << 8) | pos_code
    # - Verb past stems: "VP:" + past_stem -> (lemma_id << 8) | 101
    # - Verb present stems: "VR:" + pres_stem -> (lemma_id << 8) | 102
    print("[fa] Compiling stems.fst ...")
    stem_entries: list[tuple[str, int]] = []
    pos_priority = {"NOUN": 0, "ADJ": 1, "VERB": 2, "ADV": 3}
    stem_best: dict[str, tuple[int, int]] = {}
    for (word, upos), (lid, _gloss, _lf) in lemma_map.items():
        code = POS_TO_CODE.get(upos, 1)
        packed = (lid << 8) | code
        prio = pos_priority.get(upos, 9)
        for variant in {word, strip_zwnj(word)}:
            if not variant:
                continue
            prev = stem_best.get(variant)
            if prev is None or prio < prev[0]:
                stem_best[variant] = (prio, packed)

    for stem, (_prio, packed) in stem_best.items():
        stem_entries.append((stem, packed))

    # Add namespaced Persian verb past/present stems from Hazm verbs.dat
    for stem, lid, kind in verb_stems:
        pfx = "VP:" if kind == "PST" else "VR:"
        code = POS_TO_CODE["VERB_PST_STEM"] if kind == "PST" else POS_TO_CODE["VERB_PRS_STEM"]
        packed = (lid << 8) | code
        for variant in {stem, strip_zwnj(stem)}:
            if variant:
                stem_entries.append((pfx + variant, packed))

    n_stems = compile_fst_map(stem_entries, pack_dir / "stems.fst")
    print(f"[fa] stems.fst compiled ({n_stems} keys).")

    conn.close()

    write_pack_license_and_manifest(
        pack_dir,
        lang="fa",
        pack_version=PACK_VERSION,
        datasets=ds_list,
        built_at=built_at,
    )
    total_mb = sum(p.stat().st_size for p in pack_dir.rglob("*") if p.is_file()) / (1024 * 1024)
    print(f"[fa] Pack ready at {pack_dir} ({total_mb:.2f} MB)")
    return pack_dir
