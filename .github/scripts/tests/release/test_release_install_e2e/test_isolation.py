"""Windows firewall registration."""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "release"))
from release_install_e2e.isolation import register_windows_e2e_clis


class IsolationTests(unittest.TestCase):
    def test_windows_cli_registration_uses_concrete_binary_paths(self):
        with tempfile.TemporaryDirectory() as directory:
            program = Path(directory) / "work.exe"
            program.write_bytes(b"binary")
            recorded = []

            def register(command, **kwargs):
                self.assertIn("register_programs.ps1", " ".join(command))
                self.assertEqual(command[-4], "-Rule")
                self.assertEqual(command[-3], "unit-test")
                self.assertEqual(command[-2], "-PathsFile")
                recorded.extend(json.loads(Path(command[-1]).read_text(encoding="utf-8")))
                return subprocess.CompletedProcess(command, 0, "", "")

            with patch.dict("os.environ", {"AGENT_WORK_KIT_E2E_RULE_PREFIX": "unit-test"}):
                with patch("release_install_e2e.isolation.sys.platform", "win32"):
                    with patch("release_install_e2e.isolation.subprocess.run", side_effect=register):
                        register_windows_e2e_clis(program, program, Path(directory) / "missing.exe")
            self.assertEqual(recorded, [str(program.resolve())])

    def test_windows_cli_registration_is_inert_without_isolation(self):
        with patch.dict("os.environ", {"AGENT_WORK_KIT_E2E_RULE_PREFIX": ""}):
            with patch("release_install_e2e.isolation.subprocess.run") as run:
                register_windows_e2e_clis(Path("work.exe"))
                run.assert_not_called()
