"""Build Host-specific Work, Tooling, Shared and Work/Skill CLI release ZIP assets and outer checksums."""

import argparse
from contextlib import nullcontext
import hashlib
import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path

from release_package_integrity import MANIFEST, hash_files, tree_files, verify_binary_identity, verify_zip, write_manifest
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "ci"))
from rust_validation_steps import consume_binaries
from package_validation_results import record_phase

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "version-guard"))
from version_guard import checked_project_version


PLATFORMS = {
    "macos-arm64": {
        "runner_label": "macos-latest",
        "target": "aarch64-apple-darwin",
        "binaries": ("bin/work", "bin/skill"),
        "installer": "os-scripts/mac/install-agent-work-kit-from-package.command",
        "modules": (
            "os-scripts/mac/installer/cli/parse-options.sh",
            "os-scripts/mac/installer/install/install-core.sh",
            "os-scripts/mac/installer/install/resources.sh",
            "os-scripts/mac/installer/state/state.sh",
            "os-scripts/mac/installer/target/preflight.sh",
            "os-scripts/mac/installer/transaction/transaction.sh",
            "os-scripts/mac/installer/global-instructions/policy.sh",
            "os-scripts/mac/installer/package/verify-integrity.sh",
        ),
    },
    "windows-x64-msvc": {
        "runner_label": "windows-latest",
        "target": "x86_64-pc-windows-msvc",
        "binaries": ("bin/work.exe", "bin/skill.exe"),
        "installer": "os-scripts/windows/install-agent-work-kit-from-package.bat",
        "modules": (
            "os-scripts/windows/installer/cli/parse-options.ps1",
            "os-scripts/windows/installer/install/install-core.ps1",
            "os-scripts/windows/installer/install/resources.ps1",
            "os-scripts/windows/installer/lock/mutex.ps1",
            "os-scripts/windows/installer/state/state.ps1",
            "os-scripts/windows/installer/target/preflight.ps1",
            "os-scripts/windows/installer/transaction/transaction.ps1",
            "os-scripts/windows/installer/global-instructions/policy.ps1",
            "os-scripts/windows/installer/package/verify-integrity.ps1",
        ),
    },
}
HOSTS = ("codex", "claude")
DOWNLOADERS = {
    "macos-arm64": "os-scripts/mac/install-agent-work-kit-from-github-release.command",
    "windows-x64-msvc": "os-scripts/windows/install-agent-work-kit-from-github-release.bat",
}
DOWNLOADER_TAG_PLACEHOLDER = b"__AGENT_WORK_KIT_RELEASE_TAG__"


def checked_version(repository):
    return checked_project_version(repository)


def checked_workspace_version(repository):
    with (repository / "rust/Cargo.toml").open("rb") as stream:
        return tomllib.load(stream)["workspace"]["package"]["version"]


SKILL_ROOTS = ("skills/work", "skills/tooling", "skills/shared")


def tracked_skill_files(repository):
    """Work, Tooling and the single Shared tree; Shared is not a Skill and has no SKILL.md."""
    def listing(*flags):
        result = subprocess.run(["git", "ls-files", "-z", *flags, "--", *SKILL_ROOTS],
                                cwd=repository, check=True, capture_output=True)
        return {Path(name.decode("utf-8")) for name in result.stdout.split(b"\0") if name}
    paths = listing("--cached", "--others", "--exclude-standard") - listing("--deleted")
    paths = sorted(path for path in paths if path.suffix == ".md")
    for required in ("skills/work/SKILL.md", "skills/tooling/SKILL.md", "skills/shared/bootstrap.md"):
        if Path(required) not in paths:
            raise ValueError(f"required Skill resource is missing: {required}")
    if Path("skills/shared/SKILL.md") in paths:
        raise ValueError("Shared must not be a Skill")
    return paths


def copy_asset(repository, stage, source, destination):
    source_path = repository / source
    if source_path.is_symlink() or not source_path.is_file():
        raise ValueError(f"release source is missing or is a symlink: {source}")
    target_path = stage / destination
    target_path.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source_path, target_path)


