# Contributing to Poppy

Thank you for your interest in contributing to **Poppy**! Whether you are a Rust developer, Swift/Kotlin UI engineer, or linguist improving morphological coverage, your contributions are welcome.

Please read our [Code of Conduct](CODE_OF_CONDUCT.md) and [Engineering Rules (`AGENTS.md`)](AGENTS.md) before opening a pull request.

---

## Core Principles

1. **Genuine Morphology Only**: Never add hardcoded word-to-parse lookup tables or ad-hoc regex hacks in Rust to fix a single word. All analyses must come from compiled offline pack data (`lexicon.db`, `*.fst`) processed by real morphological algorithms.
2. **Open-Source Dataset Hygiene**: Only permissive or copyleft open-source datasets may be ingested in `data_pipeline/`. Proprietary or non-commercial datasets (such as LDC SAMA or CLE Urdu) are strictly prohibited.
3. **Hard Performance & Size Gates**:
   - Every language pack must stay strictly **`< 40 MB`** on disk (`verify_pack.py` enforces this).
   - `morph-core` query latency must stay **`< 20 ms` p99** (target `< 5 ms` median).
   - Zero network calls in `morph-core`.
4. **BiDi Safety**: Any morpheme chip rendered in macOS SwiftUI or Android Jetpack Compose must wrap surface text in Unicode First-Strong Isolates (`U+2068` ... `U+2069`) and follow target-language direction (RTL for `ar`, `fa`, `ur`; LTR for `de`, `en`).

---

## Development Setup

### 1. Build Offline Language Packs
```bash
for lang in de en ar fa ur; do
  python3 -m data_pipeline.build_pack --lang "$lang"
  python3 -m data_pipeline.common.verify_pack "packs/${lang}.pack"
done
```

### 2. Run Verification Checks Locally
Before opening a pull request, run all applicable checks:

```bash
# Python ETL tests
pytest data_pipeline/tests

# Rust format, lint, and unit/integration tests
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 50-case golden test oracle
./scripts/run-golden-tests.sh --langs de,en,ar,fa,ur

# Release latency benchmarks
cargo bench -p morph-core
```

For native shell changes:
- **macOS**: `./scripts/build-macos.sh && swift test --package-path apps/macos`
- **Android**: `./scripts/build-android.sh && (cd apps/android && ./gradlew assembleDebug testDebugUnitTest)`

---

## Adding a New Language

See [docs/adding-a-language.md](docs/adding-a-language.md) for a step-by-step guide covering dataset selection, license attribution, Python ETL pack compilation, Rust analyzer implementation, script disambiguation, and golden test cases.

---

## Commit Messages & Pull Requests

- Use [Conventional Commits](https://www.conventionalcommits.org/) (`feat(ar): ...`, `fix(en): ...`, `docs: ...`, `ci: ...`).
- Keep PRs focused on a single feature, bug fix, or language improvement.
- All contributions are licensed under the **GNU General Public License, version 3 or later** (`GPL-3.0-or-later`, see `LICENSE`).
