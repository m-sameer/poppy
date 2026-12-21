#!/usr/bin/env bash
# Latency guard (AGENTS.md §4): fail if any morph-core bench case's
# criterion upper estimate exceeds 10 ms (half the 20 ms p99 gate, so
# regressions are caught with headroom). Runs the latency bench with
# reduced sampling for CI speed; override via BENCH_SAMPLE_SIZE if needed.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

BENCH_OUT="$(mktemp)"
trap 'rm -f "$BENCH_OUT"' EXIT

echo "==> Running morph-core latency bench (guard threshold: 10 ms)"
cargo bench -p morph-core --bench latency_bench -- \
  --sample-size "${BENCH_SAMPLE_SIZE:-20}" \
  --warm-up-time 1 --measurement-time 2 >"$BENCH_OUT" 2>&1 || {
    tail -20 "$BENCH_OUT"
    exit 1
  }
grep -E "^morph_core_queries|time:" "$BENCH_OUT" || true

python3 "$REPO_ROOT/scripts/check_latency.py" "$BENCH_OUT" "${LATENCY_THRESHOLD_MS:-10}"
