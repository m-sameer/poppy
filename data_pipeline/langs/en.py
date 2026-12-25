"""English (en) offline pack builder.

Ingests:
- Kaikki.org English Wiktionary (CC BY-SA 4.0 / GFDL)
- UniMorph eng (CC BY-SA 3.0)

Outputs packs/en.pack/ (< 40 MB).
"""

from __future__ import annotations

import gzip
import json
import math
import re
from collections import Counter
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
from data_pipeline.common.provenance import source_bits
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

EN_DATASETS = [
    DatasetSpec(
        id="unimorph-eng",
        name="UniMorph English (eng)",
        lang="en",
        url="https://raw.githubusercontent.com/unimorph/eng/66e0e9e8e2dcd196da081a25a48e5c1fe3d8b49b/eng",
        filename="unimorph_eng.tsv",
        license="CC BY-SA 3.0",
        attribution="UniMorph Project (unimorph/eng)",
        pinned_ref="66e0e9e8e2dcd196da081a25a48e5c1fe3d8b49b",
    ),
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
    # Trained the committed sentence-link parser (data_pipeline/syntax/). Last, because the position
    # of a dataset is its bit in source masks.
    *treebank_specs("en"),
]

VALID_EN_WORD_RE = re.compile(r"^[A-Za-z][A-Za-z'-]{0,35}$")

# Classes that the pack does not tell apart.
TREEBANK_CLASSES = {"AUX": "VERB", "SCONJ": "CONJ", "CCONJ": "CONJ"}

# Wiktionary's labels on inflected words -> UniMorph, in the order UniMorph writes them.
FORM_LABELS = [
    ("present", "PRS"),
    ("past", "PST"),
    ("first-person", "1"),
    ("second-person", "2"),
    ("third-person", "3"),
    ("singular", "SG"),
    ("plural", "PL"),
]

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

SKIP_SENSE_TAGS = {
    "obsolete",
    "archaic",
    "misspelling",
    "eye-dialect",
    "pronunciation-spelling",
    "dated",
    "historical",
    "dialectal",
    "nonstandard",
}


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


def _treebank_words(path: Path) -> dict[str, tuple[str, str]]:
    """Words seen more than once in the training split of the English treebank, each with the
    base word and class it has most often there: saw -> (see, VERB)."""
    counts: dict[str, Counter[tuple[str, str]]] = {}
    with path.open(encoding="utf-8") as f:
        for line in f:
            fields = line.split("\t")
            if len(fields) == 10 and fields[0].isdigit():
                upos = TREEBANK_CLASSES.get(fields[3], fields[3])
                counts.setdefault(fields[1].lower(), Counter())[fields[2].lower(), upos] += 1
    return {word: c.most_common(1)[0][0] for word, c in counts.items() if c.total() > 1}


def _has_own_meaning(entry: dict, upos: str) -> bool:
    """Whether an entry that opens with "plural of ..." or "comparative of ..." is also a word of
    its own: people, better, times. Verb forms are not: the further senses of "is" and "could"
    are uses of "be" and "can"."""
    return upos != "VERB" and any(
        sense.get("glosses") and not sense.get("form_of") and not SKIP_SENSE_TAGS & set(sense.get("tags") or [])
        for sense in entry.get("senses") or []
    )


def _inflected_form(entry: dict, upos: str) -> tuple[str, list[str]] | None:
    """Base word and tags of an entry that only inflects another word: these -> this, plural."""
    for sense in entry.get("senses") or []:
        base = ((sense.get("form_of") or [{}])[0].get("word") or "").lower()
        labels = set(sense.get("tags") or [])
        # chicken "plural of chick" is dialect, sheet for a ruder word a euphemism
        if not VALID_EN_WORD_RE.match(base) or labels & (SKIP_SENSE_TAGS | {"slang", "euphemistic"}):
            continue
        tags = _default_tags_for_pos(upos)[:1]
        tags += [tag for label, tag in FORM_LABELS if label in labels]
        return base, tags
    return None


def _is_only_archaic_or_rare(entry: dict) -> bool:
    senses = entry.get("senses") or []
    if not senses:
        return True
    for s in senses:
        if s.get("form_of") or s.get("alt_of"):
            continue
        tags = {str(t).lower() for t in (s.get("tags") or [])}
        if not (tags & SKIP_SENSE_TAGS):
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


