"""Put a committed sentence-link parser into the pack that is being built."""

from __future__ import annotations

import json
import shutil
import sqlite3
from pathlib import Path

from data_pipeline.common.download import sha256_file

MODELS_DIR = Path(__file__).resolve().parent / "models"


def stage_syntax(conn: sqlite3.Connection, pack_dir: Path, lang: str) -> None:
    """Copy `syntax.bin` and record its training data and accuracy in `pack_meta`."""
    source = MODELS_DIR / lang / "syntax.bin"
    meta = json.loads((MODELS_DIR / lang / "syntax_meta.json").read_text(encoding="utf-8"))
    if sha256_file(source) != meta["syntax_bin_sha256"]:
        raise RuntimeError(
            f"{source} does not match syntax_meta.json: rerun data_pipeline.syntax.export {lang}"
        )
    conn.execute(
        "INSERT OR REPLACE INTO pack_meta (key, value) VALUES (?, ?)",
        ("syntax", json.dumps(meta["pack_meta_syntax"], ensure_ascii=False, sort_keys=True)),
    )
    conn.commit()
    shutil.copyfile(source, pack_dir / "syntax.bin")
