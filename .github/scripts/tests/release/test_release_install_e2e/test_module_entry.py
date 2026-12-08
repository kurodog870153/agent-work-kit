"""Exercise the native validation module entry without launching installers."""

import os
import subprocess
import sys
import unittest
from pathlib import Path


class ModuleEntryTests(unittest.TestCase):
    def test_help_and_required_zip_pair_from_non_install_cwd(self):
        cwd = Path(__file__).resolve().parent
        env = {**os.environ, "PYTHONPATH": str(cwd.parents[2] / "release")}
        command = [sys.executable, "-B", "-m", "release_install_e2e"]
        help_result = subprocess.run([*command, "--help"], cwd=cwd, env=env,
                                     capture_output=True, text=True, timeout=30)
        self.assertEqual(help_result.returncode, 0, help_result.stderr)
        self.assertIn("--installed-host-evidence", help_result.stdout)
        invalid = subprocess.run(
            [*command, "--codex-zip", "input.zip", "--checksums", "SHA256SUMS.txt", "--platform", "windows-x64-msvc",
             "--installed-host-evidence", "evidence"],
            cwd=cwd, env=env, capture_output=True, text=True, timeout=30,
        )
        self.assertEqual(invalid.returncode, 2, invalid.stderr)
        self.assertIn("arguments are required: --claude-zip", invalid.stderr)
