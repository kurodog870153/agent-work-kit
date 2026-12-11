"""Regression tests for the pull request version guard."""

import importlib.util
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch


SPEC = importlib.util.spec_from_file_location("version_guard", Path(__file__).resolve().parents[2] / "version-guard/version_guard.py")
guard = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(guard)


class VersionGuardTests(unittest.TestCase):
    def test_baseline_uses_project_version(self):
        with patch.object(guard.subprocess, "run", return_value=Mock(returncode=0, stdout="1.0.1\n")) as run:
            self.assertEqual(guard.baseline_version(Path("."), "main"), "1.0.1\n")
        run.assert_called_once()
        self.assertEqual(run.call_args.args[0], ["git", "show", "main:VERSION"])

    def test_candidate_context_uses_explicit_event_baselines(self):
        sha, base, head = "a" * 40, "b" * 40, "c" * 40
        pull = {"pull_request": {"number": 3, "base": {"ref": "main", "sha": base}, "head": {"sha": head}}}
        push = {"ref": "refs/heads/main", "before": base, "after": sha}
        with patch.object(guard.subprocess, "run", return_value=Mock(stdout=sha)) as run:
            self.assertEqual(guard.candidate_context(Path("."), "pull_request", pull, sha), base)
            self.assertEqual(guard.candidate_context(Path("."), "push", push, sha), base)
            self.assertIn(["git", "merge-base", "--is-ancestor", head, sha], [c.args[0] for c in run.call_args_list])
            for name, event in (("workflow_dispatch", push), ("push", {**push, "before": "0" * 40}),
                                ("push", {**push, "after": base}), ("push", {**push, "before": sha}),
                                ("push", {**push, "ref": "refs/heads/feature"}),
                                ("pull_request", {"pull_request": {**pull["pull_request"], "base": {"ref": "other", "sha": base}}})):
                with self.subTest(name=name, event=event), self.assertRaises(ValueError):
                    guard.candidate_context(Path("."), name, event, sha)
        with patch.object(guard.subprocess, "run", return_value=Mock(stdout=base)), self.assertRaises(ValueError):
            guard.candidate_context(Path("."), "push", push, sha)

    def test_semver_ordering(self):
        for newer, older in [
            ("0.10.0", "0.9.9"),
            ("1.0.0", "1.0.0-rc.9"),
            ("1.0.0-rc.10", "1.0.0-rc.9"),
            ("2.0.0", "1.999.999"),
        ]:
            self.assertGreater(guard.compare_versions(newer, older), 0)
            self.assertLess(guard.compare_versions(older, newer), 0)

    def test_invalid_semver(self):
        for version in ["1.0", "01.0.0", "1.0.0-01", "1.0.0+", "v1.0.0"]:
            with self.subTest(version=version), self.assertRaises(ValueError):
                guard.parse_version(version)

    def test_workspace_and_lock(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            workspace = root / "cli"
            (workspace / "crates" / "sample").mkdir(parents=True)
            baseline = "0.1.0\n"
            (root / "VERSION").write_text("0.2.0\n", encoding="utf-8")
            (workspace / "crates" / "sample" / "Cargo.toml").write_text(
                '[package]\nname = "sample"\nversion.workspace = true\n', encoding="utf-8"
            )
            (workspace / "Cargo.toml").write_text(
                '[workspace]\nmembers = ["crates/sample"]\n[workspace.package]\nversion = "0.1.0"\n',
                encoding="utf-8",
            )
            lock = workspace / "Cargo.lock"
            lock.write_text('[[package]]\nname = "sample"\nversion = "0.1.0"\n', encoding="utf-8")
            self.assertEqual(guard.validate_workspace(root, baseline), "0.2.0")
            for version in ["0.1.0", "0.0.9", "invalid"]:
                (root / "VERSION").write_text(f"{version}\n", encoding="utf-8")
                with self.subTest(version=version), self.assertRaises(ValueError):
                    guard.validate_workspace(root, baseline)
            (root / "VERSION").write_text("0.2.0\n", encoding="utf-8")
            (workspace / "Cargo.toml").write_text(
                '[workspace]\nmembers = ["crates/sample"]\n[workspace.package]\nversion = "0.2.0"\n',
                encoding="utf-8",
            )
            lock.write_text('[[package]]\nname = "sample"\nversion = "0.2.0"\n', encoding="utf-8")
            self.assertEqual(guard.validate_workspace(root, baseline), "0.2.0")
            lock.write_text('[[package]]\nname = "sample"\nversion = "0.1.0"\n', encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "Cargo.lock workspace versions"):
                guard.validate_workspace(root, baseline)
            (workspace / "Cargo.toml").write_text(
                '[workspace]\nmembers = ["crates/sample"]\n[workspace.package]\nversion = "0.1.0"\n',
                encoding="utf-8",
            )
            lock.write_text('[[package]]\nname = "sample"\nversion = "0.2.0"\n', encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "Cargo.lock workspace versions"):
                guard.validate_workspace(root, baseline)

    def test_legacy_candidate_workspace_cannot_pass_version_guard(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            workspace = root / "rust"
            workspace.mkdir()
            (workspace / "Cargo.toml").write_text(
                '[workspace]\nmembers = []\n[workspace.package]\nversion = "1.0.0"\n', encoding="utf-8")
            (workspace / "Cargo.lock").write_text("package = []\n", encoding="utf-8")
            (root / "VERSION").write_text("2.0.0\n", encoding="utf-8")
            with self.assertRaises(FileNotFoundError) as error:
                guard.validate_workspace(root, "1.0.0")
            self.assertEqual(Path(error.exception.filename), root / "cli/Cargo.toml")

    def test_tooling_inherits_workspace_version(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            workspace = root / "cli"
            tooling = workspace / "crates/skill/skill-cli"
            tooling.mkdir(parents=True)
            (root / "VERSION").write_text("2.0.0\n", encoding="utf-8")
            (workspace / "Cargo.toml").write_text(
                '[workspace]\nmembers = ["crates/skill/skill-cli"]\n'
                '[workspace.package]\nversion = "2.0.0"\n', encoding="utf-8"
            )
            manifest = '[package]\nname = "skill-cli"\nversion.workspace = true\n'
            (tooling / "Cargo.toml").write_text(manifest, encoding="utf-8")
            (workspace / "Cargo.lock").write_text(
                '[[package]]\nname = "skill-cli"\nversion = "2.0.0"\n', encoding="utf-8"
            )
            self.assertEqual(guard.validate_lock(root, guard.tomllib.loads((workspace / "Cargo.toml").read_text())), "2.0.0")
            (tooling / "Cargo.toml").write_text(manifest.replace("version.workspace = true", 'version = "2.0.0"'), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "must inherit workspace"):
                guard.validate_lock(root, guard.tomllib.loads((workspace / "Cargo.toml").read_text()))
            (tooling / "Cargo.toml").write_text(manifest, encoding="utf-8")
            (workspace / "Cargo.lock").write_text(
                '[[package]]\nname = "skill-cli"\nversion = "1.0.0"\n', encoding="utf-8"
            )
            with self.assertRaisesRegex(ValueError, "Cargo.lock workspace versions"):
                guard.validate_lock(root, guard.tomllib.loads((workspace / "Cargo.toml").read_text()))

    def test_glob_members_validate_every_package_and_reject_empty_pattern(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            workspace = root / "cli"
            (root / "VERSION").write_text("2.0.0\n", encoding="utf-8")
            for name in ("skill-api", "skill-model"):
                crate = workspace / "crates/skill" / name
                crate.mkdir(parents=True)
                (crate / "Cargo.toml").write_text(
                    f'[package]\nname = "{name}"\nversion.workspace = true\n', encoding="utf-8"
                )
            manifest_path = workspace / "Cargo.toml"
            manifest_path.write_text(
                '[workspace]\nmembers = ["crates/skill/*"]\n'
                '[workspace.package]\nversion = "2.0.0"\n', encoding="utf-8"
            )
            (workspace / "Cargo.lock").write_text(
                '[[package]]\nname = "skill-api"\nversion = "2.0.0"\n'
                '[[package]]\nname = "skill-model"\nversion = "2.0.0"\n', encoding="utf-8"
            )
            manifest = guard.tomllib.loads(manifest_path.read_text())
            self.assertEqual(guard.validate_lock(root, manifest), "2.0.0")
            (workspace / "crates/skill/skill-model/Cargo.toml").write_text(
                '[package]\nname = "skill-model"\nversion = "2.0.0"\n', encoding="utf-8"
            )
            with self.assertRaisesRegex(ValueError, "must inherit workspace"):
                guard.validate_lock(root, manifest)
            manifest["workspace"]["members"] = ["crates/missing/*"]
            with self.assertRaisesRegex(ValueError, "matches no directories"):
                guard.validate_lock(root, manifest)


if __name__ == "__main__":
    unittest.main()
