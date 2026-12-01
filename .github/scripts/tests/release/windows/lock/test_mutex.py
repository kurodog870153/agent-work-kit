"""Check user lock identity, contention, normal and abnormal release."""
import csv
import ctypes
from ctypes import wintypes
from pathlib import Path
import subprocess
import tempfile
import time
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[6]
CASE = Path(__file__).with_suffix(".ps1")


def command(mode, *args):
    return ["powershell.exe", "-NoProfile", "-NonInteractive", "-File",
            str(CASE), "-Mode", mode, *map(str, args)]


def fail(case, expected, actual, diagnostics=""):
    raise AssertionError(f"[FAIL] User installation lock: case={case}, "
                         f"expected {expected}, actual {actual}; {diagnostics}")


def run_case(mode, *args, capture=False):
    try:
        result = subprocess.run(command(mode, *args), cwd=ROOT, stdin=subprocess.DEVNULL,
                                capture_output=True, timeout=60)
    except subprocess.TimeoutExpired as error:
        fail(mode, "exit 0 within 60s", f"timeout after {error.timeout}s",
             f"stdout={error.stdout!r}, stderr={error.stderr!r}")
    except OSError as error:
        fail(mode, "command starts and exits 0", f"launch failure: {error!r}")
    if result.returncode != 0:
        fail(mode, "exit 0", f"exit {result.returncode}",
             f"stdout={result.stdout!r}, stderr={result.stderr!r}")
    if not capture:
        if result.stdout:
            print(result.stdout.decode(errors="replace"), end="", flush=True)
        if result.stderr:
            print(result.stderr.decode(errors="replace"), end="", flush=True)
    return result.stdout


def check_contention(kernel, mutex, directory):
    # Keep the named object alive so forced termination exercises recovery of
    # an abandoned mutex in the same abnormal-exit case.
    observer = kernel.CreateMutexW(None, False, mutex)
    if not observer:
        fail("observer creation", "valid mutex handle", repr(ctypes.WinError(ctypes.get_last_error())))
    try:
        marker = directory / "ready"
        log_path = directory / "holder.log"
        with log_path.open("wb") as log:
            holder = subprocess.Popen(command("hold", "-Marker", marker),
                                      cwd=ROOT, stdin=subprocess.DEVNULL, stdout=log,
                                      stderr=subprocess.STDOUT)
        try:
            deadline = time.monotonic() + 45
            while not marker.is_file():
                if holder.poll() is not None:
                    fail("holder readiness", "running process", f"exit {holder.returncode}")
                if time.monotonic() >= deadline:
                    fail("holder readiness", "ready marker within 45s", "timeout")
                time.sleep(0.1)
            if holder.poll() is not None:
                fail("before contention", "running process", f"exit {holder.returncode}")
            run_case("contend")
            if holder.poll() is not None:
                fail("before abandonment", "running process", f"exit {holder.returncode}")
            holder.kill()
            if holder.wait(timeout=10) == 0:
                fail("abnormal holder exit", "nonzero exit", "exit 0")
            run_case("recover")
        finally:
            if holder.poll() is None:
                holder.kill()
                holder.wait(timeout=10)
            print(log_path.read_text(encoding="utf-8", errors="replace"), flush=True)
    finally:
        if not kernel.CloseHandle(observer):
            fail("observer cleanup", "closed mutex handle", repr(ctypes.WinError(ctypes.get_last_error())))


def assert_sid(name, sid):
    expected = r"Global\AgentWorkKitInstall.User." + sid
    if name != expected:
        fail("user identity", expected, name)


def expect_failure(action, *fragments):
    try:
        action()
    except AssertionError as error:
        if all(fragment in str(error) for fragment in fragments):
            return
        fail("diagnostic regression", repr(fragments), str(error))
    fail("diagnostic regression", "failure", "success")


def check_failure_diagnostics():
    with patch("subprocess.run", return_value=subprocess.CompletedProcess(
            [], 37, b"injected stdout", b"injected stderr")):
        expect_failure(lambda: run_case("probe"), "case=probe", "expected exit 0",
                       "actual exit 37", "injected stdout", "injected stderr")
    with patch("subprocess.run", side_effect=subprocess.TimeoutExpired(
            "probe", 60, output=b"partial stdout", stderr=b"partial stderr")):
        expect_failure(lambda: run_case("probe"), "case=probe", "timeout after 60s",
                       "partial stdout", "partial stderr")
    with patch("subprocess.run", side_effect=FileNotFoundError("missing probe")):
        expect_failure(lambda: run_case("probe"), "case=probe", "launch failure", "missing probe")
    expect_failure(lambda: assert_sid("wrong mutex", "test-sid"),
                   "case=user identity", "test-sid", "wrong mutex")


def main():
    check_failure_diagnostics()
    run_case("normal")
    run_case("normal")
    sid = next(csv.reader(subprocess.check_output(
        ["whoami.exe", "/user", "/fo", "csv", "/nh"], text=True).strip().splitlines()))[1]
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateMutexW.argtypes = [ctypes.c_void_p, wintypes.BOOL, wintypes.LPCWSTR]
    kernel.CreateMutexW.restype = wintypes.HANDLE
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel.CloseHandle.restype = wintypes.BOOL
    with tempfile.TemporaryDirectory(prefix=".installer-test-lock.", dir=ROOT) as scratch:
        directory = Path(scratch)
        name = run_case("user-name", capture=True).decode().splitlines()[-1].strip()
        assert_sid(name, sid)
        check_contention(kernel, name, directory)
    print("[PASS] User installation lock", flush=True)


if __name__ == "__main__":
    try:
        main()
    except Exception as error:
        if "[FAIL] User installation lock:" not in str(error):
            print(f"[FAIL] User installation lock: unexpected failure: {error!r}", flush=True)
        raise
