"""Collect installed Host evidence against validated producer bytes."""

import hashlib
import json
import os
import subprocess
import sys
import time
from pathlib import Path

from release_package_integrity import verify_binary_identity


def run_installed_host_simulation(layout, report, zip_path, info, platform):
    release_scripts = Path(__file__).resolve().parents[1]
    sys.path.insert(0, str(release_scripts.parent / "ci"))
    from rust_validation_steps import binary_hashes, consume_binaries
    report.mkdir(parents=True, exist_ok=True)
    evidence = report / f"{layout.host}-{platform}.json"
    raw_evidence = report / f"{layout.host}-{platform}.tmp"
    record = {"host": layout.host, "platform": platform, "version": info["version"],
              "zip": zip_path.name, "zip_sha256": hashlib.sha256(zip_path.read_bytes()).hexdigest(),
              "installed_work": str(layout.work), "installed_skill": str(layout.skill),
              "commit": os.environ.get("GITHUB_SHA"), "run_id": os.environ.get("GITHUB_RUN_ID"),
              "run_attempt": os.environ.get("GITHUB_RUN_ATTEMPT"), "status": "failed"}
    identity_path = Path(os.environ["VALIDATED_BINARY_IDENTITY"])
    identity = consume_binaries(identity_path.parent, platform, os.environ["GITHUB_SHA"],
                                os.environ["GITHUB_RUN_ID"], os.environ["BINARY_PRODUCER_ATTEMPT"])
    verify_binary_identity(zip_path, identity)
    if binary_hashes(layout.install / "bin", platform) != identity["sha256"]:
        raise ValueError("installed binaries differ from validated producer")
    record.update(producer_attempt=identity["producer_attempt"], binary_sha256=identity["sha256"])
    started = time.monotonic()
    try:
        result = subprocess.run([sys.executable, "-B", "-m", "host_simulation", "--host-skills-dir", str(layout.discovery),
                                 "--evidence", str(raw_evidence)], capture_output=True, text=True, timeout=300,
                                env={**os.environ, "PYTHONPATH": str(release_scripts)})
        if result.returncode:
            raise AssertionError(f"installed Host simulation failed: {result.stdout}\n{result.stderr}")
        record["simulation"] = json.loads(raw_evidence.read_text(encoding="utf-8"))
        record["status"] = "passed"
    except subprocess.TimeoutExpired:
        record["status"] = "timed_out"
        raise
    finally:
        record["duration_seconds"] = round(time.monotonic() - started, 3)
        evidence.write_text(json.dumps(record, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        raw_evidence.unlink(missing_ok=True)
