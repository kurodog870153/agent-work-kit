"""Run the Promptfoo Echo check for the dataset's first-turn mapping."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from uuid import uuid4


def load_cases(evals_dir):
    cases = {}
    for area in ("global", "skill", "work"):
        for path in sorted((evals_dir / area).rglob("*.json")):
            for case in json.loads(path.read_text(encoding="utf-8")):
                case_id = case["id"]
                if case_id in cases:
                    raise ValueError(f"Duplicate case ID: {case_id} in {path}")
                cases[case_id] = case
    if not cases:
        raise ValueError(f"No cases found under {evals_dir}")
    return cases.values()


def write_json(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def main():
    executable = shutil.which("promptfoo.cmd" if os.name == "nt" else "promptfoo")
    if executable is None:
        raise ValueError("Install Promptfoo and make it available on PATH.")

    evals_dir = Path(__file__).resolve().parents[2]
    cases = list(load_cases(evals_dir))
    temp_root = Path(tempfile.gettempdir()).resolve()
    repo = evals_dir.parent
    if temp_root == repo or repo in temp_root.parents:
        raise ValueError("Configure the system temporary directory outside the repository.")

    output = temp_root / f"awk-promptfoo-{uuid4().hex}"
    output.mkdir(mode=0o700 if os.name != "nt" else 0o777)
    config_path = output / "promptfooconfig.json"
    results_path = output / "results.json"
    tests = []
    for case in cases:
        content = case["input"][0]["content"]
        tests.append({
            "description": case["id"],
            "vars": {"user_input": content},
            "assert": [{"type": "equals", "value": content}],
        })
    write_json(config_path, {
        "prompts": ["{{user_input}}"],
        "providers": ["echo"],
        "tests": tests,
    })
    write_json(output / "evaluator-cases.json", cases)

    env = {
        **os.environ,
        "PROMPTFOO_CONFIG_DIR": str(output / "state"),
        "PROMPTFOO_DISABLE_TELEMETRY": "1",
    }
    print(f"Output directory: {output}", flush=True)
    subprocess.run([executable, "validate", "config", "-c", config_path.name],
                   cwd=output, env=env, check=True)
    subprocess.run([executable, "eval", "-c", config_path.name,
                    "--no-cache", "--no-write", "--no-table", "-o", results_path.name],
                   cwd=output, env=env, check=True)
    stats = json.loads(results_path.read_text(encoding="utf-8"))["results"]["stats"]
    if (stats["successes"], stats["failures"], stats["errors"]) != (len(cases), 0, 0):
        raise ValueError(f"Unexpected case counts. See {results_path}")
    print(f"Results: {results_path}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, KeyError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
