---
description: Run Poppy's Rust, Python ETL, and golden test gates and diagnose any failures
---

Current changed files:
!`git status --short`

Run the relevant checks for the changed paths (`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `pytest data_pipeline/tests`, `./scripts/run-golden-tests.sh`), fix any failures, and report the final pass/fail summary with benchmark latency if `crates/morph-core` changed.
