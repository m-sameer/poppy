# OpenCode Model Routing Setup

This directory configures OpenCode to automatically use the optimal model for different task types.

## Quick Start

### Using the Task Runner Script

```bash
# Run a task with the optimal model
./scripts/opencode-task <task_type> "<your prompt>"

# Examples:
./scripts/opencode-task feature "Implement caching for pack loading"
./scripts/opencode-task review "Review changes in src/"
./scripts/opencode-task ci_cd "Add caching to CI workflow"
./scripts/opencode-task quick "Fix typo in README.md"
./scripts/opencode-task test "Write tests for morph-core"
./scripts/opencode-task explain "How does the FST compilation work?"
```

### Task Types

| Task Type | Model | Use Case |
|-----------|-------|----------|
| `heavy` | Qwen 3.5 397B | Architecture, complex refactors |
| `standard` | Apertus 70B | Regular development |
| `fast` | DeepSeek V4 Flash | Quick edits |
| `coder` | Qwen 3 Coder Next | Code generation |
| `devops` | Devstral 2 123B | CI/CD, infrastructure |
| `explainer` | Gemma 4 31B | Learning, explanations |
| `review` | Qwen 3.5 397B | Code reviews |
| `test` | Apertus 70B | Test generation |
| `docs` | Apertus 70B | Documentation |
| `rust` | Qwen 3.5 397B | Rust-specific tasks |
| `python` | Apertus 70B | Python/ETL tasks |

## Shell Aliases (Recommended)

Add these to your `~/.zshrc` or `~/.bashrc`:

```bash
# OpenCode task shortcuts
alias oc-task='cd /Users/sameer/Downloads/Library/poppy && ./scripts/opencode-task'
alias oc-review='oc-task review'
alias oc-feature='oc-task feature'
alias oc-fix='oc-task fix'
alias oc-test='oc-task test'
alias oc-docs='oc-task docs'
alias oc-devops='oc-task devops'
alias oc-quick='oc-task quick'
alias oc-explain='oc-task explain'

# Model selection
alias oc-models='python3 /Users/sameer/Downloads/Library/poppy/scripts/model-router.py --list-models'
alias oc-tasks='python3 /Users/sameer/Downloads/Library/poppy/scripts/model-router.py --list-tasks'
```

Then reload your shell:
```bash
source ~/.zshrc  # or source ~/.bashrc
```

### Usage with aliases:
```bash
oc-review "Check the new FST implementation"
oc-feature "Add support for compound word analysis"
oc-devops "Create GitHub Action for release"
```

## Configuration Files

### `models.toml`
Defines available models and their task mappings:
```toml
[models.heavy]
id = "academiccloud/qwen3.5-397b-a17b"
variant = "high"
use_cases = ["architectural_decisions", "complex_refactors"]

[routing]
architectural_decisions = "heavy"
feature_implementation = "standard"
```

### `config.toml`
OpenCode-specific configuration with task pattern matching:
```toml
[models.tasks.heavy]
pattern = ["architect", "refactor.*multiple"]
model = "academiccloud/qwen3.5-397b-a17b"
```

### `commands.toml`
Pre-defined OpenCode commands with prompts:
```toml
[commands.review]
description = "Review code"
model = "academiccloud/qwen3.5-397b-a17b"
prompt = "Review the following code..."
```

## Adding Custom Task Types

1. Edit `.opencode/models.toml`
2. Add routing entry:
```toml
[routing]
my_custom_task = "standard"  # or heavy, fast, coder, devops, explainer
```

3. (Optional) Add to `scripts/opencode-task` switch statement

## Integration with Existing Workflows

### Pre-commit Hook
```bash
#!/bin/bash
# .git/hooks/pre-commit
./scripts/opencode-task quick "Check for common issues in staged changes"
```

### Git Alias
```bash
# Add to ~/.gitconfig
[alias]
    oc-review = "!f() { cd $(git rev-parse --show-toplevel) && ./scripts/opencode-task review \"$@\"; }; f"
```

Usage:
```bash
git oc-review "Check the authentication changes"
```

### VS Code Integration

Add to `.vscode/settings.json`:
```json
{
  "terminal.integrated.env.osx": {
    "OPENCODE_MODEL": "academiccloud/apertus-70b-instruct-2509",
    "OPENCODE_VARIANT": "medium"
  }
}
```

Task configuration (`.vscode/tasks.json`):
```json
{
  "version": "2.0.0",
  "tasks": [
    {
      "label": "OpenCode: Review Changes",
      "type": "shell",
      "command": "${workspaceFolder}/scripts/opencode-task",
      "args": ["review", "${input:prompt}"],
      "problemMatcher": [],
      "inputs": [
        {
          "id": "prompt",
          "type": "promptString",
          "description": "Enter your request"
        }
      ]
    }
  ]
}
```

## Model Selection Logic

The system selects models based on:

1. **Explicit task type** - You specify `review`, `feature`, etc.
2. **Pattern matching** - Config matches keywords in your prompt
3. **Fallback** - Defaults to `standard` tier (Apertus 70B)

### Priority:
1. Command-line task type (highest)
2. Pattern match in `config.toml`
3. Routing table in `models.toml`
4. Default model (lowest)

## Troubleshooting

### Model not found
```bash
# Verify model is available
opencode models | grep academiccloud
```

### Script not executable
```bash
chmod +x ./scripts/opencode-task
chmod +x ./scripts/model-router.py
chmod +x ./scripts/select-model.sh
```

### Config not loading
```bash
# Verify config syntax
python3 -c "import tomllib; tomllib.load(open('.opencode/models.toml', 'rb'))"
```

## Examples

### Code Review Session
```bash
./scripts/opencode-task review << 'EOF'
Review the changes in crates/morph-core/src/analyzer.rs

Focus on:
1. Error handling
2. Performance implications
3. Edge cases
4. Code clarity
EOF
```

### Feature Implementation
```bash
./scripts/opencode-task feature "Add caching layer to pack loading"
```

### CI/CD Pipeline
```bash
./scripts/opencode-task devops "Create GitHub Action for automated releases"
```

### Quick Fix
```bash
./scripts/opencode-task quick "Fix clippy warnings in morph-core"
```

### Learning Session
```bash
./scripts/opencode-task explain "How does the CharSplit compounding algorithm work?"
```
