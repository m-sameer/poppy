---
name: poppy-pack-gate
description: Enforce Poppy's SHA-256 manifest, license isolation, and README sync checks when touching data_pipeline/ or packs/.
---
1. Build the pack: `python3 -m data_pipeline.build_pack --lang <lang>`.
2. Verify it: `python3 -m data_pipeline.common.verify_pack packs/<lang>.pack` and report the size (no hard limit).
3. Confirm `LICENSE-<lang>.txt` and `pack_meta` attribution match upstream sources and no restricted corpora were added.
4. Run `python3 scripts/generate-readme.py` and confirm `git diff README.md` matches the updated manifest stats.

