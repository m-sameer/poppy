# Adding a New Language to Poppy

Poppy's architecture is designed so new languages can be added cleanly without touching native macOS or Android UI code (as long as the script is already supported, or by adding a script variant).

---

## Step 1: Select Open-Source Datasets

Choose permissive or copyleft open-source datasets only (MIT, Apache-2.0, CC BY, CC BY-SA, GPL/LGPL):
- **Lexicon & Glosses**: Kaikki.org / Wiktionary (`wiktextract` JSONL dumps, CC BY-SA 4.0 / GFDL).
- **Inflectional Paradigms**: [UniMorph](https://unimorph.github.io/) (CC BY-SA 3.0).
- **Morphological Rules / FSTs**: [Apertium](https://github.com/apertium) monodix/lexc (GPL-3.0) or permissive open lexicons.

> Never ingest proprietary or non-commercial-only datasets. Every dataset must be pinned in `data_pipeline/langs/<lang>.py` with URL, commit/release ref, license, and attribution.

---

## Step 2: Implement the Python ETL Builder

1. Create `data_pipeline/langs/<lang>.py` implementing `build_<lang>_pack(packs_root, cache_dir=None) -> Path`:
   - Download pinned datasets via `data_pipeline.common.download.download_dataset`.
   - Populate canonical `lexicon.db` tables (`lemmas`, `morph_forms`, optional `mwe_patterns`) using `init_db`, `write_pack_meta`, and `finalize_db`.
   - Compile `surface.fst` and `stems.fst` via `compile_fst_map`.
   - Write `LICENSE-<lang>.txt` and `manifest.json` via `write_pack_license_and_manifest`.
2. Register `<lang>` in `data_pipeline/build_pack.py` and `data_pipeline/common/verify_pack.py`.
3. Verify the pack is strictly **`< 40 MB`** and passes integrity checks:
   ```bash
   python3 -m data_pipeline.build_pack --lang <lang>
   python3 -m data_pipeline.common.verify_pack packs/<lang>.pack
   ```

---

## Step 3: Implement the Rust Analyzer (`morph-core`)

1. Add the new variant to `Language` in `crates/morph-core/src/schema.rs` and `crates/morph-uniffi/src/lib.rs` (including `is_rtl()` if right-to-left).
2. Add orthographic normalization in `crates/morph-core/src/normalize.rs`.
3. Update script detection & language disambiguation in `crates/morph-core/src/script.rs`.
4. Implement `crates/morph-core/src/analyzers/<lang>.rs` using genuine morphological algorithms backed by `surface.fst`, `stems.fst`, and `lexicon.db` (zero hardcoded test-word overrides).
5. Wire the analyzer into `crates/morph-core/src/analyzers/mod.rs` and `crates/morph-core/src/lib.rs`.

---

## Step 4: Add Golden Tests & Benchmarks

1. Propose 10 representative morphological test cases (covering the language's core phenomena) in a PR.
2. Add a Criterion benchmark case in `crates/morph-core/benches/latency_bench.rs` and verify `< 20 ms` p99 latency.
3. Run the full local verification suite from `CONTRIBUTING.md`.
