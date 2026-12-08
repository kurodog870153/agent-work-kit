"""Release ZIP integrity, identity and executable entry checks."""

import hashlib
import json
import re
import subprocess
import sys
import zipfile

from host_simulation.cli import typed_value
from release_package_integrity import verify_tree, verify_zip


def verify_readme_download(archive_path, checksum_path, platform):
    name = archive_path.name
    entries = {}
    for line in checksum_path.read_text(encoding="ascii").splitlines():
        match = re.fullmatch(r"([0-9a-f]{64})  ([A-Za-z0-9._-]+)", line)
        if not match or match.group(2) in entries:
            raise ValueError("invalid outer SHA256SUMS.txt")
        entries[match.group(2)] = match.group(1)
    if name not in entries or hashlib.sha256(archive_path.read_bytes()).hexdigest() != entries[name]:
        raise ValueError(f"outer ZIP digest missing or mismatched: {name}")
    with zipfile.ZipFile(archive_path) as archive:
        info = json.loads(archive.read("release-info.json"))
    target = {"macos-arm64": "aarch64-apple-darwin", "windows-x64-msvc": "x86_64-pc-windows-msvc"}[platform]
    if (info.get("host") not in ("codex", "claude") or info.get("target") != target or
            name != f"agent-work-kit-v{info.get('version')}-{info['host']}-{platform}.zip"):
        raise ValueError("ZIP Host, platform or version identity is invalid")
    expected_label = {"macos-arm64": "macos-latest", "windows-x64-msvc": "windows-latest"}[platform]
    environment = info["tested_environment"]
    if environment.get("runner_label") != expected_label or any(not environment.get(field) for field in (
        "runner_os", "cpu_architecture", "runner_image_name", "runner_image_version",
        "os_name", "os_version", "os_build",
    )):
        raise ValueError("ZIP tested environment is incomplete or has the wrong runner label")
    return info


def extract_checked(archive_path, destination):
    verify_zip(archive_path)
    with zipfile.ZipFile(archive_path) as archive:
        archive.extractall(destination)
        for info in archive.infolist():
            if not info.is_dir() and sys.platform == "darwin":
                (destination / info.filename).chmod((info.external_attr >> 16) & 0o777)
    verify_tree(destination)


def verify_cli_entries(package, platform):
    suffix = ".exe" if platform == "windows-x64-msvc" else ""
    for name in ("work", "skill"):
        binary = package / "bin" / (name + suffix)
        result = subprocess.run([str(binary), "--help"], capture_output=True, timeout=30, check=True)
        if name not in result.stdout.decode("utf-8", "replace"):
            raise AssertionError(f"{name} release CLI entry returned an invalid help text")
        listing = json.loads(subprocess.run([str(binary), "list"], capture_output=True, timeout=30, check=True).stdout)
        if not typed_value(listing, "data", "contract-list-response")["commands"]:
            raise AssertionError(f"{name} release CLI entry returned an invalid contract index")
