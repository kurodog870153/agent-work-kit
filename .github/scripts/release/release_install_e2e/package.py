"""Release ZIP integrity and identity checks."""

import json
import sys
import zipfile

from release_package_integrity import path_hash, verify_open_zip, verify_tree


def verify_download_identity(archive_path, entries, platform):
    name = archive_path.name
    if name not in entries or path_hash(archive_path) != entries[name]:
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
    with zipfile.ZipFile(archive_path) as archive:
        expected = verify_open_zip(archive)
        archive.extractall(destination)
        for info in archive.infolist():
            if not info.is_dir() and sys.platform == "darwin":
                (destination / info.filename).chmod((info.external_attr >> 16) & 0o777)
    extracted = verify_tree(destination)
    if extracted != expected:
        raise ValueError("extracted manifest differs from ZIP SHA256SUMS")
    return extracted
