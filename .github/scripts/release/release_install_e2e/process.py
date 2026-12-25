"""Native installer process lifecycle and cancellation cleanup."""

import json
import os
import signal
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

from .isolation import register_windows_e2e_clis
from .layout import HostLayout

if sys.platform == "win32":
    from windows_job import CREATE_SUSPENDED, WindowsInstallerJob


# Reported by every installer log line so a cancelled release run can be traced
# back to the scenario that was executing at the time.
PHASE = {"current": "startup"}


def set_phase(phase):
    PHASE["current"] = phase


def terminate_process_tree(process, grace=30, job=None):
    """Stop the installer and every descendant so a cancelled run leaves nothing behind."""
    if process is None:
        return True
    if job is not None:
        try:
            stopped = job.terminate_and_wait(grace)
            if stopped:
                process.wait(timeout=grace)
            return stopped
        except (OSError, RuntimeError) as error:
            print(f"Installer E2E Job Object termination failed: pid={process.pid}, "
                  f"reason={type(error).__name__}: {error}", flush=True)
            return False
    if sys.platform == "win32" and process.poll() is not None:
        print(f"Installer E2E cannot verify descendants after parent exited: pid={process.pid}", flush=True)
        return False
    try:
        if sys.platform == "win32":
            taskkill = Path(os.environ.get("SystemRoot", r"C:\Windows")) / "System32" / "taskkill.exe"
            result = subprocess.run([str(taskkill), "/F", "/T", "/PID", str(process.pid)],
                                    capture_output=True, timeout=60, check=False)
            if result.returncode:
                print(f"Installer E2E taskkill failed: pid={process.pid}, exit={result.returncode}, "
                      f"stderr={result.stderr.decode('utf-8', errors='replace')}", flush=True)
                return False
        else:
            # The new session's process group ID remains the launch PID even if
            # the installer exits before its descendants.
            os.killpg(process.pid, signal.SIGKILL)
    except (OSError, AttributeError, subprocess.SubprocessError) as error:
        print(f"Installer E2E process tree termination failed: pid={process.pid}, "
              f"reason={type(error).__name__}: {error}", flush=True)
        return False
    try:
        process.wait(timeout=grace)
    except subprocess.TimeoutExpired:
        print(f"Installer E2E process tree still alive after termination: pid={process.pid}",
              flush=True)
        return False
    except AttributeError:
        return False
    return True


