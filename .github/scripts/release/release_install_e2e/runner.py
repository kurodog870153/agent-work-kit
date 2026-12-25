"""Coordinate release ZIP preparation and the native validation sequence."""

import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from installer_contract import contract_hashes, verify_contract_entries
from operation_timing import collect_totals, operation
from release_package_integrity import read_outer_checksums

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "ci"))
from package_validation_results import POWERSHELL_BATCH_PHASE, record_phase

from .host_evidence import run_installed_host_simulation
from .isolation import register_windows_e2e_clis
from .layout import HostLayout
from .package import extract_checked, verify_download_identity
from .process import run_installer_for_host, set_phase
from .scenarios.coexistence import exercise_coexistence
from .scenarios.configuration import (
    install_custom_base, select_global_instructions, verify_initial_response_language,
)
from .scenarios.installation import exercise_cli_entries, install_package
from .scenarios.recovery import verify_first_install_rollback, verify_update_rollback
from .scenarios.source_install import verify_source_install
from .verification import assert_package_skill_tree, expected_skill_tree


def exercise_package(package, root, platform, info, expected_skills, host_evidence, zip_path, default, custom, package_evidence=None):
    host = info["host"]
    if host not in ("codex", "claude"):
        raise AssertionError(f"unsupported release Host: {host!r}")

    def phase(name):
        set_phase(name)
        return operation(platform, host, name)

    def run_installer(script, home, options=(), answers=None, extra_env=None, stream_output=False, *, powershell_batch=False):
        return run_installer_for_host(script, home, options, answers, extra_env, stream_output,
                                      host=host, powershell_batch=powershell_batch)

    suffix = ".bat" if platform == "windows-x64-msvc" else ".command"
    script = package / f"install-agent-work-kit-from-package{suffix}"
    source = Path(__file__).resolve().parents[4] / "os-scripts" / (
        "windows" if suffix == ".bat" else "mac") / f"install-agent-work-kit-from-source{suffix}"
    if not script.is_file() or not source.is_file():
        raise AssertionError("a formal installer entry is missing")

    def simulate(*args):
        with operation(platform, host, "installed-host-simulation"):
            return run_installed_host_simulation(*args)

    shared_cases = host == "codex"
    if shared_cases:
        with phase("installer-cli-checks"):
            exercise_cli_entries(script, source, source.parents[2] / "os-scripts/common/installer/options.tsv", root, run_installer)

    common = ["--non-interactive", "--global-instructions", "no"]
    with phase("package-installation"):
        layout = install_package(script, root, host, platform, info, expected_skills, common, run_installer)

    if shared_cases:
        with ThreadPoolExecutor(max_workers=1) as executor:
            simulation = executor.submit(simulate, layout, host_evidence, zip_path, info, platform)

            with phase("first-interactive-response-language"):
                verify_initial_response_language(script, root, host, platform, info, expected_skills, run_installer)

            with phase("first-install-host-entry-rollback"):
                verify_first_install_rollback(script, root, host, platform, common, run_installer)

            # Wait before changing the installation that the simulation reads.
            with phase("wait-for-installed-host-simulation"):
                simulation.result()

        with phase("package-update-rollback"):
            verify_update_rollback(script, layout, common, run_installer)

        with phase("global-instructions-selection"):
            select_global_instructions(package, script, layout, info, expected_skills, run_installer)
    else:
        with phase("installed-host-simulation"):
            run_installed_host_simulation(layout, host_evidence, zip_path, info, platform)

    template = (package / "instructions/global-instructions.md").read_bytes()
    if suffix == ".bat" and package_evidence is not None:
        set_phase("custom-base")
        custom_phase = record_phase(package_evidence, f"{POWERSHELL_BATCH_PHASE}-{host}")
    else:
        custom_phase = phase("custom-base")
    with custom_phase as result:
        install_custom_base(script, default, custom, info, expected_skills, common, run_installer, shared_cases, template)
        if result is not None:
            result["exit_code"] = 0

    with phase("source-installation"):
        verify_source_install(source, root, host, platform, info, expected_skills, common, run_installer)


def run(args):
    repository = Path(__file__).resolve().parents[4]
    with collect_totals(args.platform, "installer-e2e"):
        run_installations(args, repository)
    print(f"Final ZIP E2E passed: {args.platform}")
    return 0


def run_installations(args, repository):
    with operation(args.platform, "shared", "create-e2e-fixture"):
        fixture = tempfile.TemporaryDirectory(prefix=".installer-test-release-e2e.", dir=repository)
    try:
        directory = fixture.name
        root = Path(directory)
        if root.resolve().parent != repository.resolve():
            raise AssertionError("Release E2E fixture path escaped the repository")
        packages, infos, skill_trees = {}, {}, {}
        with operation(args.platform, "shared", "repository-skill-tree"):
            source_skills = expected_skill_tree(repository / "skills")
            source_contract = contract_hashes(repository)
        with operation(args.platform, "shared", "read-outer-checksums"):
            checksums = read_outer_checksums(args.checksums)

        def prepare_package(host, archive):
            with operation(args.platform, host, "verify-outer-checksum-and-zip-identity"):
                info = verify_download_identity(archive, checksums, args.platform)
                if info["host"] != host:
                    raise AssertionError(f"expected {host} release ZIP, found {info['host']!r}")
            package = root / f"package-{host}"
            package.mkdir()
            with operation(args.platform, host, "extract-and-verify-zip-tree"):
                extracted = extract_checked(archive, package)
                verify_contract_entries(extracted, source_contract)
            with operation(args.platform, host, "verify-package-skill-tree"):
                skills = assert_package_skill_tree(source_skills, package / "skills", extracted)
            return package, info, skills

        archives = {"codex": args.codex_zip, "claude": args.claude_zip}
        with ThreadPoolExecutor(max_workers=2) as executor:
            preparations = {host: executor.submit(prepare_package, host, archive) for host, archive in archives.items()}
            for host, preparation in preparations.items():
                packages[host], infos[host], skill_trees[host] = preparation.result()
        for package in packages.values():
            register_windows_e2e_clis(package / "bin/work.exe", package / "bin/skill.exe")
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
                             args.installed_host_evidence, archives[host], *layouts[host],
                             package_evidence=args.package_evidence)
            if [layout.snapshot() for layout in layouts[other]] != other_before:
                raise AssertionError(f"installing {host} changed {other}'s default or custom installation")
        with operation(args.platform, "shared", "coexistence"):
            exercise_coexistence(packages, infos, skill_trees, layouts, args.platform)
    finally:
        with operation(args.platform, "shared", "cleanup-e2e-fixture"):
            fixture.cleanup()
