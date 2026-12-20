# Model Router Integration Examples

This document shows how to integrate the model routing system into various workflows.

## 1. Local Development

### Quick Model Selection

```bash
# Get the best model for your current task
./scripts/select-model.sh feature_implementation

# Output: 
# Task: feature_implementation
# Tier: standard
# Model: academiccloud/apertus-70b-instruct-2509
# Variant: medium
```

### Set Environment Variables

```bash
# Export for use in your shell session
eval "$(./scripts/select-model.sh ci_cd_pipelines env)"
echo "Using $MODEL_ID for CI/CD work"
```

### Start OpenCode Session with Optimal Model

```bash
# For code review work
./scripts/select-model.sh code_reviews shell
# Output: academiccloud/qwen3.5-397b-a17b

# Then manually:
# opencode --model academiccloud/qwen3.5-397b-a17b
```

## 2. GitHub Actions CI/CD

### Example: AI-Assisted Code Review

```yaml
name: AI Code Review

on:
  pull_request:
    branches: [main]

jobs:
  ai-review:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0

      - name: Setup model for code reviews
        id: model
        run: |
          eval "$(python3 scripts/model-router.py --task code_reviews --output env)"
          echo "model_id=$MODEL_ID" >> $GITHUB_OUTPUT
          echo "model_variant=$MODEL_VARIANT" >> $GITHUB_OUTPUT

      - name: Run AI code review
        env:
          MODEL_ID: ${{ steps.model.outputs.model_id }}
          MODEL_VARIANT: ${{ steps.model.outputs.model_variant }}
          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
        run: |
          # Your AI review script here
          # Example:
          # python scripts/ai-code-review.py \
          #   --model "$MODEL_ID" \
          #   --variant "$MODEL_VARIANT" \
          #   --pr ${{ github.event.pull_request.number }}
          echo "Running AI review with $MODEL_ID"
```

### Example: CI/CD Pipeline Generation

```yaml
name: Generate CI Pipeline

on:
  workflow_dispatch:
    inputs:
      pipeline_type:
        description: "Type of pipeline to generate"
        required: true
        type: choice
        options:
          - github-actions
          - gitlab-ci
          - circleci

jobs:
  generate:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4

      - name: Select DevOps model
        id: model
        run: |
          eval "$(python3 scripts/model-router.py --task ci_cd_pipelines --output env)"
          echo "model_id=$MODEL_ID" >> $GITHUB_OUTPUT

      - name: Generate pipeline configuration
        env:
          MODEL_ID: ${{ steps.model.outputs.model_id }}
          PIPELINE_TYPE: ${{ github.event.inputs.pipeline_type }}
        run: |
          # Generate CI/CD config using AI
          echo "Generating $PIPELINE_TYPE config with $MODEL_ID"
          # Your generation script here
```

## 3. Pre-commit Hooks

### `.pre-commit-config.yaml`

```yaml
repos:
  - repo: local
    hooks:
      - id: ai-lint-fix
        name: AI Lint Fix
        entry: bash -c '
          eval "$(./scripts/select-model.sh linting_fixes env)"
          # Run AI-powered linting
          echo "Fixing lint with $MODEL_ID"
          # Your lint fix script here
        '
        language: system
        files: \.(py|rs|ts|js)$
        pass_filenames: true
```

## 4. Makefile Integration

```makefile
# AI-assisted tasks

# Select model and run AI code review
ai-review:
	@eval "$$(./scripts/select-model.sh code_reviews env)"; \
	echo "Running AI code review with $$MODEL_ID"; \
	# Your review command here

# Generate documentation
ai-docs:
	@eval "$$(./scripts/select-model.sh documentation env)"; \
	echo "Generating docs with $$MODEL_ID"; \
	# Your doc generation command here

# Quick fixes
ai-fix:
	@eval "$$(./scripts/select-model.sh quick_edits env)"; \
	echo "Applying quick fixes with $$MODEL_ID"; \
	# Your fix command here

# Feature implementation
ai-feature:
	@eval "$$(./scripts/select-model.sh feature_implementation env)"; \
	echo "Implementing feature with $$MODEL_ID"; \
	# Your feature implementation command here
```

## 5. Python Script Integration

```python
#!/usr/bin/env python3
"""
Example: AI-assisted test generation
"""

from pathlib import Path
import sys
import subprocess

# Add scripts directory to path
sys.path.insert(0, str(Path(__file__).parent / "scripts"))
from model_router import load_config, get_model_for_task

def generate_tests(file_path: str):
    # Load configuration
    config = load_config()
    
    # Get optimal model for test generation
    model = get_model_for_task(config, "unit_tests")
    
    print(f"Using {model['model_id']} for test generation")
    
    # Your AI test generation logic here
    # Example:
    # ai_client = AIClient(model=model['model_id'], variant=model['variant'])
    # tests = ai_client.generate_tests(file_path)
    # write_tests(tests)
    
    return {
        "model_id": model["full_id"],
        "variant": model["variant"],
        "file": file_path
    }

if __name__ == "__main__":
    if len(sys.argv) < 2:
        print("Usage: generate_tests.py <file_path>")
        sys.exit(1)
    
    result = generate_tests(sys.argv[1])
    print(f"Generated tests using {result['model_id']}")
```

