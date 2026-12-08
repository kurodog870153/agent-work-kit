"""First-install rollback and update interruption recovery."""

import os

from ..layout import HostLayout
from ..verification import assert_failed, assert_installation, assert_success


def verify_first_install_rollback(script, root, host, platform, common, run_installer):
    entry_home = root / "entry failure"
    entry_home.mkdir()
    entry_layout = HostLayout(entry_home, host, platform)
    assert_failed(run_installer(script, entry_home, common, extra_env={"INSTALLER_TEST_FAILURE": "apply-host-work"}))
    if entry_layout.install.exists() or os.path.lexists(entry_layout.discovery / "work"):
        raise AssertionError("failed install retained managed data or Host entries")


def verify_update_recovery(script, layout, info, common, run_installer):
    before = layout.snapshot()
    for point in ("verify", "commit"):
        result = run_installer(script, layout.home, common, extra_env={"INSTALLER_TEST_FAILURE": point})
        assert_failed(result)
        if f"injected failure at {point}".encode() not in result[1] + result[2]:
            raise AssertionError(f"update did not reach failure injection at {point}: {result!r}")
        if layout.snapshot() != before or any(layout.install.glob(".agent-work-kit-txn*")):
            raise AssertionError(f"failure at {point} did not restore the previous installation")
    assert_failed(run_installer(script, layout.home, common, extra_env={"INSTALLER_TEST_CRASH": "verify"}), 97)
    if not (layout.install / ".agent-work-kit-txn").is_dir():
        raise AssertionError("verify interruption did not retain the transaction for recovery")
    assert_success(run_installer(script, layout.home, common))
    assert_installation(layout, info, global_instructions=False)
    if layout.snapshot() != before:
        raise AssertionError("recovering an interrupted installation changed the resources")
