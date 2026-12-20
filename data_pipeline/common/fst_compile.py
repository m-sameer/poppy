"""Compile BurntSushi .fst maps and optional AT&T -> .rfst transducers."""

from __future__ import annotations

import shutil
import subprocess
import tempfile
from pathlib import Path
from typing import Iterable

FST_BUILDER_DIR = Path(__file__).resolve().parent.parent / "tools" / "fst_builder"
FST_BUILDER_BIN = FST_BUILDER_DIR / "target" / "release" / "poppy-fst-builder"


def ensure_fst_builder() -> Path:
    """Build the Rust poppy-fst-builder helper if not already compiled."""
    if FST_BUILDER_BIN.exists():
        return FST_BUILDER_BIN
    cargo = shutil.which("cargo")
    if not cargo:
        raise RuntimeError(
            "cargo not found on PATH; required at ETL build time to compile BurntSushi .fst maps."
        )
    print(f"[fst_compile] Building {FST_BUILDER_BIN.name} ...")
    subprocess.run(
        [cargo, "build", "--release"],
        cwd=str(FST_BUILDER_DIR),
        check=True,
    )
    if not FST_BUILDER_BIN.exists():
        raise RuntimeError(f"Expected FST builder binary at {FST_BUILDER_BIN}")
    return FST_BUILDER_BIN


def compile_fst_map(
    entries: Iterable[tuple[str, int]],
    output_path: Path,
) -> int:
    """Compile (key, u64) pairs into a BurntSushi fst::Map binary.

    Keys are deduplicated (keeping the first seen value per key) and sorted
    strictly by UTF-8 byte order as required by BurntSushi `fst::MapBuilder`.
    """
    dedup: dict[bytes, int] = {}
    for key, val in entries:
        if not key or "\t" in key or "\n" in key or "\r" in key:
            continue
        if val < 0 or val > (1 << 64) - 1:
            raise ValueError(f"FST value out of u64 range for key {key!r}: {val}")
        kb = key.encode("utf-8")
        if kb not in dedup:
            dedup[kb] = val

    sorted_items = sorted(dedup.items(), key=lambda kv: kv[0])
    builder_bin = ensure_fst_builder()
    output_path.parent.mkdir(parents=True, exist_ok=True)

    with tempfile.NamedTemporaryFile(
        mode="wb", suffix=".tsv", delete=False
    ) as tmp:
        tmp_path = Path(tmp.name)
        for kb, val in sorted_items:
            tmp.write(kb)
            tmp.write(b"\t")
            tmp.write(str(val).encode("ascii"))
            tmp.write(b"\n")

    try:
        subprocess.run(
            [str(builder_bin), str(tmp_path), str(output_path)],
            check=True,
        )
    finally:
        tmp_path.unlink(missing_ok=True)

    return len(sorted_items)


def validate_att_fst(att_path: Path) -> int:
    """Validate an AT&T text FST file and return the number of arcs/final states."""
    if not att_path.exists():
        raise FileNotFoundError(f"AT&T FST file not found: {att_path}")
    transitions = 0
    with att_path.open("r", encoding="utf-8") as f:
        for line_no, raw in enumerate(f, start=1):
            line = raw.strip()
            if not line:
                continue
            cols = line.split("\t")
            if len(cols) not in (1, 2, 4, 5):
                raise ValueError(
                    f"Invalid AT&T FST format at {att_path}:{line_no} ({len(cols)} columns)"
                )
            int(cols[0])
            if len(cols) >= 4:
                int(cols[1])
            transitions += 1
    return transitions
