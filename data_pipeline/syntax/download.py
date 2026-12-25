"""Download pinned Universal Dependencies treebanks for syntax training.

S1 German:
  * German-GSD (UD v2.14, tag `r2.14`) — train/dev/test. CC BY-SA 4.0
    International (verified from the treebank's LICENSE.txt at the pinned ref).
  * German-HDT (UD v2.14, tag `r2.14`) — train only (4 files: train-a-1,
    train-a-2, train-b-1, train-b-2; 153,035 sentences / 2,753,627 tokens).
    CC BY-SA 4.0 International (verified from the treebank's LICENSE.txt).
    HDT dev/test are NOT used: the UAS gate is measured on the frozen GSD dev
    split, and HDT dev would add 18K sentences of non-gate signal for no
    evaluation benefit.

English-EWT and Persian-PerDT (UD v2.14, CC BY-SA 4.0, verified likewise) are used whole. The
other English treebanks with more text (GUM, LinES, ParTUT) are non-commercial and must not be
used. Persian-Seraji is open too but names many links differently, so it is not mixed in.

Usage:
    python3 -m data_pipeline.syntax.download de|en|fa [--cache-dir PATH] [--force]

Artifacts land in data_pipeline/.cache/ud/de-gsd/ and de-hdt/ (gitignored).
Training is a one-off step per language (design §4); CI never downloads these
— it consumes the committed export artifacts in
data_pipeline/syntax/models/<lang>/.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
from pathlib import Path

from data_pipeline.common.download import (
    DatasetSpec,
    DownloadedDataset,
    download_dataset,
    sha256_file,
)
from data_pipeline.syntax.conllu import read_conllu
from data_pipeline.syntax.gates import ARCHITECTURE

UD_BASE = "https://raw.githubusercontent.com/UniversalDependencies/UD_German-GSD/r2.14"
HDT_BASE = "https://raw.githubusercontent.com/UniversalDependencies/UD_German-HDT/r2.14"
UD_ATTRIBUTION = "Universal Dependencies German-GSD (UD v2.14)"
HDT_ATTRIBUTION = "Universal Dependencies German-HDT (UD v2.14)"
EWT_BASE = "https://raw.githubusercontent.com/UniversalDependencies/UD_English-EWT/r2.14"
PERDT_BASE = "https://raw.githubusercontent.com/UniversalDependencies/UD_Persian-PerDT/r2.14"
UD_LICENSE = "CC BY-SA 4.0"

_UD_SPEC = {
    "de": {
        "id_prefix": "ud-de-gsd",
        "name": "Universal Dependencies German-GSD (UD v2.14)",
        "url_base": UD_BASE,
        "cache_dir": "de-gsd",
        "files": {
            "train": "de_gsd-ud-train.conllu",
            "dev": "de_gsd-ud-dev.conllu",
            "test": "de_gsd-ud-test.conllu",
        },
    },
    "de-hdt": {
        "id_prefix": "ud-de-hdt",
        "name": "Universal Dependencies German-HDT (UD v2.14)",
        "url_base": HDT_BASE,
        "cache_dir": "de-hdt",
        "files": {
            "train-a-1": "de_hdt-ud-train-a-1.conllu",
            "train-a-2": "de_hdt-ud-train-a-2.conllu",
            "train-b-1": "de_hdt-ud-train-b-1.conllu",
            "train-b-2": "de_hdt-ud-train-b-2.conllu",
        },
    },
    "en": {
        "id_prefix": "ud-en-ewt",
        "name": "Universal Dependencies English-EWT (UD v2.14)",
        "url_base": EWT_BASE,
        "cache_dir": "en-ewt",
        "files": {split: f"en_ewt-ud-{split}.conllu" for split in ("train", "dev", "test")},
    },
    "fa": {
        "id_prefix": "ud-fa-perdt",
        "name": "Universal Dependencies Persian-PerDT (UD v2.14)",
        "url_base": PERDT_BASE,
        "cache_dir": "fa-perdt",
        "files": {split: f"fa_perdt-ud-{split}.conllu" for split in ("train", "dev", "test")},
    },
}


def treebank_files(lang: str) -> dict[str, Path]:
    """Where the splits of an English or Persian treebank are cached."""
    config = _UD_SPEC[lang]
    root = Path(__file__).resolve().parent.parent / ".cache" / "ud" / config["cache_dir"]
    return {split: root / name for split, name in config["files"].items()}


def treebank_specs(lang: str) -> list[DatasetSpec]:
    """The same splits as datasets, for the licence list of the pack trained on them."""
    config = _UD_SPEC[lang]
    return [
        DatasetSpec(
            id=f"{config['id_prefix']}-{split}",
            name=f"{config['name']} ({split})",
            lang=f"ud/{config['cache_dir']}",  # the folder treebank_files reads
            url=f"{config['url_base']}/{name}",
            filename=name,
            license=UD_LICENSE,
            attribution=config["name"],
            pinned_ref="r2.14",
        )
        for split, name in config["files"].items()
    ]


@dataclass(frozen=True)
class UdSplit:
    name: str
    path: Path
    sha256: str
    size_bytes: int
    sentence_count: int
    token_count: int


def _download_treebank(spec_key: str, cache_dir: Path | None, force: bool) -> dict[str, UdSplit]:
    """Fetch and validate one treebank spec; returns per-split records."""
    spec_cfg = _UD_SPEC[spec_key]
    root = (cache_dir or Path(__file__).resolve().parent.parent / ".cache") / "ud" / spec_cfg["cache_dir"]
    attribution = HDT_ATTRIBUTION if spec_key == "de-hdt" else UD_ATTRIBUTION
    splits: dict[str, UdSplit] = {}
    for split, filename in spec_cfg["files"].items():
        spec = DatasetSpec(
            id=f"{spec_cfg['id_prefix']}-{split}",
            name=spec_cfg["name"],
            lang=spec_cfg["cache_dir"],
            url=f"{spec_cfg['url_base']}/{filename}",
            filename=filename,
            license=UD_LICENSE,
            attribution=attribution,
            pinned_ref="r2.14",
        )
        ds: DownloadedDataset = download_dataset(spec, cache_dir=root.parent, force=force)
        sentences = read_conllu(str(ds.path))
        token_count = sum(len(s.tokens) for s in sentences)
        splits[split] = UdSplit(
            name=split,
            path=ds.path,
            sha256=ds.sha256,
            size_bytes=ds.size_bytes,
            sentence_count=len(sentences),
            token_count=token_count,
        )
        print(
            f"[ud] {spec_key} {split}: {len(sentences)} sentences, {token_count} tokens, "
            f"sha256={ds.sha256[:12]}..."
        )
    return splits


def download_ud_de(cache_dir: Path | None = None, force: bool = False) -> dict[str, UdSplit]:
    """Fetch and validate the three GSD splits; returns per-split records."""
    splits = _download_treebank("de", cache_dir, force)
    # Sanity gates (GSD r2.14 published sizes: 13814/799/977 sentences).
    expected_min = {"train": 13000, "dev": 700, "test": 800}
    for split, rec in splits.items():
        if rec.sentence_count < expected_min[split]:
            raise ValueError(
                f"GSD {split} sanity check failed: {rec.sentence_count} sentences < {expected_min[split]}"
            )
    return splits


def download_ud_de_hdt(cache_dir: Path | None = None, force: bool = False) -> dict[str, UdSplit]:
    """Fetch and validate the four HDT train files; returns per-file records."""
    splits = _download_treebank("de-hdt", cache_dir, force)
    # Sanity gate (HDT r2.14 published: 153,035 train sentences across the four
    # train-a-*/train-b-* files; allow a small margin for re-annotations).
    total = sum(rec.sentence_count for rec in splits.values())
    if total < 140000:
        raise ValueError(f"HDT train sanity check failed: {total} sentences < 140000")
    return splits


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Download pinned UD treebank splits.")
    parser.add_argument("lang", nargs="?", default="de", choices=["de", "en", "fa"])
    parser.add_argument("--cache-dir", type=Path, default=None)
    parser.add_argument("--force", action="store_true", help="Re-download even if cached")
    args = parser.parse_args(argv)

    if args.lang != "de":
        if args.cache_dir:
            parser.error("--cache-dir works for de only: en and fa are read from data_pipeline/.cache")
        for spec in treebank_specs(args.lang):
            found = download_dataset(spec, force=args.force)
            print(f"[ud] {spec.id}: sha256={found.sha256[:12]}... {found.path}")
        return 0
    gsd = download_ud_de(args.cache_dir, args.force)
    hdt = download_ud_de_hdt(args.cache_dir, args.force)
    arch = ARCHITECTURE["de"]
    train_total = gsd["train"].sentence_count + sum(r.sentence_count for r in hdt.values())
    print(
        f"[ud] OK: GSD 3 splits under {gsd['train'].path.parent} + HDT 4 train files "
        f"under {list(hdt.values())[0].path.parent} "
        f"(train pool: {train_total} sentences; "
        f"arch: window=±{arch['window']}, hidden={arch['hidden']})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
