"""Settings and engine calls shared by training, export and scoring. Needs no torch."""

from __future__ import annotations

import json
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
CACHE = REPO / "data_pipeline" / ".cache" / "ar" / "tashkeela-fadel"
CLI = REPO / "target" / "release" / "morph-cli"
WORD_BUCKETS, FORM_BUCKETS, FORM_FEATURES = 1 << 15, 1 << 16, 6
DIM, HIDDEN = 64, 96
SEED = 20261224


def bucket(parts: list[str], buckets: int) -> int:
    """Mirror of `bucket` in `crates/morph-core/src/vocalize/features.rs`."""
    h = 0xCBF29CE484222325
    for byte in b"".join(p.encode() + b"|" for p in parts):
        h = (h ^ byte) * 0x100000001B3 & 0xFFFFFFFFFFFFFFFF
    return (h ^ (h >> 32)) % buckets


def ask_engine(words: list[str], attested: dict[str, list[str]], workers: int = 8) -> list[dict]:
    lines = ["\t".join([w, *attested.get(w, [])]) for w in words]

    def ask(shard: list[str]) -> list[str]:
        run = subprocess.run([str(CLI), "vowel-candidates", "--packs", str(REPO / "packs")],
                             input="\n".join(shard) + "\n", capture_output=True, text=True, check=True)
        return run.stdout.splitlines()

    with ThreadPoolExecutor(workers) as pool:
        parts = list(pool.map(ask, [lines[i::workers] for i in range(workers)]))
    return [json.loads(parts[i % workers][i // workers]) for i in range(len(words))]
