import argparse
import os
import sys

from .models.context import WorkflowKind


def main(argv=None):
    parser = argparse.ArgumentParser(description="Generate the workflow summary.")
    parser.add_argument("kind", choices=[kind.value for kind in WorkflowKind])
    args = parser.parse_args(argv)
    try:
        from .generate import generate

        generate(WorkflowKind(args.kind), os.environ)
    except Exception:
        print("Workflow summary generation or write failed.", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
