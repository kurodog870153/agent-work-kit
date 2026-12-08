"""Record actual package command outcomes without rerunning validation."""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import subprocess
import sys
import time


NATIVE_CORE_PHASE = "installer-core"
CROSS_VOLUME_PASS = "[PASS] Cross-volume recovery"
CROSS_VOLUME_SKIP_REASON = "No separate Home volume available."
CROSS_VOLUME_SKIP = f"[SKIP] Cross-volume recovery: {CROSS_VOLUME_SKIP_REASON}"
NATIVE_PLATFORMS = {"macOS": "macos-arm64", "Windows": "windows-x64-msvc"}


def cross_volume_outcome(output):
    """Only the explicit environment exception is allowed; no missing or duplicate result."""
    lines = output.splitlines()
    results = [line for line in lines if line.startswith("[SKIP]") or
               line.startswith("[FAIL]") or line.startswith(CROSS_VOLUME_PASS) or
               line.startswith("[PASS] Cross-volume")]
    if results == [CROSS_VOLUME_PASS]:
        return {"status": "passed"}
    if results == [CROSS_VOLUME_SKIP]:
        return {"status": "skipped", "reason": CROSS_VOLUME_SKIP_REASON}
    return {"status": "unavailable", "reason": "Missing, duplicate or invalid native cross-volume result."}


def validate_native_core_record(record, commit, run_id, attempt, platform):
    if (not isinstance(record, dict) or record.get("phase") != NATIVE_CORE_PHASE or
            record.get("commit") != commit or record.get("run_id") != run_id or
            record.get("run_attempt") != attempt or record.get("platform") != platform or
            type(record.get("exit_code")) is not int or record["exit_code"] != 0):
        raise ValueError(f"Installer Core evidence is missing, failed or has invalid provenance: {platform}")
    outcome = record.get("cross_volume_recovery")
    if outcome not in ({"status": "passed"}, {"status": "skipped", "reason": CROSS_VOLUME_SKIP_REASON}):
        raise ValueError(f"Invalid cross-volume recovery evidence: {platform}")
    return outcome


@contextmanager
def record_phase(directory, phase):
    started = time.monotonic()
    native = phase == NATIVE_CORE_PHASE
    platform = NATIVE_PLATFORMS.get(os.environ.get("RUNNER_OS"))
    result = {"exit_code": 127}
    if native:
        result["cross_volume_recovery"] = {"status": "unavailable", "reason": "Native command did not finish."}
    try:
        yield result
    finally:
        data = {"phase": phase, **result,
                "duration_seconds": round(time.monotonic() - started, 3),
                "commit": os.environ.get("GITHUB_SHA"),
                "run_id": os.environ.get("GITHUB_RUN_ID"),
                "run_attempt": os.environ.get("GITHUB_RUN_ATTEMPT"),
                "platform": platform}
        try:
            directory.mkdir(parents=True, exist_ok=True)
            (directory / f"{phase}.json").write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
        except OSError as error:
            print(f"Package validation evidence unavailable: {error}", file=sys.stderr)


def run(directory, phase, command):
    if not command:
        raise ValueError("validation command is required")
    with record_phase(directory, phase) as result:
        if phase == NATIVE_CORE_PHASE:
            # Keep the native command's combined diagnostic output and exit code.
            # The protocol lines are ASCII on both platforms (including Windows PowerShell).
            completed = subprocess.run(command, check=False, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            code = completed.returncode
            sys.stdout.buffer.write(completed.stdout)
            sys.stdout.buffer.flush()
            outcome = cross_volume_outcome(completed.stdout.decode("utf-8", errors="replace"))
            result["cross_volume_recovery"] = outcome
            if code == 0 and (os.environ.get("RUNNER_OS") not in NATIVE_PLATFORMS or outcome["status"] == "unavailable"):
                print("Invalid Installer Core or cross-volume evidence", file=sys.stderr)
                code = 1
        else:
            code = subprocess.run(command, check=False).returncode
        result["exit_code"] = code
    return code if code >= 0 else 128 - code


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="action", required=True)
    run_parser = subparsers.add_parser("run")
    run_parser.add_argument("--directory", required=True, type=Path)
    run_parser.add_argument("--phase", required=True)
    run_parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    return run(args.directory, args.phase, args.command[1:] if args.command[:1] == ["--"] else args.command)


if __name__ == "__main__":
    raise SystemExit(main())
