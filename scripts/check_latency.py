#!/usr/bin/env python3
"""Latency guard parser: fail if any criterion bench upper estimate
exceeds the threshold (default 10 ms, half the AGENTS.md §4 20 ms gate).

Usage: check_latency.py <bench_output_file> [threshold_ms]
"""

import re
import sys

UNIT_TO_MS = {"ns": 1e-6, "µs": 1e-3, "us": 1e-3, "ms": 1.0, "s": 1000.0}
PATTERN = re.compile(r"time:\s*\[\s*([\d.]+)\s*(\S+)\s+([\d.]+)\s*(\S+)\s+([\d.]+)\s*(\S+)\s*\]")


def main() -> int:
    if len(sys.argv) < 2:
        print("usage: check_latency.py <bench_output_file> [threshold_ms]", file=sys.stderr)
        return 2
    threshold_ms = float(sys.argv[2]) if len(sys.argv) > 2 else 10.0

    with open(sys.argv[1], encoding="utf-8", errors="replace") as fh:
        text = fh.read()

    worst = 0.0
    worst_line = ""
    found = 0
    for line in text.splitlines():
        match = PATTERN.search(line)
        if not match:
            continue
        found += 1
        # Upper estimate is the third value in criterion's [low mean high].
        upper_ms = float(match.group(5)) * UNIT_TO_MS[match.group(6)]
        if upper_ms > worst:
            worst = upper_ms
            worst_line = line.strip()

    if found == 0:
        print("ERROR: no criterion timings parsed from bench output", file=sys.stderr)
        return 1
    print(f"Worst bench upper estimate: {worst:.3f} ms ({worst_line})")
    if worst > threshold_ms:
        print(
            f"ERROR: worst bench case {worst:.3f} ms exceeds {threshold_ms} ms guard",
            file=sys.stderr,
        )
        return 1
    print(f"Latency guard PASS (<= {threshold_ms} ms)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
