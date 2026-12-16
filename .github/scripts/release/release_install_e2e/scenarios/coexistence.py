"""Both native Hosts share one home while preserving independent state."""

from ..layout import HostLayout
from ..process import run_installer_for_host, set_phase
from ..verification import assert_failed, assert_installation, assert_success


def exercise_coexistence(packages, infos, root, platform):
    """Both Hosts share one home; installing or rejecting one never changes the other."""
    if set(packages) != {"codex", "claude"}:
        raise AssertionError("coexistence requires both Host packages")
    set_phase("dual Host coexistence")
    home = root / "dual Host coexistence"
    home.mkdir()
    suffix = ".bat" if platform == "windows-x64-msvc" else ".command"
    base_dir = root / "shared custom base"
    options = ("--non-interactive", "--global-instructions", "yes", "--base-dir", str(base_dir))
    scripts = {host: package / f"install-agent-work-kit-from-package{suffix}" for host, package in packages.items()}
    layouts = {host: HostLayout(home, host, platform, base_dir=base_dir) for host in packages}
    language = {"codex": "English (US)", "claude": "日本語"}
    for host, other, first_install in (("codex", "claude", True), ("claude", "codex", True), ("codex", "claude", False)):
        other_before = layouts[other].snapshot()
        selection = (*options, "--response-language", language[host]) if first_install else options
        assert_success(run_installer_for_host(scripts[host], home, selection, host=host))
        assert_installation(layouts[host], infos[host], global_instructions=True, response_language=language[host])
        if layouts[other].snapshot() != other_before:
            raise AssertionError(f"installing {host} changed {other}")
    for host, other in (("codex", "claude"), ("claude", "codex")):
        layouts[host].global_file.write_bytes(f"user-owned {host} instructions\n".encode())
        own_before, other_before = layouts[host].snapshot(), layouts[other].snapshot()
        assert_failed(run_installer_for_host(scripts[host], home, options, host=host))
        if layouts[host].snapshot() != own_before or layouts[other].snapshot() != other_before:
            raise AssertionError(f"rejected {host} update changed either Host")
    print(f"Dual Host coexistence E2E passed: {platform}")
