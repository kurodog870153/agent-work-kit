"""Shared CLI validation steps for macOS and Windows CI."""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path


def run_checked(*command, **options):
    subprocess.run(command, check=True, **options)


def set_up_toolchain():
    toolchain = os.environ["RUSTUP_TOOLCHAIN"]
    run_checked("rustup", "toolchain", "install", toolchain)
    run_checked("rustup", "component", "add", "clippy", "rustfmt", "--toolchain", toolchain)


def build_release_binaries():
    run_checked("cargo", "build", "--release", "--locked", "-p", "work-cli", "-p", "skill-cli")


TARGETS = {"macos-arm64": "aarch64-apple-darwin", "windows-x64-msvc": "x86_64-pc-windows-msvc"}


def binary_hashes(directory, platform):
    suffix = ".exe" if platform == "windows-x64-msvc" else ""
    hashes = {}
    for name in ("work", "skill"):
        path = Path(directory) / f"{name}{suffix}"
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"missing or unsafe validated binary: {path}")
        hashes[name] = hashlib.sha256(path.read_bytes()).hexdigest()
    return hashes


def validate_binary_identity(identity, platform, commit, run_id, attempt):
    from strict_validation_evidence import complete_host_simulation
    if not isinstance(identity, dict):
        raise ValueError("invalid binary identity")
    if (platform not in TARGETS or identity.get("platform") != platform or
            identity.get("target") != TARGETS[platform] or identity.get("commit") != commit or
            identity.get("run_id") != run_id or identity.get("producer_attempt") != attempt or
            not re.fullmatch(r"[1-9][0-9]*", str(attempt)) or
            not re.fullmatch(r"[1-9][0-9]*", str(run_id)) or
            not re.fullmatch(r"[0-9a-f]{40}", str(commit)) or
            identity.get("status") != "passed" or
            set(identity.get("sha256", {})) != {"work", "skill"} or
            any(not re.fullmatch(r"[0-9a-f]{64}", str(value)) for value in identity["sha256"].values()) or
            not complete_host_simulation(identity.get("simulation"))):
        raise ValueError("validated binary identity or simulation provenance mismatch")
    environment = identity.get("environment", {})
    if (environment.get("checkout_commit") != commit or environment.get("platform") != platform or
            environment.get("target") != TARGETS[platform] or
            any(not environment.get(key) for key in ("rustc", "cargo", "runner_os", "runner_arch", "runner_image"))):
        raise ValueError("validated binary build environment mismatch")
    return identity


def consume_binaries(directory, platform, commit, run_id, attempt):
    directory = Path(directory)
    path = directory / "binary-identity.json"
    if directory.is_symlink() or not directory.is_dir() or path.is_symlink() or not path.is_file():
        raise ValueError("missing or unsafe binary identity")
    identity = json.loads(path.read_text(encoding="utf-8"))
    validate_binary_identity(identity, platform, commit, run_id, attempt)
    if binary_hashes(directory, platform) != identity["sha256"]:
        raise ValueError("downloaded binaries differ from simulated binaries")
    if platform == "macos-arm64":
        for name in ("work", "skill"):
            (directory / name).chmod(0o755)
    return identity


def simulate_host():
    suffix = ".exe" if sys.platform == "win32" else ""
    platform = "windows-x64-msvc" if suffix else "macos-arm64"
    before = binary_hashes("target/release", platform)
    run_checked(
        sys.executable,
        "-B",
        "-m",
        "host_simulation",
        "--work",
        f"target/release/work{suffix}",
        "--skill",
        f"target/release/skill{suffix}",
        "--install",
        "../skills",
        "--evidence",
        ".ci-results/binary-host-simulation.json",
        env={**os.environ, "PYTHONPATH": str(Path(__file__).resolve().parents[1] / "release")},
    )
    if binary_hashes("target/release", platform) != before:
        raise ValueError("binaries changed during Host simulation")
    environment = json.loads(Path(".ci-results/environment.json").read_text(encoding="utf-8"))
    identity = {"platform": platform, "target": TARGETS[platform],
                "commit": os.environ["GITHUB_SHA"], "run_id": os.environ["GITHUB_RUN_ID"],
                "producer_attempt": os.environ["GITHUB_RUN_ATTEMPT"],
                "sha256": before, "environment": environment, "status": "passed",
                "simulation": json.loads(Path(".ci-results/binary-host-simulation.json").read_text(encoding="utf-8"))}
    validate_binary_identity(identity, platform, identity["commit"], identity["run_id"], identity["producer_attempt"])
    destination = Path(".ci-binaries")
    destination.mkdir()
    for name in ("work", "skill"):
        shutil.copyfile(Path("target/release") / f"{name}{suffix}", destination / f"{name}{suffix}")
    (destination / "binary-identity.json").write_text(json.dumps(identity, indent=2) + "\n", encoding="utf-8")
    consume_binaries(destination, platform, identity["commit"], identity["run_id"], identity["producer_attempt"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("setup", "build", "simulation", "consume"))
    parser.add_argument("--directory", type=Path)
    parser.add_argument("--platform", choices=sorted(TARGETS))
    parser.add_argument("--attempt")
    args = parser.parse_args()
    if args.action == "consume":
        if not all((args.directory, args.platform, args.attempt)):
            parser.error("consume requires directory, platform and producer attempt")
        consume_binaries(args.directory, args.platform, os.environ["GITHUB_SHA"], os.environ["GITHUB_RUN_ID"], args.attempt)
        # Native Core tests and Source builds use this expendable working copy.
        # Packaging always reads the separate immutable downloaded directory.
        native = Path("target/release")
        native.mkdir(parents=True, exist_ok=True)
        suffix = ".exe" if args.platform == "windows-x64-msvc" else ""
        for name in ("work", "skill"):
            shutil.copy2(args.directory / f"{name}{suffix}", native / f"{name}{suffix}")
    else:
        {"setup": set_up_toolchain, "build": build_release_binaries, "simulation": simulate_host}[args.action]()


if __name__ == "__main__":
    main()
