"""Simulate Host behaviour against real Work and Skill CLI binaries.

A Host (Codex or Claude Code) is simulated by a script that only uses the public CLI surface:
every CLI call is a fresh process, so state that survives between calls proves cross-session
recovery. All requests are generated here; no fixture files are read.
"""

import argparse
import json
import sys
from pathlib import Path

from .simulation import run


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work", type=Path)
    parser.add_argument("--skill", type=Path)
    parser.add_argument("--install", type=Path, help="managed root holding work, tooling and shared")
    parser.add_argument("--host-skills-dir", type=Path, help="fixed Host discovery directory")
    parser.add_argument("--evidence", type=Path)
    args = parser.parse_args()
    evidence = run(args.work, args.skill, args.install, args.host_skills_dir)
    text = json.dumps(evidence, ensure_ascii=False, indent=2, sort_keys=True)
    if args.evidence:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(text + "\n", encoding="utf-8")
    print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
