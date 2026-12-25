"""Parser inputs taken from the Poppy engine itself.

A treebank's hand-corrected UPOS and FEATS columns are not available in the app, so a parser
trained on them looks accurate on paper and fails in use: the first `de` model scored 85.8 UAS
on gold columns and 50.4 in the app. Training and evaluation therefore replace both columns
with what `morph-core` reports for the same tokens (`Engine::syntax_features`).

    cargo build --release -p morph-cli
    python3 -m data_pipeline.build_pack --lang de
"""

from __future__ import annotations

import subprocess
from concurrent.futures import ThreadPoolExecutor
from dataclasses import replace
from pathlib import Path

from data_pipeline.syntax.conllu import ConlluSentence
from data_pipeline.syntax.features import COARSE_FEATURES, UPOS_ORDER

REPO_DIR = Path(__file__).resolve().parents[2]
CLI = REPO_DIR / "target" / "release" / "morph-cli"
WORKERS = 8


def upos_text(mask: int) -> str:
    """`0b10000001` -> `NOUN|DET`, the form stored in the UPOS column."""
    return "|".join(tag for i, tag in enumerate(UPOS_ORDER) if mask >> i & 1)


def feats_text(mask: int) -> str:
    return "|".join(f"{name}=1" for i, (name, _tags) in enumerate(COARSE_FEATURES) if mask >> i & 1)


def _query(lines: list[str], lang: str) -> list[str]:
    if not lines:
        return []
    run = subprocess.run(
        [str(CLI), "syntax-features", "--packs", str(REPO_DIR / "packs"), "--lang", lang],
        input="\n".join(lines) + "\n",
        capture_output=True,
        text=True,
        check=True,
    )
    return run.stdout.splitlines()


def with_engine_features(sentences: list[ConlluSentence], lang: str) -> list[ConlluSentence]:
    """Copies of `sentences` whose spelling, `upos` and `feats` come from the engine, not the treebank."""
    if not CLI.exists():
        raise FileNotFoundError(f"{CLI} missing: run `cargo build --release -p morph-cli`")
    lines = ["\t".join(t.form for t in s.tokens) for s in sentences]
    shards = [lines[i::WORKERS] for i in range(WORKERS)]
    with ThreadPoolExecutor(WORKERS) as pool:
        answers = list(pool.map(lambda shard: _query(shard, lang), shards))
    out: list[ConlluSentence] = []
    for i, sentence in enumerate(sentences):
        cells = answers[i % WORKERS][i // WORKERS].split("\t")
        if len(cells) != len(sentence.tokens):
            raise ValueError(f"engine returned {len(cells)} tokens for {lines[i]!r}")
        tokens = []
        for token, cell in zip(sentence.tokens, cells):
            upos, coarse, chosen, spelling = cell.split(":", 3)
            feats = feats_text(int(coarse))
            if int(chosen):
                feats = "|".join(filter(None, [feats, f"Chosen={chosen}"]))
            tokens.append(replace(token, form=spelling, upos=upos_text(int(upos)), feats=feats))
        out.append(ConlluSentence(tokens=tokens, metadata=sentence.metadata))
    return out
