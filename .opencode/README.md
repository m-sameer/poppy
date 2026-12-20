# Model Routing for Poppy Orchestration

This directory contains configuration and tools for routing different tasks to the most appropriate AI model.

## Quick Start

```bash
# Get the model for a specific task
./scripts/select-model.sh feature_implementation

# Output as environment variables (for CI/CD)
eval "$(./scripts/select-model.sh ci_cd_pipelines env)"
echo "Using model: $MODEL_ID"

# List all available task types
./scripts/select-model.sh --list-tasks

# List all configured models
./scripts/select-model.sh --list-models
```

## Model Tiers

| Tier | Model | Use Case |
|------|-------|----------|
| **heavy** | Qwen 3.5 397B | Complex reasoning, architecture, security audits |
| **standard** | Apertus 70B | Daily development, features, tests |
| **fast** | DeepSeek V4 Flash | Quick edits, linting, simple Q&A |
| **coder** | Qwen 3 Coder Next | Code generation, algorithms, boilerplate |
| **devops** | Devstral 2 123B | CI/CD, infrastructure, deployment |
| **explainer** | Gemma 4 31B | Learning, code explanations |

## Task Types

### Heavy Tasks (`heavy` tier)
- `architectural_decisions` - System design, architecture reviews
- `complex_refactors` - Multi-file refactoring
- `code_reviews` - PR reviews, quality audits
- `security_audits` - Security analysis
- `performance_optimization` - Performance tuning

### Standard Tasks (`standard` tier)
- `feature_implementation` - New features
- `unit_tests` - Writing tests
- `bug_fixes` - Bug fixes
- `api_integrations` - API work
- `refactoring` - Code improvements
- `test_fixing` - Fixing failing tests
- `documentation` - Documentation updates

### Fast Tasks (`fast` tier)
- `quick_edits` - Small changes
- `syntax_questions` - Syntax help
- `linting_fixes` - Lint fixes
- `grep_search` - Code search
- `small_utilities` - Small scripts
- `formatting` - Code formatting

### Specialized Tasks
- `code_generation` - Generate code (`coder` tier)
- `algorithms` - Algorithm implementation (`coder` tier)
- `boilerplate` - Boilerplate code (`coder` tier)
- `ci_cd_pipelines` - CI/CD config (`devops` tier)
- `infrastructure_as_code` - IaC (`devops` tier)
- `deployment_scripts` - Deployment (`devops` tier)
- `build_automation` - Build scripts (`devops` tier)
- `code_explanations` - Explain code (`explainer` tier)
- `learning` - Learning new tech (`explainer` tier)

## CI/CD Integration

### GitHub Actions Example

```yaml
- name: Setup model for CI/CD tasks
  id: model
  run: |
    eval "$(./scripts/select-model.sh ci_cd_pipelines env)"
    echo "model_id=$MODEL_ID" >> $GITHUB_OUTPUT
    echo "model_variant=$MODEL_VARIANT" >> $GITHUB_OUTPUT

- name: Run AI-assisted code review
  env:
    MODEL_ID: ${{ steps.model.outputs.model_id }}
    MODEL_VARIANT: ${{ steps.model.outputs.model_variant }}
  run: |
    # Your orchestration script here
    ./scripts/ai-code-review.py --model "$MODEL_ID" --variant "$MODEL_VARIANT"
```

### Environment Variables

When using `--output env`, the following variables are set:

```bash
MODEL_ID=academiccloud/qwen3.5-397b-a17b
MODEL_VARIANT=high
MODEL_TIER=heavy
TASK_TYPE=architectural_decisions
```

## Configuration

Edit `.opencode/models.toml` to:
- Add new models
- Change model assignments
- Add new task types
- Adjust variants (low/medium/high)

## Python API

```python
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).parent / "scripts"))
from model_router import load_config, get_model_for_task

config = load_config()
model = get_model_for_task(config, "feature_implementation")

print(f"Model: {model['model_id']}")
print(f"Variant: {model['variant']}")
```

## Adding New Task Types

1. Edit `.opencode/models.toml`
2. Add the task type to the `[routing]` section
3. Optionally add a new model tier under `[models.*]`

Example:
```toml
[routing]
my_new_task = "standard"  # or "heavy", "fast", "coder", "devops", "explainer"
```
