"""Build Host-specific Work, Tooling, Shared and Work/Skill CLI release ZIP assets and outer checksums."""

import argparse
from contextlib import nullcontext
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path

from installer_contract import SOURCE, load_contract, read_table, validate_identity
from release_package_integrity import MANIFEST, hash_files, manifest_bytes, path_hash, tree_files, verify_binary_identity, verify_zip
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "ci"))
from cli_validation_steps import consume_binaries
from operation_timing import operation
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
            "os-scripts/mac/installer/contract.sh",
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
            "os-scripts/windows/installer/contract.ps1",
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


def release_hosts(repository):
    rows = read_table(repository / SOURCE, "identity")
    validate_identity(rows)
    return tuple(row[0] for row in rows)


HOSTS = release_hosts(Path(__file__).resolve().parents[3])
ZIP_COMPRESSION_LEVEL = 6
NATIVE_LOCK = "bin/work-install-lock"
DOWNLOADERS = {
    "macos-arm64": "os-scripts/mac/install-agent-work-kit-from-github-release.command",
    "windows-x64-msvc": "os-scripts/windows/install-agent-work-kit-from-github-release.bat",
}
DOWNLOADER_TAG_PLACEHOLDER = b"__AGENT_WORK_KIT_RELEASE_TAG__"


def checked_version(repository):
    return checked_project_version(repository)


def checked_workspace_version(repository):
    with (repository / "cli/Cargo.toml").open("rb") as stream:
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
                   identity, *, evidence=None, lock_helper=None, lock_digest=None):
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
    if platform == "macos-arm64" and (
            lock_helper is None or not lock_digest or lock_helper.is_symlink()
            or not lock_helper.is_file() or not os.access(lock_helper, os.X_OK)):
        raise ValueError("package requires the tested native lock executable and digest")
    version = checked_version(repository)
    workspace_version = checked_workspace_version(repository)
    tag = f"v{version}"
    raw = {}
    contract = load_contract(repository, raw=raw)
    targets = {host: output / f"agent-work-kit-{tag}-{host}-{platform}.zip" for host, *_ in contract["identity"]}
    for target in targets.values():
        if target.exists():
            raise ValueError(f"release ZIP already exists: {target}")
    output.mkdir(parents=True, exist_ok=True)

    def phase(name):
        return record_phase(evidence, name) if evidence is not None else nullcontext({})

    with tempfile.TemporaryDirectory(prefix=".agent-work-kit-release-", dir=output) as temporary:
        scratch = Path(temporary)
        stage = scratch / "stage"
        staged_targets = {host: scratch / target.name for host, target in targets.items()}
        shared_zip, copied_zip = staged_targets.values()
        info = {
            "version": version,
            "rust_workspace_version": workspace_version,
            "tag": tag,
            "commit": commit,
            "target": config["target"],
            "license": "MIT",
            "tested_environment": tested_environment,
        }
        for host, target in staged_targets.items():
            with phase(f"package-build-{host}") as result:
                result["exit_code"] = 1
                if target == shared_zip:
                    with operation(platform, "shared", "stage"):
                        stage_inputs(repository, stage, platform, config, (work_binary, skill_binary), lock_helper, raw)
                    with operation(platform, "shared", "enumerate-tree"):
                        shared_files = tree_files(stage)
                    with operation(platform, "shared", "hash-tree"):
                        shared_hashes = hash_files(shared_files)
                    with operation(platform, "shared", "validate-staged-identity"):
                        for name, asset in zip(("work", "skill"), config["binaries"]):
                            if shared_hashes.get(asset) != identity["sha256"].get(name):
                                raise ValueError(f"package binary digest mismatch: {name}")
                        if platform == "macos-arm64" and shared_hashes[NATIVE_LOCK] != lock_digest:
                            raise ValueError("tested native lock digest mismatch")
                    with operation(platform, "shared", "compress-zip"):
                        write_shared_zip(shared_zip, config, shared_files)
                    with operation(platform, "shared", "copy-zip"):
                        shutil.copyfile(shared_zip, copied_zip)
                with operation(platform, host, "append-host-metadata-and-manifest"):
                    append_host_entries(target, config, {"host": host, **info}, shared_hashes)
                result["exit_code"] = 0
            with phase(f"package-integrity-{host}") as result:
                result["exit_code"] = 1
                with operation(platform, host, "verify-zip-integrity-and-identity"):
                    verify_binary_identity(target, identity, shared_hashes)
                result["exit_code"] = 0
        for host, target in targets.items():
            staged_targets[host].rename(target)
    return list(targets.values())


def stage_inputs(repository, stage, platform, config, binaries, lock_helper, raw):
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
    target = stage / "installer/common"
    target.mkdir()
    for name, data in raw.items():
        (target / name).write_bytes(data)
    if platform == "macos-arm64":
        copy_asset(repository, stage, lock_helper.absolute(), Path(NATIVE_LOCK))
    for source, destination in zip(binaries, config["binaries"]):
        copy_asset(repository, stage, source, Path(destination))


def write_zip_entry(archive, config, name, data):
    entry = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
    entry.create_system = 3
    executable = name in (*config["binaries"], NATIVE_LOCK) or name.endswith((".command", ".sh"))
    entry.external_attr = (stat.S_IFREG | (0o755 if executable else 0o644)) << 16
    archive.writestr(entry, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=ZIP_COMPRESSION_LEVEL)


def write_shared_zip(target, config, files):
    with zipfile.ZipFile(target, "x") as archive:
        for name, path in sorted(files.items()):
            write_zip_entry(archive, config, name, path.read_bytes())


def append_host_entries(target, config, info, shared_hashes):
    metadata = "release-info.json"
    metadata_bytes = (json.dumps(info, ensure_ascii=False, indent=2) + "\n").encode("utf-8")
    manifest = manifest_bytes({**shared_hashes, metadata: hashlib.sha256(metadata_bytes).hexdigest()})
    with zipfile.ZipFile(target, "a") as archive:
        write_zip_entry(archive, config, metadata, metadata_bytes)
        write_zip_entry(archive, config, MANIFEST, manifest)


def downloader_projection(contract):
    return {
        b"__INSTALLER_OPTIONS__": " ".join(":".join(row[1:]) for row in contract["options"]).encode("ascii"),
        b"__INSTALLER_HOSTS__": " ".join(row[0] for row in contract["identity"]).encode("ascii"),
    }


def build_downloaders(repository, output):
    version = checked_version(repository)
    tag = f"v{version}"
    projection = downloader_projection(load_contract(repository))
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
        for token, value in projection.items():
            if data.count(token) != 1 or not re.fullmatch(rb"[a-zA-Z0-9_ :\-]+", value):
                raise ValueError(f"Invalid downloader contract marker or value: {relative}")
            data = data.replace(token, value)
        sources.append((destination, data.replace(DOWNLOADER_TAG_PLACEHOLDER, tag.encode("ascii"))))
    output.mkdir(parents=True, exist_ok=True)
    for destination, data in sources:
        destination.write_bytes(data)
    return [destination for destination, _ in sources]


def write_outer_checksums(repository, output):
    version = checked_version(repository)
    names = [f"agent-work-kit-v{version}-{host}-{platform}.zip"
             for platform in sorted(PLATFORMS) for host in release_hosts(repository)]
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
        digest = path_hash(path)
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
    parser.add_argument("--lock-helper", type=Path)
    parser.add_argument("--lock-digest")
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
                                    args.commit, tested_environment, identity, evidence=args.evidence,
                                    lock_helper=args.lock_helper, lock_digest=args.lock_digest)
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
