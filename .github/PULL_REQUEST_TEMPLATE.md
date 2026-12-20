## Summary

<!-- Briefly describe what this PR changes and why. -->

## Checklist

- [ ] **Linguistic Integrity**: No hardcoded word-to-parse lookup tables or regex hacks; all parses derive from compiled pack data.
- [ ] **Immutable Oracle**: `tests/golden_tests.json` was not weakened or edited without explicit justification.
- [ ] **Pack Size & Licensing** *(if ETL changed)*: Every affected pack is `< 40 MB`, passes `python3 -m data_pipeline.common.verify_pack`, and uses only open-source datasets.
- [ ] **Rust Quality** *(if Rust changed)*: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `./scripts/run-golden-tests.sh` pass.
- [ ] **BiDi UI Safety** *(if macOS/Android UI changed)*: All morpheme chips wrap surface strings in Unicode `U+2068` (`FSI`) ... `U+2069` (`PDI`) and respect RTL/LTR direction.
