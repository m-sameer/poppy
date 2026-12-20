"""CLI entry point for compiling Poppy offline language packs."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from data_pipeline.common.verify_pack import verify_pack

REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_PACKS_DIR = REPO_ROOT / "packs"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Build an offline Poppy morphological language pack."
    )
    parser.add_argument(
        "--lang",
        required=True,
        choices=["de", "en", "ar", "fa", "ur", "he", "hi", "az", "bn", "pa", "tr", "sd"],
        help="Target language ISO 639-1 code (de, en, ar, fa, ur, he, hi, az, bn, pa, tr, sd)",
    )
    parser.add_argument(
        "--packs-dir",
        type=Path,
        default=DEFAULT_PACKS_DIR,
        help="Output directory for <lang>.pack (default: packs/)",
    )
    parser.add_argument(
        "--cache-dir",
        type=Path,
        default=None,
        help="Optional override for dataset download cache directory",
    )
    parser.add_argument(
        "--no-verify",
        action="store_true",
        help="Skip automatic verify_pack check after build",
    )
    args = parser.parse_args(argv)

    if args.lang == "de":
        from data_pipeline.langs.de import build_de_pack

        pack_dir = build_de_pack(args.packs_dir, cache_dir=args.cache_dir)
    elif args.lang == "en":
        from data_pipeline.langs.en import build_en_pack

        pack_dir = build_en_pack(args.packs_dir, cache_dir=args.cache_dir)
    elif args.lang == "ar":
        from data_pipeline.langs.ar import build_ar_pack

        pack_dir = build_ar_pack(args.packs_dir, cache_dir=args.cache_dir)
    elif args.lang == "fa":
        from data_pipeline.langs.fa import build_fa_pack

        pack_dir = build_fa_pack(args.packs_dir, cache_dir=args.cache_dir)
    elif args.lang == "ur":
        from data_pipeline.langs.ur import build_ur_pack

        pack_dir = build_ur_pack(args.packs_dir, cache_dir=args.cache_dir)
    elif args.lang == "he":
        from data_pipeline.langs.he import build_he_pack

        pack_dir = build_he_pack(args.packs_dir, cache_dir=args.cache_dir)
    elif args.lang == "hi":
        from data_pipeline.langs.hi import build_hi_pack

        pack_dir = build_hi_pack(args.packs_dir, cache_dir=args.cache_dir)
    elif args.lang == "az":
        from data_pipeline.langs.az import build_az_pack

        pack_dir = build_az_pack(args.packs_dir, cache_dir=args.cache_dir)
    elif args.lang == "bn":
        from data_pipeline.langs.bn import build_bn_pack

        pack_dir = build_bn_pack(args.packs_dir, cache_dir=args.cache_dir)
    elif args.lang == "pa":
        from data_pipeline.langs.pa import build_pa_pack

        pack_dir = build_pa_pack(args.packs_dir, cache_dir=args.cache_dir)
    elif args.lang == "tr":
        from data_pipeline.langs.tr import build_tr_pack

        pack_dir = build_tr_pack(args.packs_dir, cache_dir=args.cache_dir)
    elif args.lang == "sd":
        from data_pipeline.langs.sd import build_sd_pack

        pack_dir = build_sd_pack(args.packs_dir, cache_dir=args.cache_dir)
    else:
        print(f"Unsupported language: {args.lang}", file=sys.stderr)
        return 2

    if not args.no_verify:
        summary = verify_pack(pack_dir)
        print(
            f"[build_pack] Verified {args.lang}.pack: {summary['total_mb']} MB, "
            f"{summary['lemmas']} lemmas, {summary['morph_forms']} forms."
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
