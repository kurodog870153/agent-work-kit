"""Installation state and native installer dispatch."""

import hashlib
import json
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "release"))
from release_install_e2e.layout import HostLayout
from release_install_e2e.package import extract_checked
from installer_snapshot import Snapshot
from host_simulation.installed_entry import read_installed_entry
from release_package_integrity import create_manifest
from release_install_e2e.runner import exercise_package
from release_install_e2e.verification import (
    assert_installation, assert_package_skill_tree, expected_skill_tree, expected_zip_skills,
)


class InstallationTests(unittest.TestCase):
    def test_host_layout_snapshot_covers_skills_cli_and_instructions(self):
        for platform in ("macos-arm64", "windows-x64-msvc"):
            for host, skills_path, instructions_path in (
                ("codex", ".agents/skills", ".codex/AGENTS.md"),
                ("claude", ".claude/skills", ".claude/CLAUDE.md"),
            ):
                with self.subTest(platform=platform, host=host), tempfile.TemporaryDirectory() as directory:
                    home = Path(directory)
                    layout = HostLayout(home, host, platform)
                    self.assertEqual(layout.discovery, home / skills_path)
                    self.assertEqual(layout.skills, layout.install / "skills")
                    self.assertEqual(layout.global_file, home / instructions_path)
                    self.assertEqual(layout.work.suffix, ".exe" if platform == "windows-x64-msvc" else "")
                    self.assertEqual(layout.snapshot(), {})
                    (layout.skills / "work").mkdir(parents=True)
                    (layout.skills / "work/instructions.md").write_text(host, encoding="utf-8")
                    (layout.discovery / "work").mkdir(parents=True)
                    (layout.discovery / "work/SKILL.md").write_text(host, encoding="utf-8")
                    (layout.install / "bin").mkdir(parents=True)
                    layout.work.write_text(host, encoding="utf-8")
                    layout.global_dir.mkdir(parents=True, exist_ok=True)
                    layout.global_file.write_text(host, encoding="utf-8")
                    original = layout.snapshot()
                    self.assertEqual(
                        {Path(path) for path in original if original[path] != "directory"},
                        {layout.skills / "work/instructions.md", layout.discovery / "work/SKILL.md",
                         layout.work, layout.global_file},
                    )
                    layout.global_file.write_text(host + " updated", encoding="utf-8")
                    self.assertNotEqual(layout.snapshot(), original)

    def test_snapshot_records_empty_directories_and_raw_state(self):
        with tempfile.TemporaryDirectory() as directory:
            layout = HostLayout(Path(directory), "codex", "macos-arm64")
            empty = layout.discovery / "work/empty"
            empty.mkdir(parents=True)
            layout.install.mkdir()
            without_state = layout.snapshot()
            self.assertEqual(without_state[str(empty)], "directory")
            layout.state.write_bytes(b"invalid state\x00")
            invalid = layout.snapshot()
            self.assertNotEqual(invalid, without_state)
            layout.state.write_bytes(b"invalid state\x01")
            self.assertNotEqual(layout.snapshot(), invalid)
            empty.rmdir()
            self.assertNotIn(str(empty), layout.snapshot())

    def test_pending_transaction_checks_both_locations(self):
        with tempfile.TemporaryDirectory() as directory:
            layout = HostLayout(Path(directory), "codex", "macos-arm64")
            layout.install.mkdir(parents=True)
            self.assertFalse(layout.has_pending_transaction())
            for pending in (layout.transaction, layout.legacy_transaction):
                with self.subTest(pending=pending):
                    pending.write_bytes(b"unknown journal")
                    self.assertTrue(layout.has_pending_transaction())
                    pending.unlink()
                    self.assertFalse(layout.has_pending_transaction())

    def test_snapshot_preserves_platform_unsafe_policy_and_io_errors(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "檔案 with space"
            path.write_bytes(b"abc")
            snapshot = Snapshot()
            snapshot.capture(root)
            self.assertEqual(snapshot.entries[str(path)],
                             "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
            with patch("installer_snapshot.path_hash", side_effect=PermissionError("read rejected")):
                with self.assertRaisesRegex(PermissionError, "read rejected"):
                    Snapshot().capture(root)
            with patch("installer_snapshot.os.scandir", side_effect=PermissionError("enumeration rejected")):
                with self.assertRaisesRegex(PermissionError, "enumeration rejected"):
                    Snapshot().capture(root)
            with patch.object(type(path), "lstat") as lstat:
                lstat.return_value.st_mode = stat.S_IFDIR
                lstat.return_value.st_file_attributes = stat.FILE_ATTRIBUTE_REPARSE_POINT
                with self.assertRaisesRegex(ValueError, "unsafe snapshot entry"):
                    Snapshot(reject_unsafe=True).capture(path)
                observed = Snapshot()
                observed.capture(path)
                self.assertEqual(observed.entries, {str(path): "unsafe entry"})
            target = root / "t"
            target.mkdir()
            (target / "probe").write_bytes(b"abc")
            worker = Path(__file__).resolve().parents[3] / "release/installer_snapshot.py"
            result = subprocess.run(
                [sys.executable, "-B", str(worker), "windows", str(root), "--stream"],
                input=b"\xef\xbb\xbfsnapshot\r\nsnapshot\r\n", capture_output=True, check=True, timeout=30,
            )
            first, second = result.stdout.splitlines()
            self.assertTrue(first)
            self.assertEqual(first, second)

    def test_both_platforms_pass_zip_host_into_native_installer(self):
        def start_install(script, root, host, platform, info, expected_skills, common, run_installer):
            self.assertNotIn("--dry-run", common)
            run_installer(script, root, common)

        for platform, suffix in (("macos-arm64", ".command"), ("windows-x64-msvc", ".bat")):
            for host in ("codex", "claude"):
                with self.subTest(platform=platform, host=host), tempfile.TemporaryDirectory() as directory:
                    root = Path(directory)
                    package = root / "package"
                    package.mkdir()
                    (package / f"install-agent-work-kit-from-package{suffix}").touch()
                    default = HostLayout(root, host, platform)
                    custom = HostLayout(root, host, platform, base_dir=root / "custom")
                    with (patch("release_install_e2e.runner.exercise_cli_entries") as cli_checks,
                          patch("release_install_e2e.runner.install_package", side_effect=start_install),
                          patch("release_install_e2e.runner.run_installer_for_host",
                                side_effect=RuntimeError("installer reached")) as installer):
                        with self.assertRaisesRegex(RuntimeError, "installer reached"):
                            exercise_package(package, root, platform, {"host": host}, (frozenset(), frozenset()),
                                             root / "evidence", root / "host.zip", default, custom)
                    self.assertEqual(installer.call_args.kwargs["host"], host)
                    self.assertEqual(cli_checks.call_count, int(host == "codex"))

    def test_installation_requires_the_exact_source_tree_even_with_a_consistent_state(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            platform = "windows-x64-msvc" if sys.platform == "win32" else "macos-arm64"
            layout = HostLayout(root, "claude", platform)
            source = root / "source-skills"
            for relative in ("shared/bootstrap.md", "work/instructions/instructions.md",
                             "tooling/instructions/instructions.md", "work/SKILL.md", "tooling/SKILL.md",
                             "work/instructions/nested/expected.md"):
                path = source / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(relative, encoding="utf-8")
            expected = expected_skill_tree(source)
            archive = root / "skills.zip"
            staging = root / "staging"
            shutil.copytree(source, staging / "skills")
            create_manifest(staging)
            with ZipFile(archive, "w") as package:
                for path in staging.rglob("*"):
                    if path.is_file():
                        package.write(path, path.relative_to(staging).as_posix())
            self.assertEqual(expected, expected_zip_skills(archive))

            extracted = root / "extracted-package"
            verified_entries = extract_checked(archive, extracted)
            packaged = extracted / "skills"
            self.assertEqual(assert_package_skill_tree(expected, packaged, verified_entries), expected)
            self.assertEqual(assert_package_skill_tree(expected, packaged), expected)
            nested_package = packaged / "work/instructions/nested/expected.md"
            original_package = nested_package.read_bytes()
            nested_package.unlink()
            with self.assertRaisesRegex(AssertionError, "packaged Skills differ"):
                assert_package_skill_tree(expected, packaged)
            nested_package.write_bytes(b"changed")
            with self.assertRaisesRegex(AssertionError, "packaged Skills differ"):
                assert_package_skill_tree(expected, packaged)
            nested_package.write_bytes(original_package)
            extra_package = nested_package.with_name("extra.md")
            extra_package.write_bytes(b"extra")
            with self.assertRaisesRegex(AssertionError, "packaged Skills differ"):
                assert_package_skill_tree(expected, packaged)
            extra_package.unlink()
            template = packaged / "work/SKILL.md"
            template.write_bytes(b"changed template")
            with self.assertRaisesRegex(AssertionError, "packaged Skill entry template differs"):
                assert_package_skill_tree(expected, packaged)
            template.write_bytes((source / "work/SKILL.md").read_bytes())
            self.assertEqual(assert_package_skill_tree(expected, packaged), expected)

            shutil.copytree(source, layout.skills)
            for name in ("work", "tooling"):
                (layout.skills / name / "SKILL.md").unlink()
                entry = layout.discovery / name / "SKILL.md"
                entry.parent.mkdir(parents=True)
                paths = {
                    "Shared Bootstrap": layout.skills / "shared/bootstrap.md",
                    "Skill Root": layout.skills / name / "instructions/instructions.md",
                    "Skill CLI": layout.skill,
                    "Skill CLI --install": layout.skills,
                    "Installation State": layout.state,
                }
                if name == "work":
                    paths["Work CLI"] = layout.work
                lines = [f"- {label}: {json.dumps(str(path))}" for label, path in paths.items()]
                entry.write_text(f"---\nname: {name}\n---\n" + "\n".join(lines), encoding="utf-8")
            layout.work.parent.mkdir()
            for binary in (layout.work, layout.skill):
                binary.write_bytes(b"fixture")
            info = {"version": "1.2.3", "rust_workspace_version": "1.2.3"}

            def write_state(host="claude"):
                files = {}
                for part in ("skills", "bin"):
                    for path in (layout.install / part).rglob("*"):
                        if path.is_file():
                            files[path.relative_to(layout.install).as_posix()] = path
                for name in ("work", "tooling"):
                    files[f"host-skills/{name}/SKILL.md"] = layout.discovery / name / "SKILL.md"
                state = {
                    "host": host, **info, "base_dir": str(layout.base_dir), "global_instructions_dir": None,
                    "response_language": "auto", "status": "installed",
                    "files": [{"path": name, "sha256": hashlib.sha256(path.read_bytes()).hexdigest()}
                              for name, path in sorted(files.items())],
                }
                layout.state.write_bytes((json.dumps(state, ensure_ascii=False, indent=2) + "\n").encode())

            write_state("codex")
            with self.assertRaisesRegex(AssertionError, "unexpected installation state"):
                assert_installation(layout, info, expected, False)
            write_state()
            observation = layout.observe()
            assert_installation(layout, info, expected, False, observation=observation)
            self.assertEqual(observation.entries, layout.snapshot())
            for pending in (layout.transaction, layout.legacy_transaction):
                pending.mkdir()
                (pending / "plan").write_bytes(b"unsupported journal")
                with self.assertRaisesRegex(AssertionError, "^installation has a pending transaction$"):
                    read_installed_entry(layout.discovery, "work")
                self.assertEqual((pending / "plan").read_bytes(), b"unsupported journal")
                (pending / "plan").unlink()
                pending.rmdir()
                missing = pending.parent / "absent"
                if sys.platform == "win32":
                    subprocess.run(["cmd.exe", "/d", "/c", "mklink", "/j", pending.name, missing.name],
                                   cwd=pending.parent, check=True, capture_output=True)
                else:
                    pending.symlink_to(missing, target_is_directory=True)
                try:
                    self.assertFalse(pending.exists())
                    self.assertTrue(layout.has_pending_transaction())
                    with self.assertRaisesRegex(AssertionError, "^installation has a pending transaction$"):
                        read_installed_entry(layout.discovery, "work")
                finally:
                    if sys.platform == "win32":
                        pending.rmdir()
                    else:
                        pending.unlink()

            nested = layout.skills / "work/instructions/nested/expected.md"
            original = nested.read_bytes()
            nested.unlink()
            write_state()
            with self.assertRaisesRegex(AssertionError, "installed Skills differ from source"):
                assert_installation(layout, info, expected, False)
            nested.write_bytes(original)

            extra_dir = layout.skills / "work/instructions/extra"
            extra_dir.mkdir()
            write_state()
            with self.assertRaisesRegex(AssertionError, "installed Skills differ from source"):
                assert_installation(layout, info, expected, False)
            extra_dir.rmdir()
            for relative in ("work/instructions/nested/unknown.md", "tooling/SKILL.md", "shared/SKILL.md"):
                with self.subTest(relative=relative):
                    extra = layout.skills / relative
                    extra.write_bytes(b"extra")
                    write_state()
                    with self.assertRaisesRegex(AssertionError, "installed Skills differ from source"):
                        assert_installation(layout, info, expected, False)
                    extra.unlink()
            (source / "shared/SKILL.md").write_bytes(b"invalid source role")
            with self.assertRaisesRegex(AssertionError, "Shared role"):
                expected_skill_tree(source)
