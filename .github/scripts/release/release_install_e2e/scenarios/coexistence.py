"""Both native Hosts share one home while preserving independent state."""

from concurrent.futures import ThreadPoolExecutor

from ..layout import HostLayout
from ..process import run_installer_for_host, set_phase
from ..verification import assert_installation, assert_success


HOST_LANGUAGES = {"codex": "Français (CA)", "claude": "日本語"}


def exercise_coexistence(packages, infos, skill_trees, layouts, platform):
    """Retain user edits when updating the existing shared-base installations."""
    set_phase("dual Host coexistence")
    suffix = ".bat" if platform == "windows-x64-msvc" else ".command"
    scripts = {host: package / f"install-agent-work-kit-from-package{suffix}" for host, package in packages.items()}
    with ThreadPoolExecutor(max_workers=2) as executor:
        for host, other in (("codex", "claude"), ("claude", "codex")):
            default, custom = layouts[host]
            options = ("--non-interactive", "--global-instructions", "yes", "--base-dir", str(custom.base_dir))
            retained = f"user-owned {host} instructions\n".encode()
            custom.global_file.write_bytes(retained)
            protected = (default, *layouts[other])
            before = list(executor.map(HostLayout.snapshot, protected))
            result = run_installer_for_host(scripts[host], custom.home, options, host=host)
            assert_success(result)
            if b"Global Instructions differ; leaving " not in result[1] + result[2]:
                raise AssertionError(f"missing message for retained {host} Global Instructions")
            assert_installation(custom, infos[host], skill_trees[host], global_instructions=False,
                                response_language=HOST_LANGUAGES[host], retained_global=retained)
            if list(executor.map(HostLayout.snapshot, protected)) != before:
                raise AssertionError(f"updating {host} affected another installation")
    print(f"Dual Host coexistence E2E passed: {platform}")
