#!/usr/bin/env python3
"""
OpenCode Model Selector

Spawns OpenCode sessions with the optimal model for a specific task type.
Integrates with the model routing configuration.

Usage:
    # Start a new session with the right model for a task
    python scripts/opencode-model-select.py --task feature_implementation
    
    # Just print the model selection (for scripting)
    python scripts/opencode-model-select.py --task ci_cd_pipelines --print-only
    
    # List available tasks
    python scripts/opencode-model-select.py --list-tasks
"""

import argparse
import json
import subprocess
import sys
from pathlib import Path

# Import from model-router.py
sys.path.insert(0, str(Path(__file__).parent))
try:
    from model_router import load_config, get_model_for_task, list_tasks
except ImportError:
    print("Error: Could not import model_router. Ensure you're running from the repo root.", file=sys.stderr)
    sys.exit(1)


def spawn_opencode_session(model_id: str, variant: str, task_type: str, title: str = None):
    """
    Spawn an OpenCode session with the specified model.
    
    This uses the OpenCode CLI or can be adapted for API usage.
    """
    if title is None:
        title = f"Task: {task_type}"
    
    # For now, output the command that would be run
    # In a real integration, you'd use the OpenCode SDK or API
    print(f"Spawning OpenCode session:")
    print(f"  Model: {model_id}")
    print(f"  Variant: {variant}")
    print(f"  Task: {task_type}")
    print(f"  Title: {title}")
    print()
    print("To manually start a session with this model:")
    print(f"  opencode --model {model_id} --variant {variant}")
    print()
    print("Or set environment variables:")
    print(f"  export OPENCODE_MODEL={model_id}")
    print(f"  export OPENCODE_VARIANT={variant}")
    
    return {
        "model_id": model_id,
        "variant": variant,
        "task_type": task_type,
        "title": title
    }


def main():
    parser = argparse.ArgumentParser(
        description="OpenCode Model Selector - Spawn sessions with optimal models",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog="""
Examples:
    %(prog)s --task feature_implementation
    %(prog)s --task ci_cd_pipelines --print-only
    %(prog)s --task code_reviews --title "PR Review #123"
    %(prog)s --list-tasks
        """
    )
    
    parser.add_argument(
        "--task", "-t",
        help="Task type to get model for"
    )
    parser.add_argument(
        "--print-only", "-p",
        action="store_true",
        help="Only print model info, don't spawn session"
    )
    parser.add_argument(
        "--title",
        help="Session title (default: auto-generated from task type)"
    )
    parser.add_argument(
        "--output", "-o",
        choices=["text", "json", "env"],
        default="text",
        help="Output format"
    )
    parser.add_argument(
        "--list-tasks",
        action="store_true",
        help="List all available task types"
    )
    
    args = parser.parse_args()
    
    try:
        config = load_config()
    except Exception as e:
        print(f"Error loading config: {e}", file=sys.stderr)
        sys.exit(1)
    
    if args.list_tasks:
        tasks = list_tasks(config)
        if args.output == "json":
            print(json.dumps(tasks, indent=2))
        else:
            print(f"{'Task Type':<30} {'Tier':<15} {'Model'}")
            print("-" * 80)
            for task in tasks:
                model_short = task["model_id"].split("/")[-1] if "/" in task["model_id"] else task["model_id"]
                print(f"{task['task_type']:<30} {task['tier']:<15} {model_short}")
        return
    
    if not args.task:
        parser.print_help()
        sys.exit(1)
    
    try:
        result = get_model_for_task(config, args.task)
    except ValueError as e:
        print(f"Error: {e}", file=sys.stderr)
        sys.exit(1)
    
    model_id = result["full_id"]
    variant = result["variant"]
    task_type = result["task_type"]
    title = args.title or f"Task: {task_type}"
    
    if args.print_only or args.output in ["json", "env"]:
        output_data = {
            "model_id": model_id,
            "variant": variant,
            "tier": result["tier"],
            "task_type": task_type,
            "title": title
        }
        
        if args.output == "json":
            print(json.dumps(output_data, indent=2))
        elif args.output == "env":
            print(f"MODEL_ID={model_id}")
            print(f"MODEL_VARIANT={variant}")
            print(f"MODEL_TIER={result['tier']}")
            print(f"TASK_TYPE={task_type}")
            print(f"SESSION_TITLE={title}")
        else:
            print(f"Model: {model_id}")
            print(f"Variant: {variant}")
            print(f"Tier: {result['tier']}")
            print(f"Task: {task_type}")
    else:
        # Spawn the session
        spawn_opencode_session(model_id, variant, task_type, title)


if __name__ == "__main__":
    main()
