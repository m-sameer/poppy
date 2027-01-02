#!/usr/bin/env python3
"""Legacy CLI wrapper for cog-based README generation.

For pre-commit, use: cog -r README.md
For manual use: python3 scripts/generate-readme.py --check

This script is retained for backward compatibility. New development should use
cogapp directly or import from scripts/readme_gen/.
"""

import sys
from pathlib import Path

# Add scripts/ to path for readme_gen import
ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))

from readme_gen import check_readme_sync, generate_full_readme  # noqa: E402


def main(argv: list[str] | None = None) -> int:
    if "--check" in (argv or []):
        return 0 if check_readme_sync() else 1
    generate_full_readme()
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
