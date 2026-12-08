"""Exercise the actual Host simulation module entry outside the repo root."""

import os
import subprocess
import sys
import unittest
from pathlib import Path


class ModuleEntryTests(unittest.TestCase):
    def test_help_and_missing_inputs_from_non_install_cwd(self):
        cwd = Path(__file__).resolve().parent
        env = {**os.environ, "PYTHONPATH": str(cwd.parents[2] / "release")}
        command = [sys.executable, "-B", "-m", "host_simulation"]
        help_result = subprocess.run([*command, "--help"], cwd=cwd, env=env,
                                     capture_output=True, text=True, timeout=30)
        self.assertEqual(help_result.returncode, 0, help_result.stderr)
        self.assertIn("--host-skills-dir", help_result.stdout)
        invalid = subprocess.run(command, cwd=cwd, env=env, capture_output=True, text=True, timeout=30)
        self.assertNotEqual(invalid.returncode, 0)
        self.assertIn("source simulation requires explicit binaries and source root", invalid.stderr)

    def test_installed_entry_reaches_producer_validation_from_another_cwd(self):
        cwd = Path(__file__).resolve().parent
        identity = cwd / "missing-producer" / "binary-identity.json"
        env = {**os.environ, "PYTHONPATH": str(cwd.parents[2] / "release"),
               "VALIDATED_BINARY_IDENTITY": str(identity), "GITHUB_SHA": "a" * 40,
               "GITHUB_RUN_ID": "1", "BINARY_PRODUCER_ATTEMPT": "1"}
        invalid = subprocess.run(
            [sys.executable, "-B", "-m", "host_simulation", "--host-skills-dir", str(cwd)],
            cwd=cwd, env=env, capture_output=True, text=True, timeout=30,
        )
        self.assertNotEqual(invalid.returncode, 0)
        self.assertIn("ValueError: missing or unsafe binary identity", invalid.stderr)