def build_packages(repository, output, platform, work_binary, skill_binary, commit, tested_environment,
                   identity, *, evidence=None):
    config = PLATFORMS[platform]
    if (identity.get("commit") != commit or identity.get("platform") != platform or
            identity.get("target") != config["target"]):
        raise ValueError("package binary provenance mismatch")
    required = ("runner_label", "runner_os", "cpu_architecture", "runner_image_name",
                "runner_image_version", "os_name", "os_version", "os_build")
    if any(not tested_environment.get(field) for field in required):
        raise ValueError("tested environment is missing a required field")
    if tested_environment["runner_label"] != config["runner_label"]:
        raise ValueError("runner label does not match package platform")
    version = checked_version(repository)
    workspace_version = checked_workspace_version(repository)
    tag = f"v{version}"
    targets = {host: output / f"agent-work-kit-{tag}-{host}-{platform}.zip" for host in HOSTS}
    for target in targets.values():
        if target.exists():
            raise ValueError(f"release ZIP already exists: {target}")
    output.mkdir(parents=True, exist_ok=True)

    def phase(name):
        return record_phase(evidence, name) if evidence is not None else nullcontext({})

    with tempfile.TemporaryDirectory(prefix=".agent-work-kit-release-", dir=output) as temporary:
        stage = Path(temporary)
        info = {
            "version": version,
            "rust_workspace_version": workspace_version,
            "tag": tag,
            "commit": commit,
            "target": config["target"],
            "license": "PolyForm Noncommercial License 1.0.0",
            "tested_environment": tested_environment,
        }
        for index, (host, target) in enumerate(targets.items()):
            with phase(f"package-build-{host}") as result:
                result["exit_code"] = 1
                if index == 0:
                    stage_inputs(repository, stage, platform, config, (work_binary, skill_binary))
                    shared_hashes = hash_files(tree_files(stage))
                    for name, asset in zip(("work", "skill"), config["binaries"]):
                        if shared_hashes.get(asset) != identity["sha256"].get(name):
                            raise ValueError(f"package binary digest mismatch: {name}")
                write_host_zip(stage, target, config, {"host": host, **info}, shared_hashes)
                result["exit_code"] = 0
            with phase(f"package-integrity-{host}") as result:
                result["exit_code"] = 1
                verify_binary_identity(target, identity)
                result["exit_code"] = 0
    return list(targets.values())


def stage_inputs(repository, stage, platform, config, binaries):
    for path in tracked_skill_files(repository):
        copy_asset(repository, stage, path, path)
    for path in ("instructions/global-instructions.md", "LICENSE"):
        copy_asset(repository, stage, Path(path), Path(path))
    copy_asset(repository, stage, Path("docs/release/README.md"), Path("README.md"))
    copy_asset(repository, stage, Path(config["installer"]), Path(config["installer"]).name)
    platform_dir = "mac" if platform == "macos-arm64" else "windows"
    for path in config["modules"]:
        module_path = Path(path).relative_to(f"os-scripts/{platform_dir}/installer")
        copy_asset(repository, stage, Path(path), Path("installer") / module_path)
    copy_asset(repository, stage, Path("os-scripts/common/installer/options.tsv"), Path("installer/cli/options.tsv"))
    if platform == "macos-arm64":
        lock_helper = stage / "bin/work-install-lock"
        lock_helper.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run(
            ["cc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-o", str(lock_helper),
             str(repository / "os-scripts/mac/installer/lock/native-lock.c")],
            check=True,
        )
    for source, destination in zip(binaries, config["binaries"]):
        copy_asset(repository, stage, source, Path(destination))


