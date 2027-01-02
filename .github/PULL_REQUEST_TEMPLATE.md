## Summary

<!-- Briefly describe what this PR changes and why. -->

## Checklist

- [ ] **Style**: `pre-commit run --all-files` passes, and the title follows [Conventional Commits](../CONTRIBUTING.md#commit-messages--pull-requests).
- [ ] **Linguistic Integrity**: No hardcoded word-to-parse lookup tables or regex hacks; all parses derive from compiled pack data.
- [ ] **Immutable Oracle**: `tests/golden_tests.json` was not weakened or edited without explicit justification.
- [ ] **Pack Size & Licensing** _(if ETL changed)_: Every affected pack passes `python3 -m data_pipeline.common.verify_pack`, and uses only open-source datasets.
- [ ] **Rust Quality** _(if Rust changed)_: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `./scripts/run-golden-tests.sh` pass.
- [ ] **BiDi UI Safety** _(if macOS/Android UI changed)_: All morpheme chips wrap surface strings in Unicode `U+2068` (`FSI`) ... `U+2069` (`PDI`) and respect RTL/LTR direction.
