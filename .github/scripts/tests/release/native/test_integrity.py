"""Actual native package verifiers: valid bytes and tampered bytes."""
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
ROOT = Path(__file__).resolve().parents[5]
sys.path.insert(0, str(ROOT / ".github/scripts/release"))
import release_package_integrity as integrity


class NativeIntegrityTests(unittest.TestCase):
    def test_native_verifier_accepts_valid_and_rejects_tampered_content(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            item = root / "work.txt"
            item.write_bytes(b"work")
            integrity.create_manifest(root)
            environment = os.environ.copy()
            if sys.platform == "win32":
                script = ROOT / "os-scripts/windows/installer/package/verify-integrity.ps1"
                command = ["powershell.exe", "-NoProfile", "-File", str(script), "-PackageRoot", str(root)]
                system = Path(os.environ.get("SystemRoot", r"C:\Windows"))
                environment["PATH"] = os.pathsep.join((str(system / "System32"), str(system / "System32/WindowsPowerShell/v1.0")))
            elif sys.platform == "darwin":
                script = ROOT / "os-scripts/mac/installer/package/verify-integrity.sh"
                command = ["bash", "-c", 'source "$1"; verify_release_package "$2"', "verify", str(script), str(root)]
            else:
                raise RuntimeError("native integrity verifier requires macOS or Windows")
            result = subprocess.run(command, capture_output=True, text=True, env=environment)
            self.assertEqual(result.returncode, 0, result.stderr)
            item.write_bytes(b"tampered")
            self.assertNotEqual(subprocess.run(command, capture_output=True, env=environment).returncode, 0)


if __name__ == "__main__":
    unittest.main()
