"""Synchronization helpers for README.md cog blocks."""

import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
README_PATH = ROOT / "README.md"


def check_readme_sync() -> bool:
    """Check if README.md is in sync with cog blocks.

    Returns True if running cog -r would produce no changes.
    """
    result = subprocess.run(
        ["cog", "--check", str(README_PATH)],
        capture_output=True,
        text=True,
        cwd=ROOT,
    )
    return result.returncode == 0


def generate_full_readme() -> None:
    """Run cog to regenerate all dynamic blocks in README.md."""
    # -P: the cog blocks use print() for output (not cog.outl())
    # -c: keep the (sum:) checksums so out-of-band edits are detected
    subprocess.run(
        ["cog", "-r", "-c", "-P", str(README_PATH)],
        check=True,
        cwd=ROOT,
    )
    print(f"[readme_gen] Updated {README_PATH} with cogapp.")
