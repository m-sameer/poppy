"""German (de) offline pack builder.

Ingests:
- Kaikki.org German Wiktionary (CC BY-SA 4.0 / GFDL)
- UniMorph deu (CC BY-SA 3.0)
- DEMorphy / german-morph-dictionaries (MIT / CC BY-SA 4.0)
- CharSplit n-gram compound model (MIT)
- UD v2.14 German-GSD (CC BY-SA 4.0) — data record for the committed
  int8 dependency parser (syntax.bin, trained by data_pipeline/syntax/)
  and the frequency list that bounds the UniMorph-gap verb coverage
  (the pinned UniMorph `deu` file is missing some frequent verbs such as
  sein/tun/arbeiten; their most frequent GSD forms come from DEMorphy)

Outputs packs/de.pack/.
"""

from __future__ import annotations

import gzip
import io
import json
import math
import re
import shutil
import zipfile
from collections.abc import Sequence
from datetime import UTC, datetime
from pathlib import Path

from data_pipeline.common.download import (
    DatasetSpec,
    DownloadedDataset,
    download_dataset,
    sha256_file,
    summarize_licenses,
)
from data_pipeline.common.fst_compile import compile_fst_map
from data_pipeline.common.morph_json import compact_morphemes
from data_pipeline.common.pack_io import write_pack_license_and_manifest
from data_pipeline.common.provenance import source_bits
from data_pipeline.common.schema_sql import finalize_db, init_db, write_pack_meta
from data_pipeline.common.unimorph_map import (
    format_unimorph_tags,
    map_demorphy_tags,
    map_wiktionary_pos,
    normalize_unimorph_tags,
)

PACK_VERSION = "0.1.0"

DE_DATASETS = [
    DatasetSpec(
        id="kaikki-de",
        name="Kaikki.org German Wiktionary (wiktextract)",
        lang="de",
        url="https://kaikki.org/dictionary/German/kaikki.org-dictionary-German.jsonl.gz",
        filename="kaikki.org-dictionary-German.jsonl.gz",
        license="CC BY-SA 4.0 / GFDL",
        attribution="Wiktionary contributors via Kaikki.org (Tatu Ylonen, wiktextract)",
        pinned_ref="kaikki.org-rolling-2026",
    ),
    DatasetSpec(
        id="unimorph-deu",
        name="UniMorph German (deu)",
        lang="de",
        url="https://raw.githubusercontent.com/unimorph/deu/d226d2112d3490d8f04ece10d4538123d4297a39/deu",
        filename="unimorph_deu.tsv",
        license="CC BY-SA 3.0",
        attribution="UniMorph Project (unimorph/deu)",
        pinned_ref="d226d2112d3490d8f04ece10d4538123d4297a39",
    ),
    DatasetSpec(
        id="demorphy-dict",
        name="DEMorphy / german-morph-dictionaries",
        lang="de",
        url="https://raw.githubusercontent.com/DuyguA/german-morph-dictionaries/1780890c0fd25a989201c96000af323cd201fa5c/morf_dict.zip",
        filename="morf_dict.zip",
        license="CC BY-SA 4.0",
        attribution="Duygu Altinok, DEMorphy / german-morph-dictionaries",
        pinned_ref="1780890c0fd25a989201c96000af323cd201fa5c",
    ),
    DatasetSpec(
        id="charsplit-de",
        name="CharSplit German Compound Splitter Model",
        lang="de",
        url="https://raw.githubusercontent.com/dtuggener/CharSplit/9710624ef0b0df0edd12a721c33533ff1d07b557/charsplit/ngram_probs.json",
        filename="charsplit_ngram_probs.json",
        license="MIT",
        attribution="Don Tuggener, CharSplit (dtuggener/CharSplit)",
        pinned_ref="9710624ef0b0df0edd12a721c33533ff1d07b557",
    ),
    # UD v2.14 German-GSD — dependency treebank used to train the committed
    # syntax.bin component (data_pipeline/syntax/models/de/). The model
    # artifact itself is committed; CI rebuilds the pack against this data
    # record so datasets_json/licenses_summary stay complete.
    DatasetSpec(
        id="ud-de-gsd-train",
        name="Universal Dependencies v2.14 German-GSD (train)",
        lang="de",
        url="https://raw.githubusercontent.com/UniversalDependencies/UD_German-GSD/r2.14/de_gsd-ud-train.conllu",
        filename="de_gsd-ud-train.conllu",
        license="CC BY-SA 4.0",
        attribution="German-GSD (Rybarsky et al., 2019), Universal Dependencies v2.14",
        pinned_ref="r2.14",
        sha256="f32f3ebd8ed5e0f9684bb03eab18862d9fa95af48089be27d87fbac1c7cc66e4",
    ),
    DatasetSpec(
        id="ud-de-gsd-dev",
        name="Universal Dependencies v2.14 German-GSD (dev)",
        lang="de",
        url="https://raw.githubusercontent.com/UniversalDependencies/UD_German-GSD/r2.14/de_gsd-ud-dev.conllu",
        filename="de_gsd-ud-dev.conllu",
        license="CC BY-SA 4.0",
        attribution="German-GSD (Rybarsky et al., 2019), Universal Dependencies v2.14",
        pinned_ref="r2.14",
        sha256="a9950b9e1bad458b3a1ffb912b75dde6db6e85810c2bcc6553c4ea3228f54ea1",
    ),
    DatasetSpec(
        id="ud-de-gsd-test",
        name="Universal Dependencies v2.14 German-GSD (test)",
        lang="de",
        url="https://raw.githubusercontent.com/UniversalDependencies/UD_German-GSD/r2.14/de_gsd-ud-test.conllu",
        filename="de_gsd-ud-test.conllu",
        license="CC BY-SA 4.0",
        attribution="German-GSD (Rybarsky et al., 2019), Universal Dependencies v2.14",
        pinned_ref="r2.14",
        sha256="f64867239949b842aab306d508b0f0e0c81c9edebfbb19629390adafc6d1c629",
    ),
]

