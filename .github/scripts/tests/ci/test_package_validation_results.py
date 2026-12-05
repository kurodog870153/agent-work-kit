import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "ci"))
from package_validation_results import CROSS_VOLUME_PASS, CROSS_VOLUME_SKIP, CROSS_VOLUME_SKIP_REASON, run


class PackageValidationResultsTests(unittest.TestCase):
    def test_records_actual_success_and_failure_once(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for code in (0, 7):
                with patch.dict("os.environ", {"GITHUB_SHA": "abc", "GITHUB_RUN_ID": "1", "GITHUB_RUN_ATTEMPT": "2", "RUNNER_OS": "Windows"}):
                    self.assertEqual(run(root, "package", [sys.executable, "-c", f"raise SystemExit({code})"]), code)
                result = json.loads((root / "package.json").read_text(encoding="utf-8"))
                self.assertEqual(result["exit_code"], code)
                self.assertEqual(result["commit"], "abc")
                self.assertEqual(result["run_attempt"], "2")
                self.assertEqual(result["platform"], "windows-x64-msvc")
                self.assertGreaterEqual(result["duration_seconds"], 0)

    def test_workflow_cli_preserves_child_exit_code_and_evidence(self):
        script = Path(__file__).resolve().parents[2] / "ci/package_validation_results.py"
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for code in (0, 7):
                with self.subTest(code=code):
                    completed = subprocess.run([sys.executable, "-B", str(script), "run",
                                                "--directory", directory, "--phase", f"package-{code}", "--",
                                                sys.executable, "-c", f"raise SystemExit({code})"],
                                               capture_output=True, text=True)
                    self.assertEqual(completed.returncode, code, completed.stderr)
                    record = json.loads((root / f"package-{code}.json").read_text(encoding="utf-8"))
                    self.assertEqual(record["exit_code"], code)


    def test_installer_core_requires_explicit_cross_volume_outcome(self):
        script = Path(__file__).resolve().parents[2] / "ci/package_validation_results.py"
        cases = (
            (CROSS_VOLUME_PASS, 0, 0, {"status": "passed"}),
            (CROSS_VOLUME_SKIP, 0, 0, {"status": "skipped", "reason": CROSS_VOLUME_SKIP_REASON}),
            ("", 0, 1, None),
            (CROSS_VOLUME_PASS + "\n" + CROSS_VOLUME_SKIP, 0, 1, None),
            ("[SKIP] Cross-volume recovery: other failure", 0, 1, None),
            (CROSS_VOLUME_PASS + "\n[SKIP] Other case", 0, 1, None),
            (CROSS_VOLUME_PASS + "\n[FAIL] Other case", 0, 1, None),
            (CROSS_VOLUME_SKIP, 7, 7, {"status": "skipped", "reason": CROSS_VOLUME_SKIP_REASON}),
        )
        with tempfile.TemporaryDirectory() as directory:
            for runner_os in ("macOS", "Windows"):
                for output, code, expected, outcome in cases:
                    with self.subTest(runner_os=runner_os, output=output, code=code):
                        with patch.dict("os.environ", {"RUNNER_OS": runner_os, "GITHUB_SHA": "abc",
                                                       "GITHUB_RUN_ID": "1", "GITHUB_RUN_ATTEMPT": "2"}):
                            completed = subprocess.run([sys.executable, "-B", str(script), "run",
                                                        "--directory", directory, "--phase", "installer-core", "--",
                                                        sys.executable, "-c", f"print({output!r}); raise SystemExit({code})"],
                                                       capture_output=True, text=True)
                        self.assertEqual(completed.returncode, expected, completed.stderr)
                        record = json.loads((Path(directory) / "installer-core.json").read_text(encoding="utf-8"))
                        self.assertEqual(record["exit_code"], expected)
                        self.assertEqual(record["platform"], "macos-arm64" if runner_os == "macOS" else "windows-x64-msvc")
                        self.assertEqual(record["run_attempt"], "2")
                        if outcome is not None:
                            self.assertEqual(record["cross_volume_recovery"], outcome)
                        else:
                            self.assertEqual(record["cross_volume_recovery"]["status"], "unavailable")
