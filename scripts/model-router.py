#!/usr/bin/env python3
"""
Model Router for Poppy Orchestration

Selects the optimal AI model based on task type.
Reads configuration from .opencode/models.toml

Usage:
    python scripts/model-router.py --task feature_implementation
    python scripts/model-router.py --task ci_cd_pipelines --output json
    python scripts/model-router.py --list-tasks
    python scripts/model-router.py --list-models
"""

import argparse
import json
import sys
from pathlib import Path

try:
    import tomllib
except ImportError:
    import tomli as tomllib  # type: ignore


def load_config() -> dict:
    """Load model routing configuration."""
    config_path = Path(__file__).parent.parent / ".opencode" / "models.toml"
    if not config_path.exists():
        # Fallback to repo root
        config_path = Path(__file__).parent.parent.parent / ".opencode" / "models.toml"

    if not config_path.exists():
        raise FileNotFoundError(f"Model config not found at {config_path}")

    with open(config_path, "rb") as f:
        return tomllib.load(f)


def get_model_for_task(config: dict, task_type: str) -> dict:
    """Get the model configuration for a specific task type."""
    routing = config.get("routing", {})
    models = config.get("models", {})
    provider = config.get("provider", {}).get("default", "academiccloud")

    # Look up task type in routing table
    model_tier = routing.get(task_type, routing.get("default", "standard"))

    # Get model config for that tier
    if model_tier not in models:
        raise ValueError(f"Unknown model tier: {model_tier}")

    model_config = models[model_tier]

    return {
        "task_type": task_type,
        "tier": model_tier,
        "provider": provider,
        "model_id": model_config.get("id", f"{provider}/unknown"),
        "variant": model_config.get("variant", "medium"),
        "use_cases": model_config.get("use_cases", []),
        "full_id": f"{provider}/{model_config.get('id', 'unknown').split('/')[-1]}"
        if "/" not in model_config.get("id", "")
        else model_config.get("id"),
    }


def list_tasks(config: dict) -> list:
    """List all available task types."""
    routing = config.get("routing", {})
    tasks = []
    for task_type, tier in routing.items():
        tasks.append(
            {
                "task_type": task_type,
                "tier": tier,
                "model_id": config.get("models", {}).get(tier, {}).get("id", "unknown"),
            }
        )
    return sorted(tasks, key=lambda x: (x["tier"], x["task_type"]))


def list_models(config: dict) -> list:
    """List all configured models."""
    models = config.get("models", {})
    provider = config.get("provider", {}).get("default", "academiccloud")

    result = []
    for tier, model_config in models.items():
        result.append(
            {
                "tier": tier,
                "model_id": model_config.get("id", "unknown"),
                "variant": model_config.get("variant", "medium"),
                "use_cases": model_config.get("use_cases", []),
                "full_id": model_config.get("id"),
            }
        )
    return result


def main():
    parser = argparse.ArgumentParser(
        description="Model Router for Poppy Orchestration",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog="""
Examples:
    %(prog)s --task feature_implementation
    %(prog)s --task ci_cd_pipelines --output json
    %(prog)s --task quick_edits --output env
    %(prog)s --list-tasks
    %(prog)s --list-models
        """,
    )

    parser.add_argument(
        "--task",
        "-t",
        help="Task type to get model for (e.g., feature_implementation, ci_cd_pipelines)",
    )
    parser.add_argument(
        "--output",
        "-o",
        choices=["text", "json", "env", "shell"],
        default="text",
        help="Output format (default: text)",
    )
    parser.add_argument("--list-tasks", action="store_true", help="List all available task types")
    parser.add_argument("--list-models", action="store_true", help="List all configured models")

    args = parser.parse_args()

    try:
        config = load_config()
    except FileNotFoundError as e:
        print(f"Error: {e}", file=sys.stderr)
        sys.exit(1)
    except Exception as e:
        print(f"Error loading config: {e}", file=sys.stderr)
        sys.exit(1)

    # Handle list commands
    if args.list_tasks:
        tasks = list_tasks(config)
        if args.output == "json":
            print(json.dumps(tasks, indent=2))
        else:
            print(f"{'Task Type':<30} {'Tier':<15} {'Model'}")
            print("-" * 80)
            for task in tasks:
                model_short = (
                    task["model_id"].split("/")[-1] if "/" in task["model_id"] else task["model_id"]
                )
                print(f"{task['task_type']:<30} {task['tier']:<15} {model_short}")
        return

    if args.list_models:
        models = list_models(config)
        if args.output == "json":
            print(json.dumps(models, indent=2))
        else:
            print(f"{'Tier':<15} {'Model ID':<45} {'Variant':<10} Use Cases")
            print("-" * 100)
            for model in models:
                use_cases = ", ".join(model["use_cases"][:3])
                if len(model["use_cases"]) > 3:
                    use_cases += "..."
                print(
                    f"{model['tier']:<15} {model['full_id']:<45} {model['variant']:<10} {use_cases}"
                )
        return

    # Handle task lookup
    if args.task:
        try:
            result = get_model_for_task(config, args.task)
        except ValueError as e:
            print(f"Error: {e}", file=sys.stderr)
            sys.exit(1)

        if args.output == "json":
            print(json.dumps(result, indent=2))
        elif args.output == "env":
            # Output as environment variables for shell scripts
            print(f"MODEL_ID={result['full_id']}")
            print(f"MODEL_VARIANT={result['variant']}")
            print(f"MODEL_TIER={result['tier']}")
            print(f"TASK_TYPE={result['task_type']}")
        elif args.output == "shell":
            # Output as shell-compatible format
            print(result["full_id"])
        else:
            # Default text output
            print(f"Task: {result['task_type']}")
            print(f"Tier: {result['tier']}")
            print(f"Model: {result['full_id']}")
            print(f"Variant: {result['variant']}")
            print(f"Use Cases: {', '.join(result['use_cases'])}")
    else:
        parser.print_help()


if __name__ == "__main__":
    main()
