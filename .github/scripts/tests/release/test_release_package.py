"""Tests for release package metadata."""

import hashlib
import json
import stat
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "release"))
from installer_contract import contract_hashes, verify_contract_entries
from release_package import DOWNLOADERS, PLATFORMS, build_downloaders, build_packages, checked_version, checked_workspace_version, tracked_skill_files, write_outer_checksums
from release_package_integrity import verify_binary_identity, verify_tree, verify_zip


class ReleasePackageTests(unittest.TestCase):
    def test_repository_maintainer_resources_stay_outside_release_packages(self):
        repository = Path(__file__).resolve().parents[4]
        platform = "windows-x64-msvc"
        config = PLATFORMS[platform]
        # Exercise the real repository allowlist and ZIP producer. These bytes
        # and environment describe a fixture, not a native Windows validation.
        environment = {field: "fixture" for field in (
            "runner_os", "cpu_architecture", "runner_image_name", "runner_image_version",
            "os_name", "os_version", "os_build")}
        environment["runner_label"] = config["runner_label"]
        expected = {path.as_posix() for path in tracked_skill_files(repository)}
        expected.update(("instructions/global-instructions.md", "LICENSE", "README.md",
                         Path(config["installer"]).name,
                         "release-info.json", *config["binaries"]))
        expected.update(contract_hashes(repository))
        expected.update((Path("installer") / Path(source).relative_to(
            "os-scripts/windows/installer")).as_posix() for source in config["modules"])
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            binaries = [root / name for name in ("work.exe", "skill.exe")]
            for binary in binaries:
                binary.write_bytes(f"fixture {binary.name}".encode())
            identity = {"commit": "a" * 40, "platform": platform, "target": config["target"],
                        "sha256": {name: hashlib.sha256(binary.read_bytes()).hexdigest()
                                   for name, binary in zip(("work", "skill"), binaries)}}
            archives = build_packages(repository, root / "output", platform, *binaries,
                                      identity["commit"], environment, identity)
            for host, path in zip(("codex", "claude"), archives):
                with self.subTest(host=host):
                    entries = verify_zip(path)
                    self.assertEqual(set(entries), expected)
                    expected_contract = contract_hashes(repository)
                    verify_contract_entries(entries, expected_contract)
                    for member in expected_contract:
                        altered = dict(entries)
                        altered[member] = "0" * 64
                        with self.assertRaisesRegex(ValueError, "contract differs"):
                            verify_contract_entries(altered, expected_contract)
                    # The runtime domain shares its name with the repository's Lean project.
                    self.assertIn(
                        "skills/work/instructions/technical/domain/formal-verification/instructions.md",
                        entries,
                    )
                    maintainer_entries = [name for name in entries if
                        Path(name).parts[0] == "formal-verification" or any(
                        part in {".lake", "ai-maintainer-instructions"}
                        or part.endswith((".lean", ".olean"))
                        or part in {"lean-toolchain", "lakefile.toml", "lake-manifest.json"}
                        for part in Path(name).parts)]
                    self.assertEqual(maintainer_entries, [])
                    verify_binary_identity(path, identity)
                    with zipfile.ZipFile(path) as archive:
                        self.assertEqual(set(archive.namelist()), expected | {"SHA256SUMS"})
                        self.assertEqual(json.loads(archive.read("release-info.json"))["host"], host)
                        extracted = root / host
                        archive.extractall(extracted)
                    self.assertEqual(verify_tree(extracted), entries)
                    (extracted / "bin/work.exe").write_bytes(b"changed")
                    with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
                        verify_tree(extracted)

    def test_release_version_is_independent_of_workspace_version(self):
        release_version = (Path(__file__).resolve().parents[4] / "VERSION").read_text(encoding="ascii").strip()
        workspace_version = "0.0.0" if release_version != "0.0.0" else "0.0.1"
        with tempfile.TemporaryDirectory() as directory:
            repository = Path(directory)
            workspace = repository / "cli"
            workspace.mkdir()
            (repository / "VERSION").write_text(f"{release_version}\n", encoding="ascii")
            (workspace / "Cargo.toml").write_text(
                f'[workspace.package]\nversion = "{workspace_version}"\n', encoding="utf-8"
            )
            self.assertEqual(checked_workspace_version(repository), workspace_version)
            with patch("version_guard.validate_lock", return_value=workspace_version):
                self.assertEqual(checked_version(repository), release_version)

    def test_work_tooling_and_the_single_shared_tree_are_packaged(self):
        repository = Path(__file__).resolve().parents[4]
        paths = tracked_skill_files(repository)
        for required in ("skills/work/SKILL.md", "skills/tooling/SKILL.md", "skills/shared/bootstrap.md"):
            self.assertIn(Path(required), paths)
        self.assertNotIn(Path("skills/shared/SKILL.md"), paths)
        self.assertFalse(any(path.parts[1] not in ("work", "tooling", "shared") for path in paths))
        self.assertFalse(any(path.name == ".DS_Store" for path in paths))
        self.assertEqual(paths, sorted(paths))
        for missing in ("skills/work/SKILL.md", "skills/tooling/SKILL.md", "skills/shared/bootstrap.md"):
            listed = "\0".join(name for name in ("skills/work/SKILL.md", "skills/tooling/SKILL.md", "skills/shared/bootstrap.md")
                               if name != missing).encode() + b"\0"
            with patch("release_package.subprocess.run", side_effect=[SimpleNamespace(stdout=listed), SimpleNamespace(stdout=b"")]):
                with self.assertRaisesRegex(ValueError, "required Skill resource is missing"):
                    tracked_skill_files(repository)
        listed = b"skills/work/SKILL.md\0skills/tooling/SKILL.md\0skills/shared/bootstrap.md\0skills/shared/SKILL.md\0"
        with patch("release_package.subprocess.run", side_effect=[SimpleNamespace(stdout=listed), SimpleNamespace(stdout=b"")]):
            with self.assertRaisesRegex(ValueError, "Shared must not be a Skill"):
                tracked_skill_files(repository)

    def test_standalone_downloaders_are_bound_to_the_release_tag(self):
        repository = Path(__file__).resolve().parents[4]
        version = (repository / "VERSION").read_text(encoding="ascii").strip()
        major, minor, patch_number = map(int, version.split("."))
        next_version = f"{major}.{minor}.{patch_number + 1}"
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory)
            names = {path.name for path in build_downloaders(repository, output)}
            self.assertEqual(names, {Path(path).name for path in DOWNLOADERS.values()})
            for relative in DOWNLOADERS.values():
                source = (repository / relative).read_bytes()
                self.assertIn(b"__AGENT_WORK_KIT_RELEASE_TAG__", source)
                self.assertNotIn(b"AGENT_WORK_KIT_RELEASE_TEST_MODE", source)
                self.assertNotIn(b"AGENT_WORK_KIT_RELEASE_TEST_BASE_URL", source)
                directory = repository / "os-scripts/common/installer"
                options = [line.split(b"\t") for line in (directory / "options.tsv").read_bytes().splitlines()[1:]]
                hosts = [line.split(b"\t")[0] for line in (directory / "identity.tsv").read_bytes().splitlines()[1:]]
                expected = source.replace(b"__AGENT_WORK_KIT_RELEASE_TAG__", f"v{version}".encode("ascii"))
                expected = expected.replace(b"__INSTALLER_OPTIONS__", b" ".join(b":".join(row[1:]) for row in options))
                expected = expected.replace(b"__INSTALLER_HOSTS__", b" ".join(hosts))
                self.assertEqual((output / Path(relative).name).read_bytes(), expected)
            with self.assertRaisesRegex(ValueError, "already exists"):
                build_downloaders(repository, output)
            with patch("release_package.checked_version", return_value=next_version):
                with tempfile.TemporaryDirectory() as other:
                    paths = build_downloaders(repository, Path(other))
                    for path in paths:
                        self.assertIn(f"v{next_version}".encode("ascii"), path.read_bytes())
                        self.assertNotIn(b"__AGENT_WORK_KIT_RELEASE_TAG__", path.read_bytes())

    def test_records_actual_tested_environment(self):
        workspace_version = checked_workspace_version(Path(__file__).resolve().parents[4])
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repository = root / "repository"
            output = root / "output"
            repository.mkdir()
            sources = ["instructions/global-instructions.md", "LICENSE", "docs/release/README.md"]
            checkout = Path(__file__).resolve().parents[4]
            contract = repository / "os-scripts/common/installer"
            contract.mkdir(parents=True)
            for source in (checkout / "os-scripts/common/installer").glob("*.tsv"):
                (contract / source.name).write_bytes(source.read_bytes())
            config = PLATFORMS["macos-arm64"]
            for platform_config in PLATFORMS.values():
                sources.extend((platform_config["installer"], *platform_config["modules"]))
            sources = list(dict.fromkeys(sources))
            for name in sources:
                path = repository / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(name, encoding="utf-8")
            binary = root / "work"
            binary.write_bytes(b"binary")
            skill_binary = root / "skill"
            skill_binary.write_bytes(b"skill binary")
            lock_helper = root / "work-install-lock"
            lock_helper.write_bytes(b"native lock helper")
            lock_helper.chmod(0o555)
            lock_digest = hashlib.sha256(lock_helper.read_bytes()).hexdigest()
            def binary_identity_for(platform):
                return {"commit": "a" * 40, "platform": platform, "target": PLATFORMS[platform]["target"],
                        "sha256": {"work": hashlib.sha256(binary.read_bytes()).hexdigest(),
                                   "skill": hashlib.sha256(skill_binary.read_bytes()).hexdigest()}}
            environment = {
                "runner_label": "macos-latest",
                "runner_os": "macOS",
                "cpu_architecture": "ARM64",
                "runner_image_name": "macos-15-arm64",
                "runner_image_version": "20261001.1",
                "os_name": "macOS",
                "os_version": "15.7",
                "os_build": "24G207",
            }
            skill_files = [
                "skills/work/SKILL.md", "skills/work/instructions/instructions.md",
                "skills/tooling/SKILL.md", "skills/tooling/instructions/instructions.md",
                "skills/shared/bootstrap.md",
            ]
            for name in skill_files:
                path = repository / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(name, encoding="utf-8")
            with patch("release_package.checked_version", return_value="1.2.3"), patch(
                "release_package.checked_workspace_version", return_value=workspace_version
            ), patch(
                "release_package.tracked_skill_files", return_value=[Path(name) for name in skill_files]
            ), patch("release_package.subprocess.run") as run:
                with self.assertRaisesRegex(ValueError, "requires the tested native lock"):
                    build_packages(repository, output, "macos-arm64", binary, skill_binary, "a" * 40,
                                   environment, binary_identity_for("macos-arm64"))
                with self.assertRaisesRegex(ValueError, "tested native lock digest mismatch"):
                    build_packages(repository, output, "macos-arm64", binary, skill_binary, "a" * 40,
                                   environment, binary_identity_for("macos-arm64"),
                                   lock_helper=lock_helper, lock_digest="0" * 64)
                self.assertEqual(list(output.iterdir()), [])
                archives = {}
                for platform in PLATFORMS:
                    platform_environment = {**environment, "runner_label": PLATFORMS[platform]["runner_label"]}
                    evidence = output / f"evidence-{platform}"
                    paths = build_packages(repository, output, platform, binary, skill_binary,
                                           "a" * 40, platform_environment, binary_identity_for(platform),
                                           evidence=evidence,
                                           **({"lock_helper": lock_helper, "lock_digest": lock_digest}
                                              if platform == "macos-arm64" else {}))
                    archives.update({(platform, host): path for host, path in zip(("codex", "claude"), paths)})
                    results = {report.stem: json.loads(report.read_text(encoding="utf-8"))
                               for report in evidence.glob("*.json")}
                    self.assertEqual(set(results), {f"package-{kind}-{host}" for kind in ("build", "integrity")
                                                   for host in ("codex", "claude")})
                    for phase, result in results.items():
                        self.assertEqual(result["phase"], phase)
                        self.assertEqual(result["exit_code"], 0)
                run.assert_not_called()
            archive_path = archives[("macos-arm64", "codex")]
            self.assertEqual({path.name for path in archives.values()}, {
                f"agent-work-kit-v1.2.3-{host}-{platform}.zip"
                for platform in PLATFORMS for host in ("codex", "claude")
            })
            for (platform, host), path in archives.items():
                with zipfile.ZipFile(path) as archive:
                    identity = json.loads(archive.read("release-info.json"))
                    self.assertEqual(identity["host"], host)
                    verify_contract_entries(verify_zip(path), contract_hashes(checkout))
                    self.assertEqual(identity["license"], "MIT")
                    self.assertEqual(archive.read("LICENSE"), (repository / "LICENSE").read_bytes())
                    self.assertEqual(identity["target"], PLATFORMS[platform]["target"])
                    self.assertEqual(archive.read("instructions/global-instructions.md"),
                                     b"instructions/global-instructions.md")
                    self.assertEqual(archive.namelist()[-2:], ["release-info.json", "SHA256SUMS"])
                    for member in archive.infolist():
                        self.assertEqual(member.date_time, (1980, 1, 1, 0, 0, 0))
                        self.assertEqual(member.compress_type, zipfile.ZIP_DEFLATED)
                        mode = member.external_attr >> 16
                        executable = member.filename.startswith("bin/") or member.filename.endswith((".sh", ".command"))
                        self.assertEqual(mode, stat.S_IFREG | (0o755 if executable else 0o644))
            with patch("release_package.checked_version", return_value="1.2.3"):
                build_downloaders(Path(__file__).resolve().parents[4], output)
                checksum_path = write_outer_checksums(repository, output)
            self.assertEqual(len(checksum_path.read_text(encoding="ascii").splitlines()), 6)
            with zipfile.ZipFile(archive_path) as archive:
                info = json.loads(archive.read("release-info.json"))
                self.assertEqual(archive.read("bin/work-install-lock"), b"native lock helper")
                self.assertEqual(archive.read("bin/work"), b"binary")
                self.assertEqual(archive.read("bin/skill"), b"skill binary")
                self.assertFalse(any("tooling" in name and name.startswith("bin/") for name in archive.namelist()))
                for name in skill_files:
                    self.assertEqual(archive.read(name), name.encode())
                self.assertNotIn("installer/cli/options.tsv", archive.namelist())
                for source in contract.glob("*.tsv"):
                    self.assertEqual(archive.read("installer/common/" + source.name), source.read_bytes())
                self.assertNotIn("installer/state/install-state.json", archive.namelist())
                for source in config["modules"]:
                    relative = Path(source).relative_to("os-scripts/mac/installer")
                    self.assertEqual(archive.read(Path("installer", relative).as_posix()), source.encode())
            self.assertEqual(info["version"], "1.2.3")
            self.assertEqual(info["host"], "codex")
            self.assertEqual(info["rust_workspace_version"], workspace_version)
            self.assertEqual(info["tested_environment"], environment)
            self.assertNotIn("e2e_runner", info)
            self.assertNotIn("minimum_os", info)

            for field in environment:
                incomplete = environment.copy()
                incomplete[field] = ""
                with self.subTest(field=field), self.assertRaises(ValueError):
                    build_packages(repository, output, "macos-arm64", binary, skill_binary, "a" * 40, incomplete, binary_identity_for("macos-arm64"))
            wrong_label = environment.copy()
            wrong_label["runner_label"] = "windows-latest"
            with self.assertRaises(ValueError):
                build_packages(repository, output, "macos-arm64", binary, skill_binary, "a" * 40, wrong_label, binary_identity_for("macos-arm64"))


if __name__ == "__main__":
    unittest.main()
