#!/bin/bash
#
# Model Selection Helper for Poppy Orchestration
#
# Selects the optimal AI model based on task type.
# Wraps the Python model-router.py for easy shell integration.
#
# Usage:
#   ./scripts/select-model.sh <task_type> [output_format]
#
# Examples:
#   ./scripts/select-model.sh feature_implementation
#   ./scripts/select-model.sh ci_cd_pipelines json
#   ./scripts/select-model.sh quick_edits env
#   ./scripts/select-model.sh --list-tasks
#   ./scripts/select-model.sh --list-models
#
# Output formats:
#   text - Human readable (default)
#   json - JSON object
#   env  - Environment variables (MODEL_ID, MODEL_VARIANT, etc.)
#   shell - Just the model ID (for direct use in commands)
#

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# Check for Python 3.11+ with tomllib, or fallback to tomli
PYTHON_CMD="python3"

# Verify Python is available
if ! command -v "$PYTHON_CMD" &> /dev/null; then
    echo "Error: Python 3 is required but not found" >&2
    exit 1
fi

# Run the model router
exec "$PYTHON_CMD" "$SCRIPT_DIR/model-router.py" "$@"
