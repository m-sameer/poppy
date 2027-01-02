# Contributing to Poppy

Thank you for your interest in contributing to **Poppy**! Whether you are a Rust developer, Swift/Kotlin UI engineer, or linguist improving morphological coverage, your contributions are welcome.

Please read our [Code of Conduct](CODE_OF_CONDUCT.md) and [Engineering Rules (`AGENTS.md`)](AGENTS.md) before opening a pull request.

---

## Core Principles

1. **Genuine Morphology Only**: Never add hardcoded word-to-parse lookup tables or ad-hoc regex hacks in Rust to fix a single word. All analyses must come from compiled offline pack data (`lexicon.db`, `*.fst`) processed by real morphological algorithms.
2. **Open-Source Dataset Hygiene**: Only permissive or copyleft open-source datasets may be ingested in `data_pipeline/`. Proprietary or non-commercial datasets (such as LDC SAMA or CLE Urdu) are strictly prohibited.
3. **Hard Performance Gates**:
   - `morph-core` query latency must stay **`< 20 ms` p99** (target `< 5 ms` median).
   - Zero network calls in `morph-core`.
4. **BiDi Safety**: Any morpheme chip rendered in macOS SwiftUI or Android Jetpack Compose must wrap surface text in Unicode First-Strong Isolates (`U+2068` ... `U+2069`) and follow target-language direction (RTL for `ar`, `fa`; LTR for `de`).

---

## Development Setup

### 0. Install the Git Hooks

```bash
pipx install pre-commit   # or: brew install pre-commit
pre-commit install        # sets up both the pre-commit and the commit-msg hook
```

Before each commit the hooks format and lint the files you changed. If a hook changes a file, look at the change, `git add` it and commit again. To run everything: `pre-commit run --all-files`. Continuous integration runs the same hooks.

| Files                 | Tool                                                       | Settings                                      |
| :-------------------- | :--------------------------------------------------------- | :-------------------------------------------- |
| Python                | [ruff](https://docs.astral.sh/ruff/)                       | `ruff.toml`                                   |
| Rust                  | rustfmt; clippy in continuous integration                  | defaults                                      |
| Swift                 | [SwiftFormat](https://github.com/nicklockwood/SwiftFormat) | `.swiftformat`                                |
| Kotlin                | [ktlint](https://pinterest.github.io/ktlint/) (needs Java) | `.editorconfig`                               |
| Shell                 | shfmt, shellcheck                                          | `.pre-commit-config.yaml`                     |
| GitHub workflows      | actionlint                                                 | defaults                                      |
| Markdown, YAML, JSON  | prettier                                                   | `.prettierrc.yml`                             |
| Tables in `README.md` | cog, from `scripts/readme_gen/`                            | edit the generator or the data, not the table |

The first run takes a few minutes, as the tools are fetched and built. To keep `git blame` useful across the commits that only reformat, run `git config blame.ignoreRevsFile .git-blame-ignore-revs` once.

### 1. Build Offline Language Packs

```bash
for lang in ar de fa; do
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

# Golden test oracle
./scripts/run-golden-tests.sh --langs ar,de,fa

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

Commit messages and pull request titles follow [Conventional Commits](https://www.conventionalcommits.org/). The commit-msg hook and continuous integration check them.

```text
<type>(<scope>): <what changes, in the imperative>
```

| Type                | For                                          |
| :------------------ | :------------------------------------------- |
| `feat`              | something new for the people who use Poppy   |
| `fix`               | a bug                                        |
| `perf`              | the same result, faster or smaller           |
| `refactor`, `style` | code that behaves as before; formatting only |
| `docs`, `test`      | documentation; tests                         |
| `build`, `ci`       | dependencies, packaging, tools; workflows    |
| `chore`, `revert`   | upkeep such as releases; undoing a commit    |

- The scope is optional: a language (`ar`, `de`, `fa`), a part (`core`, `etl`, `cli`, `uniffi`, `macos`, `ios`, `android`, `ui`) or `deps`.
- The types decide the next version number; see [`SPEC.md §13`](SPEC.md#13-versions--releases).
- Mark a breaking change with `!` and explain it in the text: `feat(ar)!: vowel Arabic with Ichkil`.
- Keep a pull request to one feature, bug fix or language improvement.
- All contributions are licensed under the **GNU General Public License, version 3 or later** (`GPL-3.0-or-later`, see `LICENSE`).
