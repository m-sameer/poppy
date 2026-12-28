---
description: Iterate on a pack optimization target until size, golden tests, and latency budgets all pass
---

Target: $ARGUMENTS

Follow this closed loop until all criteria pass:
1. Measure current pack sizes in `packs/` and baseline latency with `cargo bench -p morph-core`.
2. Implement one clean optimization at a time (e.g., string deduplication or dictionary-compressed glosses/etymologies).
3. Rebuild the affected pack(s), run `verify_pack.py`, run `./scripts/run-golden-tests.sh`, and re-run `cargo bench -p morph-core`.
4. Do not stop until every pack is strictly under the target size, all 120 golden tests pass, and p99 latency stays under 1 ms.

Invoke it inside opencode with:
/pack-goal Compress packs/de.pack and packs/en.pack under 28 MB while keeping p99 under 1 ms