## 6. Automated Workflows

### Nightly Code Quality Check

```bash
#!/bin/bash
# scripts/nightly-quality-check.sh

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

echo "=== Nightly Code Quality Check ==="

# Select model for code review
eval "$("$SCRIPT_DIR/select-model.sh" code_reviews env)"

echo "Using $MODEL_ID for quality analysis"

# Run quality checks
# - Static analysis
# - Complexity analysis
# - Documentation coverage
# - Test coverage

echo "Quality check complete!"
```

### Cron Job Setup

```crontab
# Run nightly code quality check at 2 AM
0 2 * * * cd /path/to/poppy && ./scripts/nightly-quality-check.sh >> /var/log/poppy-quality.log 2>&1
```

## 7. IDE Integration

### VS Code Settings

```json
{
  "poppy.ai.modelRouter": {
    "enabled": true,
    "configPath": ".opencode/models.toml",
    "defaultTask": "feature_implementation",
    "taskMappings": {
      "refactor": "refactoring",
      "test": "unit_tests",
      "fix": "bug_fixes",
      "docs": "documentation"
    }
  }
}
```

### VS Code Task

```json
{
  "version": "2.0.0",
  "tasks": [
    {
      "label": "AI: Select Model for Task",
      "type": "shell",
      "command": "./scripts/select-model.sh ${input:taskType} env",
      "problemMatcher": [],
      "inputs": [
        {
          "id": "taskType",
          "type": "promptString",
          "description": "Enter task type"
        }
      ]
    }
  ]
}
```

## 8. Docker/Container Usage

```dockerfile
FROM python:3.12-slim

WORKDIR /app

COPY . .

# Install dependencies
RUN pip install tomli

# Set up model router environment
ENV MODEL_ROUTER_CONFIG="/app/.opencode/models.toml"

# Default command
CMD ["python", "scripts/model-router.py", "--list-tasks"]
```

```bash
# Run in container
docker build -t poppy-model-router .
docker run poppy-model-router python scripts/model-router.py --task feature_implementation --output json
```

## 9. API Server Example

```python
#!/usr/bin/env python3
"""
FastAPI server for model routing
"""

from fastapi import FastAPI
from pydantic import BaseModel
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).parent / "scripts"))
from model_router import load_config, get_model_for_task

app = FastAPI(title="Poppy Model Router API")

class TaskRequest(BaseModel):
    task_type: str
    output_format: str = "json"

@app.post("/select-model")
async def select_model(request: TaskRequest):
    config = load_config()
    try:
        result = get_model_for_task(config, request.task_type)
        return result
    except ValueError as e:
        return {"error": str(e)}

@app.get("/tasks")
async def list_tasks():
    config = load_config()
    from model_router import list_tasks
    return list_tasks(config)

@app.get("/models")
async def list_models():
    config = load_config()
    from model_router import list_models
    return list_models(config)
```

## 10. Slack/Discord Bot

```python
#!/usr/bin/env python3
"""
Slack bot command: /poppy-model <task_type>
"""

import os
from slack_bolt import App
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).parent / "scripts"))
from model_router import load_config, get_model_for_task

app = App(token=os.environ["SLACK_BOT_TOKEN"])

@app.command("/poppy-model")
def handle_command(ack, say, command):
    ack()
    
    task_type = command.get("text", "feature_implementation").strip()
    
    config = load_config()
    try:
        result = get_model_for_task(config, task_type)
        
        message = f"""
*Model Selection for: {task_type}*

*Model:* {result['full_id']}
*Variant:* {result['variant']}
*Tier:* {result['tier']}

*Use Cases:*
{chr(10).join(f"• {case}" for case in result['use_cases'][:5])}
        """
        say(message)
    except ValueError as e:
        say(f"Error: {e}")
```

---

## Quick Reference

| Task Type | Model | When to Use |
|-----------|-------|-------------|
| `architectural_decisions` | Qwen 3.5 397B | System design, major refactors |
| `feature_implementation` | Apertus 70B | New features, regular development |
| `unit_tests` | Apertus 70B | Writing tests |
| `quick_edits` | DeepSeek V4 Flash | Small changes, fast iteration |
| `ci_cd_pipelines` | Devstral 2 123B | CI/CD, DevOps work |
| `code_explanations` | Gemma 4 31B | Learning, understanding code |
