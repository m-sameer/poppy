#!/bin/bash
#
# AI Task Orchestration Script for Poppy
#
# Automatically selects the optimal model for a given task and executes
# AI-assisted workflows.
#
# Usage:
#   ./scripts/orchestrate-ai-task.sh <task_type> [additional_args...]
#
# Examples:
#   ./scripts/orchestrate-ai-task.sh feature_implementation --file src/main.rs
#   ./scripts/orchestrate-ai-task.sh code_reviews --pr 123
#   ./scripts/orchestrate-ai-task.sh ci_cd_pipelines --workflow ci.yml
#

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

log_info() {
    echo -e "${BLUE}[INFO]${NC} $1"
}

log_success() {
    echo -e "${GREEN}[SUCCESS]${NC} $1"
}

log_warning() {
    echo -e "${YELLOW}[WARNING]${NC} $1"
}

log_error() {
    echo -e "${RED}[ERROR]${NC} $1" >&2
}

# Check arguments
if [[ $# -lt 1 ]]; then
    echo "Usage: $0 <task_type> [additional_args...]"
    echo ""
    echo "Available task types:"
    "$SCRIPT_DIR/select-model.sh" --list-tasks | head -20
    exit 1
fi

TASK_TYPE="$1"
shift

# Select the optimal model for this task
log_info "Selecting optimal model for task: $TASK_TYPE"

MODEL_OUTPUT=$("$SCRIPT_DIR/select-model.sh" --task "$TASK_TYPE" --output env 2>&1) || {
    log_error "Failed to select model: $MODEL_OUTPUT"
    exit 1
}

# Parse environment variables from output
while IFS='=' read -r key value; do
    case "$key" in
        MODEL_ID) export MODEL_ID="$value" ;;
        MODEL_VARIANT) export MODEL_VARIANT="$value" ;;
        MODEL_TIER) export MODEL_TIER="$value" ;;
        TASK_TYPE) export SELECTED_TASK_TYPE="$value" ;;
    esac
done <<< "$MODEL_OUTPUT"

log_success "Selected model: $MODEL_ID"
log_info "  Variant: $MODEL_VARIANT"
log_info "  Tier: $MODEL_TIER"
log_info "  Task: $SELECTED_TASK_TYPE"

# Export for child processes
export MODEL_ID
export MODEL_VARIANT
export MODEL_TIER
export TASK_TYPE="$SELECTED_TASK_TYPE"

# Log the full command that would be executed
log_info "Ready to execute AI-assisted task"
log_info "Environment variables set:"
log_info "  MODEL_ID=$MODEL_ID"
log_info "  MODEL_VARIANT=$MODEL_VARIANT"
log_info "  MODEL_TIER=$MODEL_TIER"

# If additional arguments provided, show them
if [[ $# -gt 0 ]]; then
    log_info "Additional arguments: $*"
fi

# Placeholder for actual AI task execution
# This is where you would integrate with your AI orchestration framework
# For example:
# - Call an AI API with the selected model
# - Run a local inference server
# - Trigger an OpenCode session with the model
#
# Example integration point:
# if command -v opencode &> /dev/null; then
#     opencode --model "$MODEL_ID" --variant "$MODEL_VARIANT" --task "$TASK_TYPE" "$@"
# else
log_info "No AI execution backend configured."
log_info "Model selection complete. Use environment variables in your orchestration:"
log_info "  MODEL_ID=$MODEL_ID"
log_info "  MODEL_VARIANT=$MODEL_VARIANT"
log_info "  MODEL_TIER=$MODEL_TIER"
# fi

log_success "Task orchestration setup complete!"
