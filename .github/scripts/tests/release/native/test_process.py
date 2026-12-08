"""Native Installer output, cancellation and descendant cleanup checks."""

import io
import subprocess
import sys
import tempfile
import time
import unittest
from contextlib import redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "release"))
from release_install_e2e.process import run_installer_for_host, terminate_process_tree


class NativeProcessTests(unittest.TestCase):
    def test_installer_output_is_retained_for_assertions(self):
        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory)
            if sys.platform == "win32":
                script = home / "installer.bat"
                script.write_bytes(b"@echo off\r\necho Version: test\r\necho diagnostic 1>&2\r\n")
            else:
                script = home / "installer.sh"
                script.write_bytes(b"printf 'Version: test\\n'\nprintf 'diagnostic\\n' >&2\n")
            code, stdout, stderr = run_installer_for_host(script, home, answers="y\n", host="codex")
            self.assertEqual(code, 0)
            self.assertIn(b"Version: test", stdout)
            self.assertIn(b"diagnostic", stderr)


    def test_claude_host_is_passed_to_installer(self):
        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory)
            if sys.platform == "win32":
                script = home / "installer.bat"
                script.write_bytes(b"@echo off\r\necho %*\r\n")
            else:
                script = home / "installer.sh"
                script.write_bytes(b"printf '%s\\n' \"$*\"\n")
            code, stdout, _ = run_installer_for_host(script, home, host="claude")
            self.assertEqual(code, 0)
            self.assertIn(b"--host claude", stdout)


    def test_cancelled_installer_leaves_no_descendant_running(self):
        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory)
            marker = home / "descendant-finished"
            started_marker = home / "descendant-started"
            if sys.platform == "win32":
                script = home / "installer.bat"
                script.write_bytes(
                    b"@echo off\r\nstart /b cmd.exe /D /C \"echo started>" + str(started_marker).encode() + b" & ping -n 6 127.0.0.1 >nul & echo done>"
                    + str(marker).encode() + b"\"\r\nping -n 30 127.0.0.1 >nul\r\n")
            else:
                script = home / "installer.sh"
                script.write_bytes(
                    b"(echo started > '" + str(started_marker).encode() + b"'; sleep 5; echo done > '" + str(marker).encode() + b"') &\nsleep 30\n")
            original_popen = subprocess.Popen

            class CancelledPopen(original_popen):
                def communicate(self, input=None, timeout=None):
                    if timeout is None:
                        return super().communicate(input=input)
                    deadline = time.monotonic() + 5
                    while not started_marker.exists() and time.monotonic() < deadline:
                        time.sleep(0.05)
                    if not started_marker.exists():
                        raise AssertionError("installer descendant did not start")
                    raise KeyboardInterrupt

            log = io.StringIO()
            with redirect_stdout(log), self.assertRaises(KeyboardInterrupt):
                run_installer_for_host(script, home, host="codex", popen_factory=CancelledPopen)
            self.assertIn("Installer E2E cancelled:", log.getvalue())
            self.assertNotIn("termination failed", log.getvalue())
            time.sleep(8)
            self.assertFalse(marker.exists(), "installer descendant kept running after cancellation")


    def test_timed_out_installer_cleanup_is_bounded(self):
        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory)
            started_marker = home / "descendant-started"
            finished_marker = home / "descendant-finished"
            if sys.platform == "win32":
                script = home / "installer.bat"
                script.write_bytes(
                    b"@echo off\r\nstart /b cmd.exe /D /C \"echo started>"
                    + str(started_marker).encode() + b" & ping -n 6 127.0.0.1 >nul & echo done>"
                    + str(finished_marker).encode() + b"\"\r\nping -n 30 127.0.0.1 >nul\r\n")
            else:
                script = home / "installer.sh"
                script.write_bytes(b"(echo started > '" + str(started_marker).encode()
                                   + b"'; sleep 5; echo done > '" + str(finished_marker).encode()
                                   + b"') &\nsleep 30\n")
            original_popen = subprocess.Popen

            class TimedOutPopen(original_popen):
                def communicate(self, input=None, timeout=None):
                    deadline = time.monotonic() + 5
                    while not started_marker.exists() and time.monotonic() < deadline:
                        time.sleep(0.05)
                    if not started_marker.exists():
                        raise AssertionError("installer descendant did not start")
                    raise subprocess.TimeoutExpired(self.args, timeout)

            started = time.monotonic()
            with self.assertRaises(subprocess.TimeoutExpired):
                run_installer_for_host(script, home, host="codex", popen_factory=TimedOutPopen)
            self.assertLess(time.monotonic() - started, 15, "timeout cleanup took too long")
            time.sleep(7)
            self.assertFalse(finished_marker.exists(), "installer descendant kept running after timeout")


class WindowsProcessTests(unittest.TestCase):
    def test_windows_job_stops_descendant_after_parent_exits(self):
        from windows_job import CREATE_SUSPENDED, WindowsInstallerJob

        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory)
            started = home / "descendant-started"
            finished = home / "descendant-finished"
            script = home / "installer.bat"
            script.write_bytes(
                b"@echo off\r\nstart /b cmd.exe /D /C \"echo started>"
                + str(started).encode() + b" & ping -n 6 127.0.0.1 >nul & echo done>"
                + str(finished).encode() + b"\"\r\nping -n 2 127.0.0.1 >nul\r\n")
            job = WindowsInstallerJob()
            process = None
            try:
                process = subprocess.Popen(["cmd.exe", "/D", "/C", str(script)], cwd=home,
                                           stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                           stderr=subprocess.DEVNULL,
                                           creationflags=subprocess.CREATE_NEW_PROCESS_GROUP | CREATE_SUSPENDED)
                job.attach_and_resume(process)
                process.wait(timeout=10)
                self.assertTrue(started.exists(), "descendant did not start before parent exit")
                self.assertGreater(job.active_processes(), 0, "descendant was not retained in the job")
                self.assertTrue(terminate_process_tree(process, job=job))
                self.assertEqual(job.active_processes(), 0)
                time.sleep(6)
                self.assertFalse(finished.exists(), "descendant kept running after Job Object cleanup")
            finally:
                job.close()
                if process is not None and process.poll() is None:
                    process.kill()
                    process.wait(timeout=10)


class PosixProcessTests(unittest.TestCase):
    def test_descendant_is_killed_after_parent_exits(self):
        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory)
            marker = home / "descendant-finished"
            script = home / "installer.sh"
            script.write_bytes(b"(sleep 5; echo done > '" + str(marker).encode() + b"') &\n")
            original_popen = subprocess.Popen

            class ExitedPopen(original_popen):
                def communicate(self, input=None, timeout=None):
                    self.wait(timeout=5)
                    raise subprocess.TimeoutExpired(self.args, timeout)

            with self.assertRaises(subprocess.TimeoutExpired):
                run_installer_for_host(script, home, host="codex", popen_factory=ExitedPopen)
            time.sleep(7)
            self.assertFalse(marker.exists(), "descendant survived its parent and cleanup")


def load_tests(loader, tests, pattern):
    if sys.platform not in ("darwin", "win32"):
        raise RuntimeError("Native process tests require macOS or Windows")
    return unittest.TestSuite([loader.loadTestsFromTestCase(NativeProcessTests),
                              loader.loadTestsFromTestCase(WindowsProcessTests if sys.platform == "win32" else PosixProcessTests)])


if __name__ == "__main__":
    unittest.main()
