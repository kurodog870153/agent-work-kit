"""Verify macOS isolation and register concrete Windows binaries."""

import json
import os
import socket
import subprocess
import sys
import tempfile
from pathlib import Path


def assert_macos_network_sandbox():
    try:
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
    except OSError:
        return
    raise AssertionError("macOS network sandbox allowed a direct socket")


def register_windows_e2e_clis(*programs):
    """Add firewall restrictions for extracted/installed CLI paths before use.

    The parent Windows PowerShell job owns the firewall rule lifecycle. This
    helper only registers concrete executables created in the E2E fixture.
    """
    rule = os.environ.get("AGENT_WORK_KIT_E2E_RULE_PREFIX")
    if not rule:
        return
    if sys.platform != "win32":
        raise AssertionError("scoped Windows firewall registration on a non-Windows runner")
    binaries = sorted({str(path.resolve()) for path in programs if path.is_file()})
    if not binaries:
        return
    register = Path(__file__).resolve().parents[1] / "windows" / "register_programs.ps1"
    with tempfile.TemporaryDirectory(prefix="e2e-firewall-") as directory:
        paths_file = Path(directory) / "programs.json"
        paths_file.write_text(json.dumps(binaries), encoding="utf-8")
        result = subprocess.run(
            ["powershell.exe", "-NoProfile", "-NonInteractive", "-File", str(register),
             "-Rule", rule, "-PathsFile", str(paths_file)],
            capture_output=True, text=True, timeout=60,
        )
        if result.returncode != 0:
            raise AssertionError(
                f"cannot isolate E2E CLI binaries {binaries!r}: {result.stdout} {result.stderr}"
            )
