# Engineering Rules for Coding Agents (`AGENTS.md`)

All coding agents (and human contributors) working in the **Poppy** repository MUST obey these non-negotiable engineering rules. Any pull request or phase checkpoint that violates these rules is automatically rejected.

---

## 1. Linguistic Integrity (No Fakes, No Hacks)

1. **Never fabricate morphological analyses.**
   - Do **NOT** write ad-hoc regex-only stemmers, hardcode word-to-parse lookup tables in Rust, or add special-case `if surface == "..."` branches to pass test cases.
   - Every morphological parse MUST come from compiled linguistic pack data (`lexicon.db`, `*.fst`, `*.rfst` / `*.hfstol`) processed by genuine morphological algorithms (CharSplit + Fugenlaute compounding, separable-verb reconstruction, CAMeL-style 3-part compatibility analysis, ZWNJ restoration, or compiled Apertium FSTs).
2. **Never weaken or edit `tests/golden_tests.json`.**
   - `tests/golden_tests.json` is the **immutable linguistic test oracle**.
   - Do **NOT** modify expected lemmas, morpheme breakdowns, UniMorph tags, or delete/skip test cases to make failing tests pass.
   - If you believe a golden test case contains a genuine linguistic error, STOP and escalate it to the human maintainer in your response—never edit the file unilaterally.

---

## 2. Strict Layer Decoupling

| Layer             | Directory                      | Allowed Dependencies                                            | Strictly Forbidden                                                                              |
| :---------------- | :----------------------------- | :-------------------------------------------------------------- | :---------------------------------------------------------------------------------------------- |
| **Python ETL**    | `data_pipeline/`               | Python 3.11+, SQLite, FST/HFST build tools, dataset downloaders | Importing or invoking Swift/Kotlin; shipping Python inside macOS/Android apps                   |
| **Rust Core**     | `crates/morph-core/`           | Pure Rust crates + bundled SQLite + mmap FSTs                   | Network I/O, Python FFI, AppKit/UIKit/Android JNI calls, `include_bytes!` of language pack data |
| **UniFFI Bridge** | `crates/morph-uniffi/`         | `morph-core`, `uniffi`                                          | Business logic or morphological rules (thin API delegation only)                                |
| **Native Shells** | `apps/macos/`, `apps/android/` | OS UI/capture APIs + UniFFI-generated bindings                  | Any morphological parsing, regex stripping, stem lookup, or SQLite queries                      |

- **Data-Code Separation for Licensing:** Never embed compiled language pack files (`packs/<lang>.pack/`) into Rust binaries via `include_bytes!`. Language packs MUST be loaded from disk at runtime to preserve copyleft/ShareAlike data isolation.

---

## 3. Dataset & Licensing Hygiene

1. **Only open-source permissive or copyleft datasets** listed in `SPEC.md §9` may be ingested by `data_pipeline/`.
2. **Strictly prohibited datasets:**
   - **CLE Urdu Lexical Data** (academic/non-commercial only).
   - **CAMeL `calima-msa-s31` / LDC SAMA** (proprietary LDC license).
3. Every compiled pack MUST contain populated `datasets_json` and `licenses_summary` keys in `pack_meta` and pass `data_pipeline/common/verify_pack.py`.

---

## 4. Performance Budgets

1. **Pack Size:** No hard limit (the 40 MB cap was lifted by the maintainer, 2026-12-26). `verify_pack.py` reports the size; mention large increases in the pull request, because phones download these packs.
2. **Latency Gate:** `morph-core` query latency MUST remain **`< 20 ms` p99** (target `< 5 ms` median) as measured by `cargo bench -p morph-core` on release builds.
3. **Zero Cloud Calls:** `morph-core` MUST NOT link an HTTP client or perform any network I/O.

---

## 5. Mandatory Local Verification Before Completing Any Phase

Before declaring any task or roadmap phase complete, you MUST run and report the exact output of all applicable checks:

- **Every change:** `pre-commit run --all-files` (formatters and linters). Commit messages follow Conventional Commits (`CONTRIBUTING.md`).
- **Python ETL changes:**
  - `python -m data_pipeline.build_pack --lang <lang>`
  - `python -m data_pipeline.common.verify_pack packs/<lang>.pack`
  - `pytest data_pipeline/tests`
- **Rust Core / CLI / UniFFI changes:**
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - `./scripts/run-golden-tests.sh --langs <enabled_langs>`
  - `cargo bench -p morph-core` (verify p99 `< 20 ms`)
- **macOS / Android changes:**
  - `./scripts/build-macos.sh` + Swift smoke tests (`swift test` / `xcodebuild test`)
  - `./scripts/build-android.sh` + Gradle unit/smoke tests (`./gradlew testDebugUnitTest`)

Never claim a build or test passes without having executed it in the current workspace after your final edit.

---

## 6. Code & Schema Discipline

1. **Single Source of Truth:** All types, SQLite tables, UniFFI signatures, and BiDi UI rules MUST conform to `SPEC.md`. If an implementation discovery requires a spec change, update `SPEC.md` explicitly and document the rationale.
2. **BiDi Safety in UI:** Every morpheme chip rendered in SwiftUI or Jetpack Compose MUST wrap its surface string in Unicode `U+2068` (`FSI`) ... `U+2069` (`PDI`) and respect the target language's layout direction (RTL for `ar`, `fa`, `ur`; LTR for `de`, `en`).
3. **Zero Silent Failures:** Never swallow errors with empty `catch {}` or `.unwrap_or_default()` on pack loading or FST decoding; surface typed `MorphError` variants cleanly across UniFFI.