VALID_DE_WORD_RE = re.compile(r"^[A-Za-zÄÖÜäöüß-]+$")

SEPARABLE_PREFIXES = (
    "zurück",
    "zusammen",
    "auseinander",
    "entgegen",
    "gegenüber",
    "hinunter",
    "herunter",
    "hinauf",
    "herauf",
    "hinaus",
    "heraus",
    "hinein",
    "herein",
    "weiter",
    "wieder",
    "vorbei",
    "voraus",
    "vorher",
    "nieder",
    "unter",
    "über",
    "durch",
    "herum",
    "daher",
    "dabei",
    "dazu",
    "fort",
    "frei",
    "fest",
    "heim",
    "hoch",
    "nach",
    "raus",
    "rein",
    "teil",
    "voll",
    "ab",
    "an",
    "auf",
    "aus",
    "bei",
    "dar",
    "ein",
    "her",
    "hin",
    "los",
    "mit",
    "vor",
    "weg",
    "zu",
)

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

# Tags in Kaikki that mark non-lemma inflected entries
INFLECTION_TAGS = {
    "form-of",
    "inflection-of",
    "plural",
    "comparative",
    "superlative",
    "participle",
    "past",
    "preterite",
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


def _extract_kaikki_gender(entry: dict) -> str | None:
    """Extract canonical UniMorph gender (MASC/FEM/NEUT) from Kaikki head_templates or tags."""
    for ht in entry.get("head_templates") or []:
        args = ht.get("args") or {}
        g = str(args.get("1", "")).lower()
        if g.startswith("m"):
            return "MASC"
        if g.startswith("f"):
            return "FEM"
        if g.startswith("n"):
            return "NEUT"
    for s in entry.get("senses") or []:
        tags = set(s.get("tags") or [])
        if "masculine" in tags:
            return "MASC"
        if "feminine" in tags:
            return "FEM"
        if "neuter" in tags:
            return "NEUT"
    for f in entry.get("forms") or []:
        tags = set(f.get("tags") or [])
        if "canonical" in tags:
            if "masculine" in tags:
                return "MASC"
            if "feminine" in tags:
                return "FEM"
            if "neuter" in tags:
                return "NEUT"
    return None


# Articles, pronouns and contractions whose own entries only point at another word
# (`die` -> `der`, `eine` -> `ein`, `im` = `in` + `dem`). UniMorph and DEMorphy do not list them.
FUNCTION_WORD_POS = {"article", "det", "pron"}
FORM_TAG_MAP = {
    "masculine": "MASC",
    "feminine": "FEM",
    "neuter": "NEUT",
    "singular": "SG",
    "plural": "PL",
    "nominative": "NOM",
    "accusative": "ACC",
    "dative": "DAT",
    "genitive": "GEN",
}


def _function_word_forms(entry: dict) -> list[tuple[str, list[str]]]:
    """`(headword, tags)` for each headword a form-of function-word entry points at.

    Only the first sense per headword is used, and only one value per category, because a
    form row holds one paradigm cell (as for syncretic nouns).
    """
    if entry.get("pos") not in FUNCTION_WORD_POS:
        return []
    out: dict[str, list[str]] = {}
    for sense in entry.get("senses") or []:
        for target in sense.get("form_of") or []:
            head = (target.get("word") or "").strip()
            if not head or head in out:
                continue
            present = set(sense.get("tags") or [])
            tags: list[str] = []
            for group in (
                ("masculine", "feminine", "neuter"),
                ("singular", "plural"),
                ("nominative", "accusative", "dative", "genitive"),
            ):
                hit = next((g for g in group if g in present), None)
                if hit:
                    tags.append(FORM_TAG_MAP[hit])
            out[head] = tags
    return list(out.items())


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


def _german_verb_stem(lemma: str) -> str:
    low = lemma.lower()
    if low.endswith("en") and len(low) > 3:
        return low[:-2]
    if low.endswith("n") and len(low) > 3:
        return low[:-1]
    return low


def _segment_de_inflection(
    surface: str, lemma: str, upos: str, gloss: str, tags: list[str]
) -> list[dict[str, str]]:
    """Build a compact pre-segmented morpheme list for an inflected German form."""
    short_gloss = gloss.split(",")[0].split(";")[0].strip()[:32] or lemma
    tag_set = set(tags)

    if upos == "VERB" and "V.PTCP" in tag_set and "PST" in tag_set:
        # Check separable prefix + ge- infix (e.g. aufgemacht -> auf + ge + mach + t)
        low_s = surface.lower()
        low_l = lemma.lower()
        for pref in SEPARABLE_PREFIXES:
            if (
                low_l.startswith(pref)
                and low_s.startswith(pref + "ge")
                and len(low_s) > len(pref) + 4
            ):
                rest = surface[len(pref) + 2 :]
                if rest.endswith("en") and len(rest) > 3:
                    return [
                        {"type": "Prefix", "surface": surface[: len(pref)], "gloss": pref},
                        {"type": "Prefix", "surface": "ge", "gloss": "PTCP"},
                        {"type": "Stem", "surface": rest[:-2], "gloss": short_gloss},
                        {"type": "Suffix", "surface": "en", "gloss": "PST.PTCP"},
                    ]
                if rest.endswith("t") and len(rest) > 2:
                    return [
                        {"type": "Prefix", "surface": surface[: len(pref)], "gloss": pref},
                        {"type": "Prefix", "surface": "ge", "gloss": "PTCP"},
                        {"type": "Stem", "surface": rest[:-1], "gloss": short_gloss},
                        {"type": "Suffix", "surface": "t", "gloss": "PST.PTCP"},
                    ]
        # Regular/strong ge- circumfix (e.g. geschrieben -> ge + schrieb + en)
        if low_s.startswith("ge") and len(surface) > 4:
            rest = surface[2:]
            if rest.endswith("en") and len(rest) > 3:
                return [
                    {"type": "Prefix", "surface": "ge", "gloss": "PTCP"},
                    {"type": "Stem", "surface": rest[:-2], "gloss": short_gloss},
                    {"type": "Suffix", "surface": "en", "gloss": "PST.PTCP"},
                ]
            if rest.endswith("t") and len(rest) > 2:
                return [
                    {"type": "Prefix", "surface": "ge", "gloss": "PTCP"},
                    {"type": "Stem", "surface": rest[:-1], "gloss": short_gloss},
                    {"type": "Suffix", "surface": "t", "gloss": "PST.PTCP"},
                ]

    if upos == "ADJ" and "CMPR" in tag_set:
        for end in ("eren", "erer", "eres", "ere", "er"):
            if surface.endswith(end) and len(surface) > len(end) + 2:
                stem = surface[: -len(end)]
                if len(end) > 2:
                    return [
                        {"type": "Stem", "surface": stem, "gloss": short_gloss},
                        {"type": "Suffix", "surface": "er", "gloss": "CMPR"},
                        {"type": "Suffix", "surface": end[2:], "gloss": "INFL"},
                    ]
                return [
                    {"type": "Stem", "surface": stem, "gloss": short_gloss},
                    {"type": "Suffix", "surface": "er", "gloss": "CMPR"},
                ]

    if upos == "NOUN" and "PL" in tag_set and surface != lemma:
        for suf in ("ern", "er", "en", "n", "e", "s"):
            if surface.endswith(suf) and len(surface) > len(suf) + 2:
                return [
                    {"type": "Stem", "surface": surface[: -len(suf)], "gloss": short_gloss},
                    {"type": "Suffix", "surface": suf, "gloss": "PL"},
                ]

    return [{"type": "Stem", "surface": surface, "gloss": short_gloss}]


# The pinned UniMorph `deu` file is missing some of the most frequent German
# verbs (sein, tun, arbeiten, zählen, freuen, annehmen, ...), which leaves
# them with only their citation form. The gap is covered from DEMorphy,
# restricted to surfaces that actually occur in the pinned UD v2.14 German-GSD
# splits (a data-driven frequency list, no hand-picked lemmas). The cap is
# sized in bytes: de.pack has only ~7 KB of headroom under the 40 MB gate and
# SQLite stores morph_forms rows in 4 KB pages (~40 rows per page), so 36
# rows = exactly one page. Re-verify the cap if the pack shrinks.
MAX_UD_GAP_VERB_FORMS = 36


def collect_ud_verb_frequencies(paths: Sequence[Path]) -> dict[str, int]:
    """Count word-only VERB surface occurrences in CoNLL-U files.

    Skips comments, blank lines, empty form slots, and multi-word-token spans
    (``(...)``), so only real single-token surfaces are counted.
    """
    freq: dict[str, int] = {}
    for path in paths:
        with path.open("r", encoding="utf-8") as f:
            for line in f:
                line = line.rstrip("\n")
                if not line or line.startswith("#"):
                    continue
                parts = line.split("\t")
                if len(parts) < 10 or parts[0] == "-":
                    continue
                word = parts[1]
                if (
                    not word
                    or word == "-"
                    or word.startswith("(")
                    or word.endswith(")")
                    or " " in word
                    or not parts[3].startswith("VERB")
                ):
                    continue
                freq[word] = freq.get(word, 0) + 1
    return freq


def _german_verb_tags(raw_parts: list[str]) -> list[str] | None:
    """Map one DEMorphy verb parse (e.g. ``V,3per,sing,pres,ind,<aux>``) to a
    canonical UniMorph 4.0 tag list in the UniMorph file's style
    (``V;IND;SG;1;PST``; participles ``V.PTCP;PST``). Returns None for
    non-verb parses.
    """
    if not raw_parts or raw_parts[0].strip("<>").lower() != "v":
        return None
    feats = {p.strip("<>").upper() for p in raw_parts[1:]}
    if "PPAST" in feats:
        return ["V.PTCP", "PST"]
    if "PPRES" in feats:
        return ["V.PTCP", "PRS"]
    tags = ["V"]
    if "IND" in feats:
        tags.append("IND")
    elif "SUBJ" in feats:
        tags.append("SBJV")
    elif "IMP" in feats:
        tags.append("IMP")
    if "SING" in feats:
        tags.append("SG")
    elif "PLU" in feats:
        tags.append("PL")
    for per in ("1PER", "2PER", "3PER"):
        if per in feats:
            tags.append(per[0])
    if "INF" in feats:
        tags.append("NFIN")
    elif "PRES" in feats:
        tags.append("PRS")
    elif "PAST" in feats:
        tags.append("PST")
    return tags


def build_de_pack(packs_root: Path, cache_dir: Path | None = None) -> Path:
    """Download datasets and compile packs/de.pack/."""
    pack_dir = packs_root / "de.pack"
    pack_dir.mkdir(parents=True, exist_ok=True)
    built_at = datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")

    downloaded: dict[str, DownloadedDataset] = {}
    for spec in DE_DATASETS:
        downloaded[spec.id] = download_dataset(spec, cache_dir=cache_dir)

    # Syntax component: the trained int8 model + its metadata are committed
    # artifacts (data_pipeline/syntax/models/de/). Verify integrity and stage
    # them for the pack; the pack_meta "syntax" key is injected below and the
    # binary is copied into the pack dir before the manifest is written.
    syntax_dir = Path(__file__).resolve().parent.parent / "syntax" / "models" / "de"
    syntax_bin_src = syntax_dir / "syntax.bin"
    syntax_meta_src = syntax_dir / "syntax_meta.json"
    if not syntax_bin_src.exists() or not syntax_meta_src.exists():
        raise RuntimeError(
            f"Missing committed syntax artifacts at {syntax_dir} "
            "(run data_pipeline/syntax/export.py to regenerate)"
        )
    syntax_meta = json.loads(syntax_meta_src.read_text(encoding="utf-8"))
    actual_sha = sha256_file(syntax_bin_src)
    if actual_sha != syntax_meta.get("syntax_bin_sha256"):
        raise RuntimeError(
            f"syntax.bin sha256 mismatch: file={actual_sha} "
            f"meta={syntax_meta.get('syntax_bin_sha256')}"
        )
    print(f"[de] Syntax component staged (syntax.bin sha256={actual_sha[:12]}...)")

    db_path = pack_dir / "lexicon.db"
    conn = init_db(db_path)

    # 1. Stream Kaikki German Wiktionary -> lemmas + separable verb MWEs
    print("[de] Streaming Kaikki German Wiktionary ...")
    bits = source_bits(downloaded)

    # Keyed by (lemma, upos) -> (lemma_id, gloss, gender)
    lemma_map: dict[tuple[str, str], tuple[int, str, str | None]] = {}
    lemma_by_word: dict[str, list[tuple[int, str, str, str | None]]] = {}
    mwe_rows: list[tuple[str, str, str, str, str]] = []
    seen_mwe: set[tuple[str, str]] = set()
    kaikki_forms: list[tuple[str, int, str, str, float]] = []
    function_forms: list[tuple[str, str, str, list[str]]] = []

    next_lemma_id = 1
    lemma_batch: list[tuple] = []

    with gzip.open(downloaded["kaikki-de"].path, "rt", encoding="utf-8") as gz:
        for line in gz:
            try:
                entry = json.loads(line)
            except json.JSONDecodeError:
                continue
            word = (entry.get("word") or "").strip()
            if not word or len(word) > 48 or not VALID_DE_WORD_RE.match(word):
                continue
            # `im`, `zum`: preposition + article, listed as words of their own.
            is_contraction = entry.get("pos") == "contraction"
            if not is_contraction and _is_form_of_only(entry):
                for head, tags in _function_word_forms(entry):
                    function_forms.append((word, head, map_wiktionary_pos(entry["pos"]), tags))
                continue

            upos = "ADP" if is_contraction else map_wiktionary_pos(entry.get("pos") or "")
            if upos not in ALLOWED_POS:
                continue
            gloss = _extract_gloss(entry)
            if not gloss:
                continue

            key = (word, upos)
            if key in lemma_map:
                continue

            gender = _extract_kaikki_gender(entry) if upos == "NOUN" else None
            # Higher frequency proxy for shorter, non-hyphenated, more senses words
            sense_count = len(entry.get("senses") or [])
            log_freq = -6.0 + min(3.5, math.log1p(sense_count)) - 0.08 * max(0, len(word) - 6)

            lid = next_lemma_id
            next_lemma_id += 1
            lemma_map[key] = (lid, gloss, gender)
            lemma_by_word.setdefault(word, []).append((lid, upos, gloss, gender))
            lemma_batch.append(
                (
                    lid,
                    word,
                    None,
                    upos,
                    gloss,
                    None,
                    None,
                    round(log_freq, 3),
                    None,
                    None,
                    bits["kaikki-de"],
                )
            )

            # Record citation form itself in morph_forms (empty morphemes_json "[]" for trivial 1-stem form;
            # morph-core constructs the single Stem morpheme from lemma+gloss at query time)
            base_tags = ["N"] if upos == "NOUN" else (["V", "NFIN"] if upos == "VERB" else [upos])
            if upos == "NOUN" and gender:
                base_tags.extend([gender, "SG", "NOM"])
            tag_str = format_unimorph_tags(base_tags)
            kaikki_forms.append((word, lid, tag_str, "[]", 0.2))

            # Extract separable verb MWE patterns (e.g. auf + machen -> aufmachen)
            if upos == "VERB":
                low = word.lower()
                for pref in SEPARABLE_PREFIXES:
                    if low.startswith(pref) and len(low) > len(pref) + 3:
                        base_v = low[len(pref) :]
                        if (pref, base_v) not in seen_mwe:
                            seen_mwe.add((pref, base_v))
                            mwe_rows.append((pref, base_v, word, gloss, "VERB"))
                        break

    conn.executemany(
        "INSERT INTO lemmas (id, lemma, lemma_unvocalized, pos, gloss, root, pattern, log_freq, "
        "vocalized, translit, source_mask) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        lemma_batch,
    )
    print(f"[de] Inserted {len(lemma_batch)} lemmas from Kaikki DE.")

    # Filter MWE patterns to those whose partner_lemma is a real German verb in lemmas
    valid_verbs = {w.lower() for (w, p) in lemma_map if p == "VERB"}
    filtered_mwe = [r for r in mwe_rows if r[1] in valid_verbs]
    conn.executemany(
        "INSERT INTO mwe_patterns (head_norm, partner_lemma, combined_lemma, gloss, pos) "
        "VALUES (?, ?, ?, ?, ?)",
        filtered_mwe,
    )
    print(f"[de] Inserted {len(filtered_mwe)} separable-verb MWE patterns.")

    # 2. Ingest UniMorph deu (canonical UniMorph 4.0 paradigms)
    print("[de] Ingesting UniMorph deu ...")
    # Deduplicate by (surface_norm, lemma_id) keeping the highest-priority canonical parse
    # (preferring NOM over ACC/DAT/GEN, IND over SBJV, V.PTCP/CMPR/SPRL over generic)
    best_form: dict[tuple[str, int], tuple[str, str, float, int]] = {}

    def _tag_rank(tags: list[str]) -> int:
        s = set(tags)
        score = 0
        if "V.PTCP" in s:
            score += 30
        if "CMPR" in s or "SPRL" in s:
            score += 25
        if "NOM" in s:
            score += 20
        elif "ACC" in s:
            score += 10
        if "IND" in s:
            score += 15
        if "PL" in s:
            score += 5
        return score

    form_sources: dict[tuple[str, int], int] = {}

    def add_form(
        surface: str, lid: int, tags_list: list[str], morph_json: str, prior: float, source: int
    ) -> None:
        tags_str = format_unimorph_tags(tags_list)
        k = (surface, lid)
        form_sources[k] = form_sources.get(k, 0) | source
        rk = _tag_rank(tags_list)
        prev = best_form.get(k)
        if prev is None or rk > prev[3] or (rk == prev[3] and len(morph_json) > len(prev[1])):
            best_form[k] = (tags_str, morph_json, prior, rk)

    # Every headword is known now, so forms can point at entries that came later in the dump.
    for word, head, upos, tags in function_forms:
        if (head, upos) in lemma_map and word != head:
            tag_str = format_unimorph_tags([upos, *tags])
            kaikki_forms.append((word, lemma_map[(head, upos)][0], tag_str, "[]", 0.2))

    for surface, lid, tag_str, morph_json, prior in kaikki_forms:
        add_form(surface, lid, tag_str.split(";"), morph_json, prior, bits["kaikki-de"])

    unimorph_added = 0
    with downloaded["unimorph-deu"].path.open("r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or "\t" not in line:
                continue
            parts = line.split("\t")
            if len(parts) < 3:
                continue
            lemma, form, raw_tags = parts[0].strip(), parts[1].strip(), parts[2].strip()
            if not form or not VALID_DE_WORD_RE.match(form):
                continue
            candidates = lemma_by_word.get(lemma)
            if not candidates:
                continue

            tags = normalize_unimorph_tags(raw_tags)
            if not tags:
                continue
            target_upos = (
                "NOUN"
                if "N" in tags
                else (
                    "VERB"
                    if "V" in tags or "V.PTCP" in tags
                    else ("ADJ" if "ADJ" in tags else None)
                )
            )

            matched = None
            for cand in candidates:
                if target_upos is None or cand[1] == target_upos:
                    matched = cand
                    break
            if matched is None:
                matched = candidates[0]

            lid, upos, gloss, gender = matched
            if upos == "NOUN" and gender and gender not in tags:
                tags.insert(1, gender)
            morphs = _segment_de_inflection(form, lemma, upos, gloss, tags)
            morph_json = (
                json.dumps(morphs, ensure_ascii=False, separators=(",", ":"))
                if len(morphs) > 1
                else "[]"
            )
            add_form(form, lid, tags, morph_json, 0.4, bits["unimorph-deu"])
            unimorph_added += 1

    print(f"[de] Processed {unimorph_added} UniMorph deu forms (dedup={len(best_form)}).")

    # 2b. Cover the UniMorph gap (see MAX_UD_GAP_VERB_FORMS): for VERB lemmas
    # that ended up with only their citation form, add the DEMorphy parses of
    # the surfaces that occur in the pinned UD GSD splits, in order of corpus
    # frequency (first parse per surface in file order), capped at
    # MAX_UD_GAP_VERB_FORMS rows to keep the pack < 40 MB.
    print("[de] Covering UniMorph-gap verbs from DEMorphy (UD GSD frequency list) ...")
    ud_verb_freq = collect_ud_verb_frequencies(
        [downloaded[f"ud-de-gsd-{split}"].path for split in ("train", "dev", "test")]
    )
    word_of_lid: dict[int, str] = {}
    for word, cands in lemma_by_word.items():
        for lid, *_rest in cands:
            word_of_lid[lid] = word
    inflected_lids = {lid for (surface, lid) in best_form if surface != word_of_lid.get(lid)}
    uncovered_verb_lids = {
        lid
        for (word, upos), (lid, _gloss, _gender) in lemma_map.items()
        if upos == "VERB" and lid not in inflected_lids
    }
    ud_gap: dict[tuple[str, int], list[str]] = {}
    if ud_verb_freq and uncovered_verb_lids:
        with zipfile.ZipFile(downloaded["demorphy-dict"].path, "r") as zf:
            txt_name = next((n for n in zf.namelist() if n.endswith(".txt")), None)
            if txt_name is None:
                raise RuntimeError("morf_dict.zip missing .txt dictionary file")
            with zf.open(txt_name, "r") as raw_bin:
                reader = io.TextIOWrapper(raw_bin, encoding="utf-8", errors="replace")
                cur_surface: str | None = None
                for raw_line in reader:
                    line = raw_line.strip()
                    if not line:
                        cur_surface = None
                        continue
                    if " " not in line:
                        cur_surface = line if VALID_DE_WORD_RE.match(line) else None
                        continue
                    if not cur_surface or cur_surface not in ud_verb_freq:
                        continue
                    lemma_str, raw_tag_str = line.split(" ", 1)
                    raw_parts = [p.strip("<>") for p in raw_tag_str.split(",") if p.strip()]
                    tags = _german_verb_tags(raw_parts)
                    if tags is None:
                        continue
                    candidates = lemma_by_word.get(lemma_str)
                    if not candidates:
                        continue
                    verb_lid = next((c[0] for c in candidates if c[1] == "VERB"), None)
                    if verb_lid is None or verb_lid not in uncovered_verb_lids:
                        continue
                    ud_gap.setdefault((cur_surface, verb_lid), tags)
    ud_gap_ranked = sorted(
        ud_gap.items(),
        key=lambda kv: (-ud_verb_freq.get(kv[0][0], 0), kv[0][0], kv[0][1]),
    )
    ud_gap_added = 0
    for (surface, lid), tags in ud_gap_ranked[:MAX_UD_GAP_VERB_FORMS]:
        if (surface, lid) in best_form:
            continue
        gloss = next((c[2] for c in lemma_by_word[word_of_lid[lid]] if c[0] == lid), "")
        morphs = _segment_de_inflection(surface, word_of_lid[lid], "VERB", gloss, tags)
        morph_json = (
            json.dumps(morphs, ensure_ascii=False, separators=(",", ":"))
            if len(morphs) > 1
            else "[]"
        )
        add_form(surface, lid, tags, morph_json, 0.35, bits["demorphy-dict"])
        ud_gap_added += 1
    print(
        f"[de] Added {ud_gap_added} UD-GSD-gap verb forms from DEMorphy "
        f"(cap={MAX_UD_GAP_VERB_FORMS}, candidates={len(ud_gap_ranked)})."
    )

    # 3. Ingest DEMorphy (morf_dict.zip -> DE_morph_dict.txt) for additional inflections
    # Scan the ENTIRE alphabet (no early alphabetical break!) and keep high-value
    # forms not already present in UniMorph (ADJ comparatives/superlatives, VERB participles,
    # and NOUN plurals) so pack stays < 40 MB with uniform A-Z coverage.
    print("[de] Ingesting DEMorphy german-morph-dictionaries ...")
    demorphy_added = 0

    with zipfile.ZipFile(downloaded["demorphy-dict"].path, "r") as zf:
        txt_name = next((n for n in zf.namelist() if n.endswith(".txt")), None)
        if txt_name is None:
            raise RuntimeError("morf_dict.zip missing .txt dictionary file")
        with zf.open(txt_name, "r") as raw_bin:
            reader = io.TextIOWrapper(raw_bin, encoding="utf-8", errors="replace")
            cur_surface: str | None = None
            for raw_line in reader:
                line = raw_line.strip()
                if not line:
                    cur_surface = None
                    continue
                if " " not in line:
                    cur_surface = line if VALID_DE_WORD_RE.match(line) else None
                    continue
                if not cur_surface:
                    continue
                lemma_str, raw_tag_str = line.split(" ", 1)
                candidates = lemma_by_word.get(lemma_str)
                if not candidates:
                    continue
                raw_parts = [p.strip("<>") for p in raw_tag_str.split(",") if p.strip()]
                tags = map_demorphy_tags(raw_parts)
                if not tags:
                    continue
                tag_set = set(tags)
                is_high_value = (
                    ("ADJ" in tag_set and ("CMPR" in tag_set or "SPRL" in tag_set))
                    or ("V.PTCP" in tag_set)
                    or ("N" in tag_set and "PL" in tag_set)
                )
                if not is_high_value:
                    continue
                target_upos = (
                    "NOUN"
                    if "N" in tag_set
                    else (
                        "VERB"
                        if "V" in tag_set or "V.PTCP" in tag_set
                        else ("ADJ" if "ADJ" in tag_set else None)
                    )
                )
                matched = None
                for cand in candidates:
                    if target_upos is None or cand[1] == target_upos:
                        matched = cand
                        break
                if matched is None:
                    continue
                lid, upos, gloss, gender = matched
                if (cur_surface, lid) in best_form:
                    continue
                if upos == "NOUN" and gender and gender not in tags:
                    tags.insert(1, gender)
                morphs = _segment_de_inflection(cur_surface, lemma_str, upos, gloss, tags)
                morph_json = (
                    json.dumps(morphs, ensure_ascii=False, separators=(",", ":"))
                    if len(morphs) > 1
                    else "[]"
                )
                add_form(cur_surface, lid, tags, morph_json, 0.35, bits["demorphy-dict"])
                demorphy_added += 1

    gloss_of_lid = {lid: gloss for (lid, gloss, _gender) in lemma_map.values()}
    form_batch = [
        (
            surface,
            lid,
            tags_str,
            compact_morphemes(morph_json, word_of_lid[lid], gloss_of_lid[lid]),
            prior,
            form_sources[(surface, lid)],
        )
        for (surface, lid), (tags_str, morph_json, prior, _rk) in best_form.items()
    ]
    print(
        f"[de] Added {demorphy_added} supplementary DEMorphy forms (total morph_forms={len(form_batch)})."
    )

    conn.executemany(
        "INSERT INTO morph_forms (surface_norm, lemma_id, unimorph_tags, morphemes_json, score_prior, source_mask) "
        "VALUES (?, ?, ?, ?, ?, ?)",
        form_batch,
    )

    # 4. Write pack_meta and optimize SQLite
    ds_list = list(downloaded.values())
    write_pack_meta(
        conn,
        lang="de",
        pack_version=PACK_VERSION,
        datasets=[ds.to_manifest_dict() for ds in ds_list],
        licenses_summary=summarize_licenses(ds_list),
        built_at=built_at,
    )
    # Inject the syntax component metadata (SPEC.md §Syntactic Analysis).
    conn.execute(
        "INSERT OR REPLACE INTO pack_meta (key, value) VALUES (?, ?)",
        ("syntax", json.dumps(syntax_meta["pack_meta_syntax"], ensure_ascii=False, sort_keys=True)),
    )
    conn.commit()
    finalize_db(conn)

    # 5. Compile surface.fst (surface_norm -> first morph_forms.id)
    print("[de] Compiling surface.fst ...")
    surface_rows = conn.execute(
        "SELECT surface_norm, MIN(id) FROM morph_forms GROUP BY surface_norm"
    ).fetchall()
    n_surf = compile_fst_map(surface_rows, pack_dir / "surface.fst")
    print(f"[de] surface.fst compiled ({n_surf} keys).")

    # 6. Compile stems.fst (lowercased stem -> (lemma_id << 8) | pos_code)
    print("[de] Compiling stems.fst ...")
    stem_entries: list[tuple[str, int]] = []
    for (word, upos), (lid, _gloss, _gender) in lemma_map.items():
        code = POS_TO_CODE.get(upos, 1)
        packed = (lid << 8) | code
        low = word.lower()
        stem_entries.append((low, packed))
        if upos == "VERB":
            vstem = _german_verb_stem(word)
            if vstem != low and len(vstem) >= 3:
                stem_entries.append((vstem, packed))
    n_stems = compile_fst_map(stem_entries, pack_dir / "stems.fst")
    print(f"[de] stems.fst compiled ({n_stems} keys).")

    conn.close()

    # 7. Compile charsplit.fst from CharSplit ngram_probs.json
    # Filter to 3 <= len(ngram) <= 6 so charsplit.fst stays ~1-3 MB while preserving
    # high-precision German compound boundary probabilities.
    print("[de] Compiling charsplit.fst ...")
    cs_data = json.loads(downloaded["charsplit-de"].path.read_text(encoding="utf-8"))
    cs_entries: list[tuple[str, int]] = []
    prefix_map = {"prefix": "P:", "infix": "I:", "suffix": "S:"}
    for kind, pfx in prefix_map.items():
        table = cs_data.get(kind) or {}
        for ngram, prob in table.items():
            if 3 <= len(ngram) <= 6 and "\t" not in ngram and "\n" not in ngram:
                val = max(0, min(1_000_000, int(round(float(prob) * 1_000_000))))
                cs_entries.append((pfx + ngram, val))
    n_cs = compile_fst_map(cs_entries, pack_dir / "charsplit.fst")
    print(f"[de] charsplit.fst compiled ({n_cs} keys).")

    # 7b. Copy the committed int8 syntax model into the pack.
    shutil.copyfile(syntax_bin_src, pack_dir / "syntax.bin")
    print(f"[de] syntax.bin copied ({(pack_dir / 'syntax.bin').stat().st_size / 1024:.1f} KB).")

    # 8. Write LICENSE-de.txt and manifest.json
    write_pack_license_and_manifest(
        pack_dir,
        lang="de",
        pack_version=PACK_VERSION,
        datasets=ds_list,
        built_at=built_at,
    )
    total_mb = sum(p.stat().st_size for p in pack_dir.rglob("*") if p.is_file()) / (1024 * 1024)
    print(f"[de] Pack ready at {pack_dir} ({total_mb:.2f} MB)")
    return pack_dir
