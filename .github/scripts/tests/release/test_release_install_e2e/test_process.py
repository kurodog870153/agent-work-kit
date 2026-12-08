"""Installer timeout and cancellation behavior."""

import io
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "release"))
from release_install_e2e.process import run_installer_for_host, terminate_process_tree


class ProcessTests(unittest.TestCase):
    def test_interrupted_installer_logs_captured_output(self):
        with tempfile.TemporaryDirectory() as directory:
            class InterruptedProcess:
                pid = 1234

                def __init__(self, *_args, **kwargs):
                    self.stdout = kwargs["stdout"]
                    self.stderr = kwargs["stderr"]

                def __enter__(self):
                    return self

                def __exit__(self, *_args):
                    return False

                def communicate(self, **_kwargs):
                    self.stdout.write(b"Replace Global AGENTS.md? (y/n)\n")
                    self.stderr.write(b"installer diagnostic\n")
                    raise KeyboardInterrupt

                def poll(self):
                    return None

            for cleanup_ok in (True, False):
                log = io.StringIO()
                with self.subTest(cleanup_ok=cleanup_ok):
                    with patch("release_install_e2e.process.terminate_process_tree", return_value=cleanup_ok):
                        with redirect_stdout(log), self.assertRaises(KeyboardInterrupt):
                            run_installer_for_host(Path("installer"), Path(directory), host="codex",
                                                   popen_factory=InterruptedProcess)
                    self.assertIn("reason=KeyboardInterrupt", log.getvalue())
                    self.assertIn("pid=1234, phase=", log.getvalue())
                    self.assertIn("child_exit_at_cancel=None", log.getvalue())
                    self.assertIn("Replace Global AGENTS.md? (y/n)", log.getvalue())
                    self.assertIn("installer diagnostic", log.getvalue())
                    if not cleanup_ok:
                        self.assertIn("cleanup incomplete after cancellation", log.getvalue())



    def test_parent_exit_before_cleanup_is_reported_on_windows(self):
        class ExitedParent:
            pid = 1234

            def poll(self):
                return 0

        log = io.StringIO()
        with patch("release_install_e2e.process.sys.platform", "win32"), redirect_stdout(log):
            self.assertFalse(terminate_process_tree(ExitedParent()))
        self.assertIn("cannot verify descendants", log.getvalue())
