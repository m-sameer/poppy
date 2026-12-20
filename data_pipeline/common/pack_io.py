"""Pack manifest and license file writers."""

from __future__ import annotations

import json
from datetime import datetime, timezone
from pathlib import Path
from typing import Iterable

from data_pipeline.common.download import (
    DownloadedDataset,
    build_license_text,
    sha256_file,
    summarize_licenses,
)
from data_pipeline.common.schema_sql import SCHEMA_VERSION


def write_pack_license_and_manifest(
    pack_dir: Path,
    *,
    lang: str,
    pack_version: str,
    datasets: Iterable[DownloadedDataset],
    built_at: str | None = None,
) -> Path:
    """Write LICENSE-<lang>.txt and manifest.json with SHA-256 of every pack file."""
    ds_list = list(datasets)
    license_path = pack_dir / f"LICENSE-{lang}.txt"
    license_path.write_text(build_license_text(lang, ds_list), encoding="utf-8")

    ts = built_at or datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    files_meta: dict[str, dict[str, object]] = {}
    total_bytes = 0
    for p in sorted(pack_dir.rglob("*")):
        if not p.is_file() or p.name == "manifest.json":
            continue
        rel = p.relative_to(pack_dir).as_posix()
        size = p.stat().st_size
        total_bytes += size
        files_meta[rel] = {
            "size_bytes": size,
            "sha256": sha256_file(p),
        }

    manifest = {
        "lang": lang,
        "pack_version": pack_version,
        "schema_version": SCHEMA_VERSION,
        "built_at": ts,
        "total_bytes": total_bytes,
        "licenses_summary": summarize_licenses(ds_list),
        "datasets": [ds.to_manifest_dict() for ds in ds_list],
        "files": files_meta,
    }
    manifest_path = pack_dir / "manifest.json"
    manifest_path.write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    return manifest_path
