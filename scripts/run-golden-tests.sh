#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LANGS="de,en,ar,fa,ur,he,hi,az,sd,pa,bn,tr"
PACKS_DIR="${ROOT_DIR}/packs"
ORACLE="${ROOT_DIR}/tests/golden_tests.json"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --langs)
      LANGS="$2"
      shift 2
      ;;
    --packs)
      PACKS_DIR="$2"
      shift 2
      ;;
    --oracle)
      ORACLE="$2"
      shift 2
      ;;
    *)
      echo "Unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

cd "${ROOT_DIR}"
cargo run --release -p morph-cli -- golden \
  --packs "${PACKS_DIR}" \
  --oracle "${ORACLE}" \
  --langs "${LANGS}"