def run_installer_for_host(script, home, options=(), answers=None, extra_env=None, stream_output=False, *,
                           host, popen_factory=None, powershell_batch=False):
    if tuple(options) not in (("--help",), ("-h",)) and "--host" not in options:
        options = ("--host", host, *options)
    environment = os.environ.copy()
    spawn = {}
    if sys.platform == "win32":
        system_root = Path(os.environ.get("SystemRoot", r"C:\Windows"))
        system_paths = (system_root / "System32", system_root / "System32/WindowsPowerShell/v1.0")
        environment["PATH"] = os.pathsep.join(map(str, system_paths))
        if powershell_batch:
            entry_test = Path(__file__).resolve().parents[2] / "tests/release/windows/package/test_entry.ps1"
            environment["AGENT_WORK_KIT_TEST_BATCH_ARGUMENTS"] = json.dumps({"host": host, "options": options})
            command = ["powershell.exe", "-NoProfile", "-File", str(entry_test), "-VerifiedEntry", str(script)]
        else:
            command = ["cmd.exe", "/D", "/C", str(script), *options]
        # Keep the installer out of this console's process group. A runner
        # cancellation then reaches only this Python process, so the installer
        # never stops on "Terminate batch job" and steals the next answer from
        # its own stdin pipe.
        spawn["creationflags"] = subprocess.CREATE_NEW_PROCESS_GROUP | CREATE_SUSPENDED
    else:
        environment["PATH"] = "/usr/bin:/bin"
        command = ["bash", str(script), *options]
        spawn["start_new_session"] = True
    environment.update({"USERPROFILE": str(home), "HOME": str(home), "CI": "true"})
    environment.update(extra_env or {})
    input_data = answers.encode("utf-8") if answers is not None else None
    stdin = subprocess.PIPE if answers is not None else subprocess.DEVNULL
    started = time.monotonic()
    print(f"Installer E2E started: {script.name}, case={home.name}, "
          f"options={ascii(list(options))}, run={os.environ.get('GITHUB_RUN_ID', 'local')}, "
          f"attempt={os.environ.get('GITHUB_RUN_ATTEMPT', 'local')}, "
          f"job={os.environ.get('GITHUB_JOB', 'local')}, phase={PHASE['current']}, "
          f"timeout=600s", flush=True)
    stopped = threading.Event()

    def log_wait():
        while not stopped.wait(30):
            print(f"Installer E2E still running: {script.name}, case={home.name}, "
                  f"elapsed={time.monotonic() - started:.1f}s, phase={PHASE['current']}",
                  flush=True)

    def log_tail():
        if stream_output:
            return
        for label, output in (("stdout", stdout_file), ("stderr", stderr_file)):
            output.seek(0)
            tail = output.read()[-4096:]
            if tail:
                print(f"Installer E2E {label} tail: {tail.decode('utf-8', errors='replace')}",
                      flush=True)

    reporter = threading.Thread(target=log_wait, daemon=True)
    with tempfile.TemporaryFile() as stdout_file, tempfile.TemporaryFile() as stderr_file:
        reporter.start()
        process = None
        job = None
        child_exit_at_interrupt = "not-started"
        try:
            if sys.platform == "win32":
                job = WindowsInstallerJob()
            process = (popen_factory or subprocess.Popen)(command, cwd=home, env=environment, stdin=stdin,
                                       stdout=None if stream_output else stdout_file,
                                       stderr=None if stream_output else stderr_file, **spawn)
            if job is not None:
                if isinstance(process, subprocess.Popen):
                    try:
                        job.attach_and_resume(process)
                    except BaseException:
                        process.kill()
                        process.wait(timeout=30)
                        raise
                else:
                    # Synthetic test processes do not have a Windows process handle.
                    job.close()
                    job = None
            try:
                print(f"Installer E2E process started: {script.name}, case={home.name}, "
                      f"pid={process.pid}", flush=True)
                try:
                    process.communicate(input=input_data, timeout=600)
                except subprocess.TimeoutExpired:
                    child_exit_at_interrupt = process.poll()
                    print(f"Installer E2E timed out: {script.name}, case={home.name}, "
                          f"pid={process.pid}, elapsed={time.monotonic() - started:.1f}s, "
                          f"phase={PHASE['current']}", flush=True)
                    if not terminate_process_tree(process, job=job):
                        raise RuntimeError(f"installer process tree cleanup failed after timeout: pid={process.pid}")
                    raise
                except KeyboardInterrupt:
                    child_exit_at_interrupt = process.poll()
                    print(f"Installer E2E cancelled: {script.name}, case={home.name}, "
                          f"pid={process.pid}, elapsed={time.monotonic() - started:.1f}s, "
                          f"phase={PHASE['current']}, "
                          f"child_exit_at_cancel={child_exit_at_interrupt}", flush=True)
                    if not terminate_process_tree(process, job=job):
                        print(f"Installer E2E cleanup incomplete after cancellation: pid={process.pid}",
                              flush=True)
                    raise
                except BaseException:
                    child_exit_at_interrupt = process.poll()
                    raise
            finally:
                if process.poll() is None and not terminate_process_tree(process, job=job):
                    print(f"Installer E2E process tree may remain alive: pid={process.pid}", flush=True)
        except BaseException as error:
            print(f"Installer E2E interrupted: {script.name}, case={home.name}, "
                  f"elapsed={time.monotonic() - started:.1f}s, reason={type(error).__name__}, "
                  f"pid={process.pid if process else 'not-started'}, "
                  f"phase={PHASE['current']}, "
                  f"child_exit_at_interrupt={child_exit_at_interrupt}", flush=True)
            log_tail()
            raise
        finally:
            stopped.set()
            reporter.join()
            if job is not None:
                job.close()
        if stream_output:
            stdout = stderr = None
        else:
            stdout_file.seek(0)
            stderr_file.seek(0)
            stdout = stdout_file.read()
            stderr = stderr_file.read()
    print(f"Installer E2E finished: {script.name}, case={home.name}, "
          f"elapsed={time.monotonic() - started:.3f}s, pid={process.pid}, "
          f"exit={process.returncode}, phase={PHASE['current']}", flush=True)
    if process.returncode == 0 and sys.platform == "win32":
        if powershell_batch:
            diagnostics = f"[PASS] Windows PowerShell 5.1 direct Batch entry ({host})"
            if diagnostics.encode("ascii") not in stdout:
                raise AssertionError(f"PowerShell direct Batch evidence missing for {host}: {stdout!r}, {stderr!r}")
            if host == "codex":
                probe = "[PASS] Windows PowerShell 5.1 exit 37 diagnostics and success control"
                if probe.encode("ascii") not in stdout:
                    raise AssertionError(f"PowerShell failure probe evidence missing: {stdout!r}, {stderr!r}")
                print(probe, flush=True)
            print(diagnostics, flush=True)
        base_dir = Path(home, options[options.index("--base-dir") + 1]).resolve() if "--base-dir" in options else home
        layout = HostLayout(home, host, "windows-x64-msvc", base_dir=base_dir)
        register_windows_e2e_clis(layout.work, layout.skill)
    return process.returncode, stdout, stderr
