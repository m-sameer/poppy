# OpenCode Model Routing - Quick Start

## What Was Set Up

This directory contains configuration for **automatic model selection** in OpenCode based on task type. Different models are optimized for different work:

| Model | Best For | Cost |
|-------|----------|------|
| **Qwen 3.5 397B** | Architecture, complex refactors, code reviews | Highest |
| **Devstral 2 123B** | DevOps, CI/CD, infrastructure | High |
| **Apertus 70B** | Daily development, features, tests | Medium |
| **Qwen 3 Coder Next** | Code generation, algorithms | Medium |
| **Gemma 4 31B** | Explanations, learning | Low |
| **DeepSeek V4 Flash** | Quick edits, simple Q&A | Lowest |

## Usage

### Option 1: Task Runner Script (Recommended)

```bash
# Run a task with the optimal model
./scripts/opencode-task <task_type> "<your prompt>"

# Examples:
./scripts/opencode-task feature "Add caching to pack loading"
./scripts/opencode-task review "Review changes in crates/morph-core/"
./scripts/opencode-task devops "Create release workflow"
./scripts/opencode-task quick "Fix clippy warnings"
./scripts/opencode-task test "Write unit tests for analyzer"
./scripts/opencode-task explain "How does FST compilation work?"
```

### Option 2: Shell Aliases

Add to `~/.zshrc`:
```bash
alias oc-task='cd /Users/sameer/Downloads/Library/poppy && ./scripts/opencode-task'
alias oc-review='oc-task review'
alias oc-feature='oc-task feature'
alias oc-devops='oc-task devops'
alias oc-quick='oc-task quick'
```

Then:
```bash
oc-review "Check the new analyzer implementation"
oc-devops "Add caching to CI pipeline"
```

### Option 3: Direct Model Selection

```bash
# Get model for a task type
./scripts/select-model.sh feature_implementation

# Output as environment variables
eval "$(./scripts/select-model.sh ci_cd_pipelines env)"
echo "Using $MODEL_ID"
```

## Files Created

| File | Purpose |
|------|---------|
| `.opencode/models.toml` | Model definitions and task routing table |
| `.opencode/config.toml` | OpenCode configuration with pattern matching |
| `.opencode/commands.toml` | Pre-defined commands with prompts |
| `.opencode/SETUP.md` | Detailed setup guide |
| `.opencode/INTEGRATION_EXAMPLES.md` | Integration patterns |
| `scripts/model-router.py` | Python model selection library |
| `scripts/select-model.sh` | Shell wrapper for model selection |
| `scripts/opencode-task` | OpenCode task runner |

## Task Types

```
heavy          → Qwen 3.5 397B (architecture, complex refactors)
standard       → Apertus 70B (daily development)
fast           → DeepSeek V4 Flash (quick edits)
coder          → Qwen 3 Coder Next (code generation)
devops         → Devstral 2 123B (CI/CD, infrastructure)
explainer      → Gemma 4 31B (learning, explanations)
review         → Qwen 3.5 397B (code reviews)
test           → Apertus 70B (test generation)
docs           → Apertus 70B (documentation)
rust           → Qwen 3.5 397B (Rust-specific)
python         → Apertus 70B (Python/ETL)
```

## How It Works

1. **You run**: `./scripts/opencode-task review "Check auth changes"`
2. **Script selects**: Qwen 3.5 397B (best for reviews)
3. **OpenCode spawns**: With the selected model
4. **Result**: Optimal model for the task, cost savings on simple tasks

## Next Steps

1. **Add shell aliases** (see SETUP.md)
2. **Try it out**: `./scripts/opencode-task quick "List files in src/"`
3. **Customize**: Edit `.opencode/models.toml` to add your own task types

## Verify Setup

```bash
# Test model selection
./scripts/opencode-task --help

# List available models
./scripts/select-model.sh --list-models

# List task types
./scripts/select-model.sh --list-tasks
```
