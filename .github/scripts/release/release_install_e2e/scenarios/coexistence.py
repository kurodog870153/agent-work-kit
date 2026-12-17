"""Both native Hosts share one home while preserving independent state."""

from ..layout import HostLayout
from ..process import run_installer_for_host, set_phase
from ..verification import assert_installation, assert_success


def exercise_coexistence(packages, infos, skill_trees, root, platform):
    """Both Hosts share one home; installing one never changes the other."""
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
        assert_installation(layouts[host], infos[host], skill_trees[host], global_instructions=True, response_language=language[host])
        if layouts[other].snapshot() != other_before:
            raise AssertionError(f"installing {host} changed {other}")
    for host, other in (("codex", "claude"), ("claude", "codex")):
        retained = f"user-owned {host} instructions\n".encode()
        layouts[host].global_file.write_bytes(retained)
        other_before = layouts[other].snapshot()
        result = run_installer_for_host(scripts[host], home, options, host=host)
        assert_success(result)
        if b"Global Instructions differ; leaving " not in result[1] + result[2]:
            raise AssertionError(f"missing message for retained {host} Global Instructions")
        assert_installation(layouts[host], infos[host], skill_trees[host], global_instructions=False,
                            response_language=language[host], retained_global=retained)
        if layouts[other].snapshot() != other_before:
            raise AssertionError(f"installing {host} changed {other}")
    print(f"Dual Host coexistence E2E passed: {platform}")
