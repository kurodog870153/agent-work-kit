"""Installation state and native installer dispatch."""

import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "release"))
from release_install_e2e.layout import HostLayout
from release_install_e2e.runner import exercise_package
from release_install_e2e.verification import assert_installation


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
                    self.assertEqual(len(original), 4)
                    layout.global_file.write_text(host + " updated", encoding="utf-8")
                    self.assertNotEqual(layout.snapshot(), original)

    def test_both_platforms_pass_zip_host_into_native_installer(self):
        for platform, suffix in (("macos-arm64", ".command"), ("windows-x64-msvc", ".bat")):
            for host in ("codex", "claude"):
                with self.subTest(platform=platform, host=host), tempfile.TemporaryDirectory() as directory:
                    root = Path(directory)
                    package = root / "package"
                    package.mkdir()
                    (package / f"install-agent-work-kit-from-package{suffix}").touch()
                    default = HostLayout(root, host, platform)
                    custom = HostLayout(root, host, platform, base_dir=root / "custom")
                    with patch("release_install_e2e.runner.run_installer_for_host",
                               side_effect=RuntimeError("installer reached")) as installer:
                        with self.assertRaisesRegex(RuntimeError, "installer reached"):
                            exercise_package(package, root, platform, {"host": host},
                                             root / "evidence", root / "host.zip", default, custom)
                    self.assertEqual(installer.call_args.kwargs["host"], host)

    def test_installation_state_is_accepted_only_for_its_own_host_and_resources(self):
        with tempfile.TemporaryDirectory() as directory:
            layout = HostLayout(Path(directory), "claude", "macos-arm64")
            layout.install.mkdir(parents=True)
            state = {"host": "claude", "version": "1.2.3", "rust_workspace_version": "1.2.3",
                     "base_dir": str(layout.base_dir),
                     "global_instructions_dir": None, "response_language": "auto", "status": "installed", "files": []}
            layout.state.write_text(json.dumps(state), encoding="utf-8")
            info = {"version": "1.2.3", "rust_workspace_version": "1.2.3"}
            layout.state.write_text(json.dumps({**state, "host": "codex"}), encoding="utf-8")
            with self.assertRaisesRegex(AssertionError, "unexpected installation state"):
                assert_installation(layout, info, False)
            layout.state.write_text(json.dumps(state), encoding="utf-8")
            with self.assertRaisesRegex(AssertionError, "omitted work/instructions/instructions.md"):
                assert_installation(layout, info, False)