def write_host_zip(stage, target, config, info, shared_hashes):
    metadata = stage / "release-info.json"
    metadata_bytes = (json.dumps(info, ensure_ascii=False, indent=2) + "\n").encode("utf-8")
    metadata.write_bytes(metadata_bytes)
    write_manifest(stage, {**shared_hashes, metadata.name: hashlib.sha256(metadata_bytes).hexdigest()})
    with zipfile.ZipFile(target, "x", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for path in sorted(stage.rglob("*")):
            if not path.is_file():
                continue
            relative = path.relative_to(stage).as_posix()
            zip_info = zipfile.ZipInfo(relative, date_time=(1980, 1, 1, 0, 0, 0))
            zip_info.create_system = 3
            executable = relative in (*config["binaries"], "bin/work-install-lock") or relative.endswith((".command", ".sh"))
            zip_info.external_attr = (stat.S_IFREG | (0o755 if executable else 0o644)) << 16
            zip_info.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(zip_info, path.read_bytes(), compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
    (stage / MANIFEST).unlink()
    metadata.unlink()


def build_downloaders(repository, output):
    version = checked_version(repository)
    tag = f"v{version}"
    sources = []
    for platform, relative in DOWNLOADERS.items():
        source = repository / relative
        if source.is_symlink() or not source.is_file():
            raise ValueError(f"Release downloader is missing or unsafe: {relative}")
        data = source.read_bytes()
        marker = (b"release_tag=" if platform == "macos-arm64" else b"$releaseTag = '")
        if data.count(marker + DOWNLOADER_TAG_PLACEHOLDER) != 1 or data.count(DOWNLOADER_TAG_PLACEHOLDER) != 1 or data.startswith(b"\xef\xbb\xbf"):
            raise ValueError(f"Release downloader tag placeholder is missing or ambiguous: {relative}")
        if platform == "macos-arm64" and b"\r" in data:
            raise ValueError("macOS downloader must use LF")
        if platform == "windows-x64-msvc" and data.count(b"\r\n") != data.count(b"\n"):
            raise ValueError("Windows downloader must use CRLF")
        destination = output / source.name
        if destination.exists():
            raise ValueError(f"Release downloader already exists: {destination}")
        sources.append((destination, data.replace(DOWNLOADER_TAG_PLACEHOLDER, tag.encode("ascii"))))
    output.mkdir(parents=True, exist_ok=True)
    for destination, data in sources:
        destination.write_bytes(data)
    return [destination for destination, _ in sources]


def write_outer_checksums(repository, output):
    version = checked_version(repository)
    names = [f"agent-work-kit-v{version}-{host}-{platform}.zip"
             for platform in sorted(PLATFORMS) for host in HOSTS]
    names += [Path(DOWNLOADERS[platform]).name for platform in sorted(DOWNLOADERS)]
    target = output / "SHA256SUMS.txt"
    if target.exists():
        raise ValueError(f"outer SHA256SUMS.txt already exists: {target}")
    lines = []
    for name in names:
        path = output / name
        if name.endswith(".zip"):
            verify_zip(path)
        elif not path.is_file():
            raise ValueError(f"Release downloader is missing: {path}")
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        lines.append(f"{digest}  {name}\n")
    target.write_bytes("".join(lines).encode("ascii"))
    return target


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("package", "downloaders", "checksums"))
    parser.add_argument("--repository", type=Path, default=Path(__file__).resolve().parents[3])
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--platform", choices=sorted(PLATFORMS))
    parser.add_argument("--evidence", type=Path)
    parser.add_argument("--work-binary", type=Path)
    parser.add_argument("--skill-binary", type=Path)
    parser.add_argument("--commit")
    parser.add_argument("--binary-identity", type=Path)
    parser.add_argument("--runner-os")
    parser.add_argument("--runner-label")
    parser.add_argument("--runner-arch")
    parser.add_argument("--runner-image")
    parser.add_argument("--runner-image-version")
    parser.add_argument("--os-name")
    parser.add_argument("--os-version")
    parser.add_argument("--os-build")
    args = parser.parse_args()
    try:
        if args.action == "package":
            if not all((args.binary_identity, args.evidence, args.platform, args.work_binary, args.skill_binary,
                        args.commit, args.runner_label, args.runner_os, args.runner_arch, args.runner_image,
                        args.runner_image_version, args.os_name, args.os_version, args.os_build)):
                parser.error("package requires validated binary identity, evidence directory, platform, Work and Skill binaries, commit and tested environment")
            identity = consume_binaries(args.binary_identity.parent, args.platform, args.commit,
                                        os.environ["GITHUB_RUN_ID"], os.environ["BINARY_PRODUCER_ATTEMPT"])
            tested_environment = {
                "runner_label": args.runner_label,
                "runner_os": args.runner_os,
                "cpu_architecture": args.runner_arch,
                "runner_image_name": args.runner_image,
                "runner_image_version": args.runner_image_version,
                "os_name": args.os_name,
                "os_version": args.os_version,
                "os_build": args.os_build,
            }
            result = build_packages(args.repository, args.output, args.platform, args.work_binary, args.skill_binary,
                                    args.commit, tested_environment, identity, evidence=args.evidence)
        elif args.action == "downloaders":
            result = build_downloaders(args.repository, args.output)
        else:
            result = write_outer_checksums(args.repository, args.output)
    except (OSError, ValueError, subprocess.CalledProcessError, zipfile.BadZipFile) as error:
        print(f"Release packaging failed: {error}", file=sys.stderr)
        return 1
    print(result)
    return 0


if __name__ == "__main__":
    sys.exit(main())
