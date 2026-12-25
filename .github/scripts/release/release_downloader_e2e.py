"""Install an actual Release ZIP through the standalone downloader over loopback."""

import argparse
from contextlib import ExitStack
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from operation_timing import collect_totals, operation
from installer_contract import contract_hashes
from release_package import DOWNLOADERS, HOSTS, PLATFORMS
from package_validation_results import DOWNLOADER_CLI_PHASE, DOWNLOADER_RECOVERY_PHASE, record_phase
from release_package_integrity import read_outer_checksums
from release_install_e2e.layout import HostLayout
from release_install_e2e.package import extract_checked, verify_download_identity
from release_install_e2e.verification import (
    assert_cli_help, assert_installation, assert_installed_resolution, assert_rendered_global, expected_zip_skills,
)
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests/release/common"))
from downloader_server import build_test_downloaders, start_server


def exercise_public_crash(interrupt, restart, layout, info, expected_skills, response_language):
    """Restart an interrupted Package installation through the public downloader."""
    before = layout.snapshot()
    interrupted = interrupt(INSTALLER_TEST_CRASH="verify")
    if interrupted.returncode != 97 or not layout.transaction.is_dir():
        raise AssertionError(f"Package entry did not leave a transaction at the verify interruption: {interrupted!r}")
    restarted = restart()
    if restarted.returncode:
        raise AssertionError(f"public entry recovery failed: {restarted.stdout!r}, {restarted.stderr!r}")
    after = layout.observe()
    assert_installation(layout, info, expected_skills, global_instructions=True, response_language=response_language,
                        observation=after)
    if after.entries != before:
        raise AssertionError("public entry recovery did not restore the installed resources")
    assert_cli_help(layout.work)


