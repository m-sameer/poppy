"""Checksummed dataset fetcher with local caching and license enforcement."""

from __future__ import annotations

import hashlib
import os
import urllib.request
from collections.abc import Iterable
from dataclasses import dataclass
from pathlib import Path

CACHE_DIR = Path(__file__).resolve().parent.parent / ".cache"

# Strictly prohibited datasets per AGENTS.md §3 and SPEC.md §9.1 / §11
PROHIBITED_PATTERNS = (
    "calima-msa-s31",
    "ldc-sama",
    "ldc_sama",
    "cle-urdu",
    "cle_urdu",
    "cle.org.pk",
)


@dataclass(frozen=True)
class DatasetSpec:
    """Metadata and pinned source location for an open-source linguistic dataset."""

    id: str
    name: str
    lang: str
    url: str
    filename: str
    license: str
    attribution: str
    pinned_ref: str
    sha256: str | None = None
    # Other places serving the identical file, tried in order when `url` fails.
    mirrors: tuple[str, ...] = ()

    def __post_init__(self) -> None:
        if self.mirrors and self.sha256 is None:
            raise ValueError(f"{self.id}: mirrors need a pinned sha256")


@dataclass(frozen=True)
class DownloadedDataset:
    """Resolved local dataset file with verified SHA-256 checksum."""

    spec: DatasetSpec
    path: Path
    sha256: str
    size_bytes: int

    def to_manifest_dict(self) -> dict[str, object]:
        return {
            "id": self.spec.id,
            "name": self.spec.name,
            "url": self.spec.url,
            "pinned_ref": self.spec.pinned_ref,
            "license": self.spec.license,
            "attribution": self.spec.attribution,
            "sha256": self.sha256,
            "size_bytes": self.size_bytes,
        }


def assert_allowed_dataset(spec: DatasetSpec) -> None:
    """Reject any dataset matching the prohibited licensing blocklist."""
    haystack = " ".join((spec.id, spec.name, spec.url, *spec.mirrors, spec.license)).lower()
    for pat in PROHIBITED_PATTERNS:
        if pat in haystack:
            raise ValueError(
                f"Prohibited dataset blocked by license policy ({pat}): {spec.id} ({spec.url})"
            )


def sha256_file(path: Path, chunk_size: int = 1 << 20) -> str:
    """Compute hex SHA-256 digest of a file using streaming reads."""
    h = hashlib.sha256()
    with path.open("rb") as f:
        while True:
            chunk = f.read(chunk_size)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def _fetch(url: str, part: Path) -> tuple[str, int]:
    """Stream `url` into `part`; return its SHA-256 digest and size."""
    req = urllib.request.Request(
        url,
        headers={"User-Agent": "Poppy-ETL/0.1.0 (+https://github.com/poppy-dict)"},
    )
    h = hashlib.sha256()
    total = 0
    with urllib.request.urlopen(req, timeout=120) as resp, part.open("wb") as out:
        while True:
            chunk = resp.read(1 << 20)
            if not chunk:
                break
            out.write(chunk)
            h.update(chunk)
            total += len(chunk)
    return h.hexdigest(), total


def download_dataset(
    spec: DatasetSpec,
    cache_dir: Path | None = None,
    force: bool = False,
) -> DownloadedDataset:
    """Download and cache a dataset with atomic write and SHA-256 verification."""
    assert_allowed_dataset(spec)
    target_dir = (cache_dir or CACHE_DIR) / spec.lang
    dest = target_dir / spec.filename
    dest.parent.mkdir(parents=True, exist_ok=True)

    if dest.exists() and not force:
        digest = sha256_file(dest)
        if spec.sha256 is not None and digest != spec.sha256:
            raise ValueError(
                f"Cached checksum mismatch for {spec.id}: expected {spec.sha256}, got {digest}"
            )
        return DownloadedDataset(
            spec=spec,
            path=dest,
            sha256=digest,
            size_bytes=dest.stat().st_size,
        )

    part = dest.with_suffix(dest.suffix + ".part")
    sources = (spec.url, *spec.mirrors)
    for i, url in enumerate(sources):
        print(f"[download] Fetching {spec.id} from {url} ...")
        try:
            digest, total = _fetch(url, part)
            break
        except OSError as err:  # includes urllib's HTTPError and URLError
            part.unlink(missing_ok=True)
            if i == len(sources) - 1:
                raise
            print(f"[download] {spec.id}: {url} failed ({err}), trying the next mirror")

    if spec.sha256 is not None and digest != spec.sha256:
        part.unlink(missing_ok=True)
        raise ValueError(
            f"Downloaded checksum mismatch for {spec.id}: expected {spec.sha256}, got {digest}"
        )

    os.replace(part, dest)
    print(
        f"[download] Cached {spec.id} -> {dest} ({total / (1024 * 1024):.2f} MB, sha256={digest[:12]}...)"
    )
    return DownloadedDataset(
        spec=spec,
        path=dest,
        sha256=digest,
        size_bytes=total,
    )


def build_license_text(lang: str, datasets: Iterable[DownloadedDataset]) -> str:
    """Generate human-readable LICENSE-<lang>.txt attribution file for a pack."""
    lines = [
        f"Poppy Offline Language Pack ({lang}) — Dataset Licenses & Attribution",
        "=" * 72,
        "",
        "This language pack is a standalone data artifact loaded dynamically at",
        "runtime by morph-core. It incorporates data derived from the following",
        "open-source linguistic resources:",
        "",
    ]
    for ds in datasets:
        lines.extend(
            [
                f"- {ds.spec.name} ({ds.spec.id})",
                f"  License:     {ds.spec.license}",
                f"  Source:      {ds.spec.url}",
                f"  Pinned Ref:  {ds.spec.pinned_ref}",
                f"  SHA-256:     {ds.sha256}",
                f"  Attribution: {ds.spec.attribution}",
                "",
            ]
        )
    return "\n".join(lines)


def summarize_licenses(datasets: Iterable[DownloadedDataset]) -> str:
    """Return a concise, deterministic license summary string."""
    unique = sorted({ds.spec.license for ds in datasets})
    return "; ".join(unique)