def _segment_en_inflection(
    surface: str, lemma: str, upos: str, gloss: str, tags: list[str]
) -> list[dict[str, str]]:
    """Build a pre-segmented morpheme list for an inflected English form."""
    short_gloss = gloss.split(",")[0].split(";")[0].strip()[:32] or lemma
    tag_set = set(tags)
    low_s = surface.lower()
    low_l = lemma.lower()

    if low_s == low_l:
        return [{"type": "Stem", "surface": surface, "gloss": short_gloss}]

    if upos == "VERB":
        if "V.PTCP" in tag_set and "PRS" in tag_set and low_s.endswith("ing") and len(low_s) > 4:
            return [
                {"type": "Stem", "surface": surface[:-3], "gloss": short_gloss},
                {"type": "Suffix", "surface": surface[-3:], "gloss": "PRS.PTCP"},
            ]
        if "PST" in tag_set:
            if low_s.endswith("ed") and len(low_s) > 4 and low_s.startswith(low_l[: min(2, len(low_l))]):
                return [
                    {"type": "Stem", "surface": surface[:-2], "gloss": short_gloss},
                    {"type": "Suffix", "surface": surface[-2:], "gloss": "PST"},
                ]
            # Irregular / suppletive past (e.g. brought, went, ate)
            return [{"type": "Stem", "surface": surface, "gloss": f"{short_gloss} (PST)"}]
        if "3" in tag_set and "SG" in tag_set and "PRS" in tag_set:
            if low_s.endswith("es") and (low_s == low_l + "es" or (low_l.endswith("y") and low_s.endswith("ies"))):
                return [
                    {"type": "Stem", "surface": surface[:-2], "gloss": short_gloss},
                    {"type": "Suffix", "surface": surface[-2:], "gloss": "3SG.PRS"},
                ]
            if low_s.endswith("s") and len(low_s) > 2:
                return [
                    {"type": "Stem", "surface": surface[:-1], "gloss": short_gloss},
                    {"type": "Suffix", "surface": surface[-1:], "gloss": "3SG.PRS"},
                ]

    if upos == "ADJ":
        if "SPRL" in tag_set and low_s.endswith("est") and len(low_s) > 4:
            return [
                {"type": "Stem", "surface": surface[:-3], "gloss": short_gloss},
                {"type": "Suffix", "surface": surface[-3:], "gloss": "SPRL"},
            ]
        if "CMPR" in tag_set and low_s.endswith("er") and len(low_s) > 3:
            return [
                {"type": "Stem", "surface": surface[:-2], "gloss": short_gloss},
                {"type": "Suffix", "surface": surface[-2:], "gloss": "CMPR"},
            ]

    if upos == "NOUN" and "PL" in tag_set:
        if low_s == low_l + "ren":
            return [
                {"type": "Stem", "surface": surface[:-3], "gloss": short_gloss},
                {"type": "Suffix", "surface": surface[-3:], "gloss": "PL"},
            ]
        if low_s.endswith("es") and (low_s == low_l + "es" or (low_l.endswith("y") and low_s.endswith("ies"))):
            return [
                {"type": "Stem", "surface": surface[:-2], "gloss": short_gloss},
                {"type": "Suffix", "surface": surface[-2:], "gloss": "PL"},
            ]
        if low_s.endswith("s") and len(low_s) > 2:
            return [
                {"type": "Stem", "surface": surface[:-1], "gloss": short_gloss},
                {"type": "Suffix", "surface": surface[-1:], "gloss": "PL"},
            ]

    return [{"type": "Stem", "surface": surface, "gloss": short_gloss}]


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
    if upos == "AUX":
        return ["AUX"]
    return ["PART"]


