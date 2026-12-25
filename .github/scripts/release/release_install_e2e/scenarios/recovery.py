"""Package installation rollback checks."""

from ..layout import HostLayout
from ..verification import assert_failed


def verify_first_install_rollback(script, root, host, platform, common, run_installer):
    entry_home = root / "entry failure"
    entry_home.mkdir()
    entry_layout = HostLayout(entry_home, host, platform)
    before = entry_layout.snapshot()
    result = run_installer(script, entry_home, common, extra_env={"INSTALLER_TEST_FAILURE": "apply-host-work"})
    assert_failed(result, 1)
    if b"injected failure at apply-host-work" not in result[1] + result[2]:
        raise AssertionError(f"first installation did not reach Host entry failure injection: {result!r}")
    if entry_layout.snapshot() != before or entry_layout.has_pending_transaction():
        raise AssertionError("failed install retained managed data or Host entries")


def verify_update_rollback(script, layout, common, run_installer):
    before = layout.snapshot()
    stage = "commit"
    result = run_installer(script, layout.home, common, extra_env={"INSTALLER_TEST_FAILURE": stage})
    assert_failed(result, 1)
    if f"injected failure at {stage}".encode() not in result[1] + result[2]:
        raise AssertionError(f"update did not reach failure injection at {stage}: {result!r}")
    if layout.snapshot() != before or layout.has_pending_transaction():
        raise AssertionError(f"failure at {stage} did not restore the previous installation")