def exercise_downloader(root, archive, checksums, platform, info, entry, global_template, evidence, source_contract):
    expected_skills = expected_zip_skills(archive, source_contract)
    with ExitStack() as cleanup:
        home = root / "home"
        scratch = root / "scratch"
        home.mkdir()
        scratch.mkdir()
        base_dir = root / "中文 path & symbols"
        global_dir = root / "全域 path & symbols"
        checksum_url = f"/{info['tag']}/SHA256SUMS.txt"
        archive_url = f"/{info['tag']}/{archive.name}"
        server = start_server(root, archive.name, cleanup.callback,
                              assets={checksum_url: checksums, archive_url: archive})
        environment = os.environ.copy()
        environment.update({
            "HOME": str(home), "USERPROFILE": str(home),
            "TMPDIR": str(scratch), "TEMP": str(scratch), "TMP": str(scratch),
            "AGENT_WORK_KIT_RELEASE_TEST_MODE": "1",
            "AGENT_WORK_KIT_RELEASE_TEST_BASE_URL": f"http://127.0.0.1:{server.server_port}",
        })
        if platform == "windows-x64-msvc":
            command = ["cmd.exe", "/D", "/C", str(entry)]
        else:
            command = ["/bin/bash", str(entry)]
        response_language = "English (US)"
        command += ["--response-language", response_language, "--host", info["host"], "--non-interactive", "--global-instructions", "yes", "--base-dir", str(base_dir),
                    "--instructions-dir", str(global_dir)]
        entry_command = command[:4] if platform == "windows-x64-msvc" else command[:2]
        def invoke_download():
            request_start = len(server.request_log)
            result = subprocess.run(command, cwd=home, env=environment,
                                    stdin=subprocess.DEVNULL, capture_output=True, timeout=180)
            received = server.request_log[request_start:]
            expected = [("GET", url, 200) for url in (checksum_url, archive_url)]
            if received != expected:
                raise AssertionError(f"Unexpected Downloader requests: {received!r}; expected {expected!r}; {result!r}")
            if list(scratch.glob("agent-work-kit-release*")):
                raise AssertionError("Downloader retained temporary files")
            return result

        with record_phase(evidence, f"downloader-{info['host']}") as phase:
            help_result = subprocess.run(entry_command + ["--help"], cwd=home, env=environment,
                                         stdin=subprocess.DEVNULL, capture_output=True, timeout=30)
            if help_result.returncode or server.request_log or list(scratch.glob("agent-work-kit-release*")):
                raise AssertionError(f"Downloader help did not exit cleanly without temporary files: {help_result!r}")
            with operation(platform, info["host"], "download-verify-and-install"):
                result = invoke_download()
                if result.returncode:
                    raise AssertionError(f"Downloader failed: {result.returncode}, {result.stdout!r}, {result.stderr!r}")
            layout = HostLayout(home, info["host"], platform, base_dir=base_dir)
            layout.global_dir = global_dir
            layout.global_file = global_dir / layout.global_file.name
            entries = assert_installation(layout, info, expected_skills, global_instructions=True,
                                          response_language=response_language)
            assert_cli_help(layout.work)
            assert_installed_resolution(entries, home)
            assert_rendered_global(global_template, layout.global_file.read_bytes(), response_language)
            phase["exit_code"] = 0

        if info["host"] == "codex":
            package = root / "package"
            suffix = ".bat" if platform == "windows-x64-msvc" else ".command"
            package_entry = package / f"install-agent-work-kit-from-package{suffix}"
            package_command = [*entry_command[:-1], str(package_entry), *command[len(entry_command):]]

            def invoke_package(*options, **extra):
                return subprocess.run([*package_command, *options], cwd=home, env={**environment, **extra},
                                      stdin=subprocess.DEVNULL, capture_output=True, timeout=180)

            with record_phase(evidence, DOWNLOADER_CLI_PHASE) as phase:
                request_count = len(server.request_log)
                short_help = subprocess.run(entry_command + ["-h"], cwd=home, env=environment,
                                            stdin=subprocess.DEVNULL, capture_output=True, timeout=30)
                if (short_help.returncode or short_help.stdout != help_result.stdout
                        or len(server.request_log) != request_count or list(scratch.glob("agent-work-kit-release*"))):
                    raise AssertionError("Downloader short help did not match zero-download help")
                extract_checked(archive, package)
                before = layout.snapshot()
                check = invoke_package("--dry-run")
                if check.returncode or b"Dry run:" not in check.stdout:
                    raise AssertionError(f"Package omitted its dry-run summary: {check!r}")
                if layout.snapshot() != before:
                    raise AssertionError("Package CLI probes changed an installation target")
                phase["exit_code"] = 0

            with record_phase(evidence, DOWNLOADER_RECOVERY_PHASE) as phase:
                with operation(platform, info["host"], "public-downloader-recovery"):
                    exercise_public_crash(invoke_package, invoke_download, layout, info, expected_skills, response_language)
                phase["exit_code"] = 0
            print(f"Public Downloader interruption recovery passed: {platform}", flush=True)
    print(f"Actual ZIP Downloader E2E passed: {platform}, {info['host']}, {info['tag']}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for host in HOSTS:
        parser.add_argument(f"--{host}-zip", required=True, type=Path)
    parser.add_argument("--checksums", required=True, type=Path)
    parser.add_argument("--evidence", required=True, type=Path)
    parser.add_argument("--platform", required=True, choices=PLATFORMS)
    args = parser.parse_args()
    if sys.platform != {"macos-arm64": "darwin", "windows-x64-msvc": "win32"}[args.platform]:
        parser.error(f"{args.platform} runner required")
    repository = Path(__file__).resolve().parents[3]
    with tempfile.TemporaryDirectory(prefix="agent-work-kit-downloader-e2e-") as directory:
        # The system temp directory can have a symlink ancestor on macOS.
        # Pass physical fixture paths so installer target protection still applies.
        root = Path(directory).resolve(strict=True)
        downloaders = build_test_downloaders(repository, root / "downloaders")
        name = Path(DOWNLOADERS[args.platform]).name
        entry = next(path for path in downloaders if path.name == name)
        checksum_entries = read_outer_checksums(args.checksums)
        global_template = (repository / "instructions/global-instructions.md").read_bytes()
        source_contract = contract_hashes(repository)
        for host, archive in zip(HOSTS, (args.codex_zip, args.claude_zip)):
            info = verify_download_identity(archive, checksum_entries, args.platform)
            if info["host"] != host:
                raise AssertionError(f"expected {host} release ZIP, found {info['host']!r}")
            host_root = root / host
            host_root.mkdir()
            with collect_totals(args.platform, host):
                exercise_downloader(host_root, archive, args.checksums, args.platform, info, entry, global_template,
                                    args.evidence, source_contract)
    return 0


if __name__ == "__main__":
    sys.exit(main())
