"""Vowelled texts behind `vocalize.bin`: the Tashkeela benchmark of Fadel et al. (2019)."""

from __future__ import annotations

from pathlib import Path

from data_pipeline.common.download import DatasetSpec, download_dataset

_REF = "e083579c03e489936200b69d792fd426bb576743"
_SHA256 = {
    "train": "f8ce279b6788f6a4fd756075a087616c36d7803de46e48938e81c7d79cfcfcb5",
    "val": "0fde23882c51fa41248324ff9a5e1cc2a921714389d7c3cba419fd5eeae9c710",
    "test": "4e851ff836f0a178abb15d9f4a8bcf92748b77cc0d67030d9fae2fbe698baa12",
}

SPLITS = {
    split: DatasetSpec(
        id=f"tashkeela-fadel-{split}",
        name=f"Tashkeela diacritization benchmark ({split})",
        lang="ar",
        url=f"https://raw.githubusercontent.com/AliOsm/arabic-text-diacritization/{_REF}/dataset/{split}.txt",
        filename=f"tashkeela-fadel/{split}.txt",
        license="MIT (benchmark); GPL-2.0 (Tashkeela corpus)",
        attribution="Fadel et al. 2019, from the Tashkeela corpus (Zerrouki and Balla 2017)",
        pinned_ref=_REF,
        sha256=sha256,
    )
    for split, sha256 in _SHA256.items()
}


def text(split: str) -> Path:
    return download_dataset(SPLITS[split]).path