def build_en_pack(packs_root: Path, cache_dir: Path | None = None) -> Path:
    """Download datasets and compile packs/en.pack/ (< 40 MB)."""
    pack_dir = packs_root / "en.pack"
    pack_dir.mkdir(parents=True, exist_ok=True)
    built_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    downloaded: dict[str, DownloadedDataset] = {}
    for spec in EN_DATASETS:
        downloaded[spec.id] = download_dataset(spec, cache_dir=cache_dir)

    # 1. Pre-scan UniMorph eng to know the core inflected lemma set and irregulars
    print("[en] Reading UniMorph eng paradigms ...")
    unimorph_entries: list[tuple[str, str, str, list[str]]] = []
    unimorph_lemmas: set[str] = set()
    irregular_lemmas: set[str] = set()
    with downloaded["unimorph-eng"].path.open("r", encoding="utf-8") as f:
        for raw in f:
            line = raw.strip()
            if not line or "\t" not in line:
                continue
            parts = line.split("\t")
            if len(parts) < 3:
                continue
            lemma, surface, raw_tags = parts[0].strip(), parts[1].strip(), parts[2].strip()
            if not lemma or not surface:
                continue
            if not VALID_EN_WORD_RE.match(lemma) or not VALID_EN_WORD_RE.match(surface):
                continue
            tags = normalize_unimorph_tags(raw_tags)
            if not tags:
                continue
            upos = infer_upos_from_unimorph(tags)
            if upos not in ALLOWED_POS:
                continue
            l_low, s_low = lemma.lower(), surface.lower()
            unimorph_entries.append((l_low, s_low, upos, tags))
            unimorph_lemmas.add(l_low)
            # Mark irregular verbs/nouns (stem changes or non-standard endings)
            if s_low != l_low and not (
                s_low.startswith(l_low) and s_low[len(l_low) :] in ("s", "es", "ed", "d", "ing")
            ):
                irregular_lemmas.add(l_low)

    print(
        f"[en] Loaded {len(unimorph_entries)} UniMorph entries across {len(unimorph_lemmas)} lemmas "
        f"({len(irregular_lemmas)} with irregular/alternating forms)."
    )

    db_path = pack_dir / "lexicon.db"
    conn = init_db(db_path)

    # 2. Stream Kaikki English Wiktionary and rank by lexical richness to stay < 40 MB
    print("[en] Streaming Kaikki English Wiktionary (gzip) ...")
    # Candidate tuple: (richness_score, word, upos, gloss, log_freq, extra_forms)
    candidates: dict[tuple[str, str], tuple[float, str, str, str, float, list[tuple[str, list[str], float]]]] = {}

    # Wiktionary's short entries for everyday words (because, also, their) rank low by richness,
    # so words the treebank attests are kept whatever their rank.
    everyday = _treebank_words(downloaded["ud-en-ewt-train"].path)
    inflected: list[tuple[str, str, str, list[str]]] = []  # surface, base, class, tags
    only_forms: set[tuple[str, str]] = set()
    usual_words: set[tuple[str, str]] = set()
    base_words = set(everyday.values())
    sense_counts: dict[tuple[str, str], int] = {}

    with gzip.open(downloaded["kaikki-en"].path, "rt", encoding="utf-8") as f:
        for line in f:
            if not line.strip():
                continue
            try:
                entry = json.loads(line)
            except json.JSONDecodeError:
                continue

            word = (entry.get("word") or "").strip()
            if not word or " " in word or not VALID_EN_WORD_RE.match(word):
                continue
            if word != word.lower():
                continue
            upos = map_wiktionary_pos(entry.get("pos") or "")
            if upos not in ALLOWED_POS:
                continue
            leads_with_form = bool((entry.get("senses") or [{}])[0].get("form_of"))
            if _is_form_of_only(entry) or (word in everyday and leads_with_form):
                # UniMorph covers nouns and regular verbs; am and these are only here.
                form = _inflected_form(entry, upos) if word in everyday else None
                if form:
                    inflected.append((word, form[0], upos, form[1]))
                is_spelling = any("standard" in (s.get("tags") or []) for s in entry.get("senses") or [])
                if not (word in everyday and (is_spelling or _has_own_meaning(entry, upos))):  # favorite
                    if form:
                        only_forms.add((word, upos))
                    continue
            elif _is_only_archaic_or_rare(entry):
                continue

            gloss = _extract_gloss(entry)
            if not gloss:
                continue

            key = (word, upos)
            # The first entry of a spelling stands for it, unless an everyday word has a far fuller
            # one: "duck" is the bird before it is a cave passage.
            is_fuller = key in base_words and len(entry["senses"]) >= 4 * sense_counts.get(key, 0)
            if key in candidates and not is_fuller:
                continue
            sense_counts[key] = len(entry["senses"])

            in_um = word in unimorph_lemmas
            is_irreg = word in irregular_lemmas
            n_senses = len(entry.get("senses") or [])
            has_sounds = 1.0 if entry.get("sounds") else 0.0
            has_etym = 1.0 if entry.get("etymology_text") else 0.0
            has_trans = 1.0 if entry.get("translations") else 0.0
            richness = (100.0 if word in everyday else 0.0) + (
                min(6.0, math.log1p(n_senses) * 2.0)
                + (2.5 if has_trans else 0.0)
                + (1.5 if has_sounds else 0.0)
                + (1.0 if has_etym else 0.0)
                + (1.5 if in_um else 0.0)
                + (2.0 if is_irreg else 0.0)
                - (1.5 if "-" in word else 0.0)
            )
            log_freq = round(
                -7.5 + (1.5 if in_um else 0.0) + min(3.5, math.log1p(n_senses)),
                3,
            )

            base, usual = everyday.get(word, ("", ""))
            if usual == upos and (base == word or upos in ("PRON", "DET")):  # her: base "she"
                usual_words.add(key)

            extra_forms: list[tuple[str, list[str], float]] = []
            for form_obj in entry.get("forms") or []:
                f_str = (form_obj.get("form") or "").strip().lower()
                if not f_str or " " in f_str or not VALID_EN_WORD_RE.match(f_str):
                    continue
                ftags = {str(t).lower() for t in (form_obj.get("tags") or [])}
                if upos == "ADJ" and "comparative" in ftags:
                    extra_forms.append((f_str, ["ADJ", "CMPR"], 0.45))
                elif upos == "ADJ" and "superlative" in ftags:
                    extra_forms.append((f_str, ["ADJ", "SPRL"], 0.45))
                elif upos == "NOUN" and "plural" in ftags and f_str != word:
                    extra_forms.append((f_str, ["N", "PL"], 0.40))
                elif upos == "VERB" and "past" in ftags and "participle" not in ftags:
                    extra_forms.append((f_str, ["V", "PST"], 0.40))
                elif upos == "VERB" and "present" in ftags and "participle" in ftags:
                    extra_forms.append((f_str, ["V", "V.PTCP", "PRS"], 0.40))

            candidates[key] = (richness, word, upos, gloss, log_freq, extra_forms)

    # The usual reading goes first: "his" is not a plural of "hi", nor "who" a noun. Where another
    # entry has the word only as a form (media, plural of "medium"), the text may mean that one.
    for key in usual_words - only_forms:
        richness, word, upos, gloss, log_freq, extra_forms = candidates[key]
        candidates[key] = (richness, word, upos, gloss, max(log_freq, -0.5), extra_forms)

    bits = source_bits(downloaded)
    MAX_LEMMAS = 90_000
    ranked_cands = sorted(candidates.values(), key=lambda x: (-x[0], x[1], x[2]))[:MAX_LEMMAS]

    # Keyed by (lemma_lower, upos) -> (lemma_id, gloss, log_freq)
    lemma_map: dict[tuple[str, str], tuple[int, str, float]] = {}
    lemma_by_word: dict[str, list[tuple[int, str, str]]] = {}
    kaikki_forms: list[tuple[str, int, list[str], float]] = []
    lemma_batch: list[tuple] = []

    next_lemma_id = 1
    for _richness, word, upos, gloss, log_freq, extra_forms in ranked_cands:
        lid = next_lemma_id
        next_lemma_id += 1
        lemma_map[(word, upos)] = (lid, gloss, log_freq)
        lemma_by_word.setdefault(word, []).append((lid, upos, gloss))
        lemma_batch.append((lid, word, None, upos, gloss, None, None, log_freq, None, None, bits["kaikki-en"]))
        for f_str, f_tags, f_prior in extra_forms:
            kaikki_forms.append((f_str, lid, f_tags, f_prior))

    print(f"[en] Selected top {len(lemma_batch)} lemmas from {len(candidates)} Kaikki candidates.")

    # Insert lemmas
    conn.executemany(
        "INSERT INTO lemmas (id, lemma, lemma_unvocalized, pos, gloss, root, pattern, log_freq, "
        "vocalized, translit, source_mask) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        lemma_batch,
    )

    # 3. Build morph_forms: citation forms + UniMorph paradigms + Kaikki inflections
    # Keyed by (surface_norm, lemma_id, tags_str) -> (morph_json, score_prior)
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
        morphs = _segment_en_inflection(surface, lemma_str, upos, gloss, tags)
        morph_json = (
            json.dumps(morphs, ensure_ascii=False, separators=(",", ":"))
            if len(morphs) > 1 or (len(morphs) == 1 and morphs[0]["surface"] != lemma_str)
            else "[]"
        )
        k = (surface, lid, tags_str)
        form_sources[k] = form_sources.get(k, 0) | source
        prev = best_form.get(k)
        if prev is None or prior > prev[1]:
            best_form[k] = (morph_json, prior)

    # Citation forms
    for (word, upos), (lid, gloss, _lf) in lemma_map.items():
        add_form(word, lid, word, upos, gloss, _default_tags_for_pos(upos), 0.35, bits["kaikki-en"])

    # UniMorph forms
    um_added = 0
    for lemma, surface, upos, tags in unimorph_entries:
        info = lemma_map.get((lemma, upos))
        if info is None:
            # Try matching any POS for the same lemma
            cands = lemma_by_word.get(lemma)
            if not cands:
                continue
            lid, actual_upos, gloss = cands[0]
            add_form(surface, lid, lemma, actual_upos, gloss, tags, 0.50, bits["unimorph-eng"])
        else:
            lid, gloss, _lf = info
            add_form(surface, lid, lemma, upos, gloss, tags, 0.55, bits["unimorph-eng"])
        um_added += 1

    # Kaikki forms (comparatives, superlatives, irregular plurals/pasts not in UniMorph)
    lid_to_info = {lid: (word, upos, gloss) for (word, upos), (lid, gloss, _lf) in lemma_map.items()}
    for surface, lid, tags, prior in kaikki_forms:
        word, upos, gloss = lid_to_info[lid]
        add_form(surface, lid, word, upos, gloss, tags, prior, bits["kaikki-en"])

    listed = {(surface, lid) for surface, lid, _tags in best_form}
    for surface, base, upos, tags in inflected:
        if (base, upos) in lemma_map and (surface, lemma_map[(base, upos)][0]) not in listed:
            lid, gloss, _lf = lemma_map[(base, upos)]
            add_form(surface, lid, base, upos, gloss, tags, 0.50, bits["kaikki-en"])

    # A word that is usually a form of another opens on that: "years" is the plural of "year" before
    # it is "a very long time", and "asked" the past of "ask" before it is an adjective.
    for surface, lid, tags_str in best_form:
        word, upos, _gloss = lid_to_info[lid]
        if surface == word or everyday.get(surface) != (word, upos):
            continue
        # "better" keeps its own entry in front, "higher" has none.
        if upos in ("NOUN", "VERB") or (upos == "ADJ" and (surface, upos) not in lemma_map):
            morph_json, _prior = best_form[surface, lid, tags_str]
            best_form[surface, lid, tags_str] = (morph_json, 3.0)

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
    print(f"[en] Inserting {len(form_batch)} morph_forms ({um_added} from UniMorph) ...")
    conn.executemany(
        "INSERT INTO morph_forms (surface_norm, lemma_id, unimorph_tags, morphemes_json, score_prior, source_mask) "
        "VALUES (?, ?, ?, ?, ?, ?)",
        form_batch,
    )

    # 4. Write pack_meta and finalize SQLite
    ds_list = list(downloaded.values())
    write_pack_meta(
        conn,
        lang="en",
        pack_version=PACK_VERSION,
        datasets=[ds.to_manifest_dict() for ds in ds_list],
        licenses_summary=summarize_licenses(ds_list),
        built_at=built_at,
    )
    stage_syntax(conn, pack_dir, "en")
    finalize_db(conn)

    # 5. Compile surface.fst
    print("[en] Compiling surface.fst ...")
    surface_rows = conn.execute(
        "SELECT surface_norm, MIN(id) FROM morph_forms GROUP BY surface_norm"
    ).fetchall()
    n_surf = compile_fst_map(surface_rows, pack_dir / "surface.fst")
    print(f"[en] surface.fst compiled ({n_surf} keys).")

    # 6. Compile stems.fst (stem -> (lemma_id << 8) | pos_code)
    # Prefer core VERB/NOUN/ADJ stems when a word has multiple POS
    pos_priority = {"VERB": 0, "NOUN": 1, "ADJ": 2, "ADV": 3}
    stem_best: dict[str, tuple[int, int]] = {}
    for (word, upos), (lid, _gloss, _lf) in lemma_map.items():
        code = POS_TO_CODE.get(upos, 1)
        packed = (lid << 8) | code
        prio = pos_priority.get(upos, 9)
        prev = stem_best.get(word)
        if prev is None or prio < prev[0]:
            stem_best[word] = (prio, packed)

    stem_entries = [(stem, packed) for stem, (_prio, packed) in stem_best.items()]
    n_stems = compile_fst_map(stem_entries, pack_dir / "stems.fst")
    print(f"[en] stems.fst compiled ({n_stems} keys).")

    conn.close()

    # 7. Write LICENSE-en.txt and manifest.json
    write_pack_license_and_manifest(
        pack_dir,
        lang="en",
        pack_version=PACK_VERSION,
        datasets=ds_list,
        built_at=built_at,
    )
    total_mb = sum(p.stat().st_size for p in pack_dir.rglob("*") if p.is_file()) / (1024 * 1024)
    print(f"[en] Pack ready at {pack_dir} ({total_mb:.2f} MB)")
    return pack_dir
