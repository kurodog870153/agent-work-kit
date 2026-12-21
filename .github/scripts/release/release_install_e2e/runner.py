"""Coordinate release ZIP preparation and the native validation sequence."""

import tempfile
import time
from pathlib import Path

from .host_evidence import run_installed_host_simulation
from .isolation import register_windows_e2e_clis
from .layout import HostLayout
from .package import extract_checked, verify_cli_entries, verify_readme_download
from .process import run_installer_for_host, set_phase
from .scenarios.coexistence import exercise_coexistence
from .scenarios.configuration import (
    install_custom_base, replace_managed_content, select_global_instructions, verify_initial_response_language,
)
from .scenarios.installation import exercise_cli_entries, install_package
from .scenarios.recovery import verify_first_install_rollback, verify_update_recovery
from .scenarios.source_install import verify_source_install
from .verification import assert_package_skill_tree


def exercise_package(package, root, platform, info, expected_skills, host_evidence, zip_path, default, custom):
    host = info["host"]
    if host not in ("codex", "claude"):
        raise AssertionError(f"unsupported release Host: {host!r}")
    started = time.monotonic()

    def log_phase(phase):
        set_phase(phase)
        print(f"Package E2E phase: host={host}, platform={platform}, phase={phase}, "
              f"elapsed={time.monotonic() - started:.1f}s", flush=True)

    def run_installer(script, home, options=(), answers=None, extra_env=None, stream_output=False):
        return run_installer_for_host(script, home, options, answers, extra_env, stream_output, host=host)

    suffix = ".bat" if platform == "windows-x64-msvc" else ".command"
    script = package / f"install-agent-work-kit-from-package{suffix}"
    source = Path(__file__).resolve().parents[4] / "os-scripts" / (
        "windows" if suffix == ".bat" else "mac") / f"install-agent-work-kit-from-source{suffix}"
    if not script.is_file() or not source.is_file():
        raise AssertionError("a formal installer entry is missing")

    shared_cases = host == "codex"
    if shared_cases:
        log_phase("installer CLI checks")
        exercise_cli_entries((script, source), root, run_installer)

    common = ["--non-interactive", "--global-instructions", "no"]
    log_phase("package installation")
    layout = install_package(script, root, host, platform, info, expected_skills, common, run_installer)

    log_phase("Host simulation on the installed CLIs")
    run_installed_host_simulation(layout, host_evidence, zip_path, info, platform)

    if shared_cases:
        log_phase("failure injection and interruption recovery")
        verify_update_recovery(script, layout, info, expected_skills, common, run_installer)

        log_phase("first interactive response language")
        verify_initial_response_language(script, root, host, platform, info, expected_skills, run_installer)

        log_phase("managed directory replacement")
        replace_managed_content(script, root, host, platform, info, expected_skills, common, run_installer)

        log_phase("first-install Host entry rollback")
        verify_first_install_rollback(script, root, host, platform, common, run_installer)

    log_phase("Global Instructions selection")
    select_global_instructions(package, script, layout, info, expected_skills, run_installer, shared_cases)

    log_phase("custom base directory")
    install_custom_base(script, default, custom, info, expected_skills, common, run_installer, shared_cases)

    log_phase("Source installation")
    verify_source_install(source, root, host, platform, info, common, run_installer)
    log_phase("done")


def run(args):
    repository = Path(__file__).resolve().parents[4]
    with tempfile.TemporaryDirectory(prefix=".installer-test-release-e2e.", dir=repository) as directory:
        root = Path(directory)
        if root.resolve().parent != repository.resolve():
            raise AssertionError("Release E2E fixture path escaped the repository")
        packages, infos, archives, skill_trees = {}, {}, {}, {}
        for host, archive in (("codex", args.codex_zip), ("claude", args.claude_zip)):
            info = verify_readme_download(archive, args.checksums, args.platform)
            if info["host"] != host:
                raise AssertionError(f"expected {host} release ZIP, found {info['host']!r}")
            package = root / f"package-{host}"
            package.mkdir()
            extract_checked(archive, package)
            register_windows_e2e_clis(package / "bin/work.exe", package / "bin/skill.exe")
            verify_cli_entries(package, args.platform)
            packages[host], infos[host], archives[host] = package, info, archive
            skill_trees[host] = assert_package_skill_tree(repository / "skills", package / "skills")
        shared_home = root / "custom installation"
        shared_home.mkdir()
        shared_base = root / "自訂 custom target"
        layouts = {host: (HostLayout(shared_home, host, args.platform),
                          HostLayout(shared_home, host, args.platform, base_dir=shared_base))
                   for host in packages}
        for host, other in (("codex", "claude"), ("claude", "codex")):
            host_root = root / host
            host_root.mkdir()
            other_before = [layout.snapshot() for layout in layouts[other]]
            exercise_package(packages[host], host_root, args.platform, infos[host], skill_trees[host],
                             args.installed_host_evidence, archives[host], *layouts[host])
            if [layout.snapshot() for layout in layouts[other]] != other_before:
                raise AssertionError(f"installing {host} changed {other}'s default or custom installation")
        exercise_coexistence(packages, infos, skill_trees, root, args.platform)
    print(f"Final ZIP E2E passed: {args.platform}")
    return 0
