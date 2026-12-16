"""Install an actual Release ZIP through the standalone downloader over loopback."""

import argparse
import functools
import http.server
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
from pathlib import Path

from release_install_e2e.layout import HostLayout
from release_install_e2e.package import verify_readme_download
from release_install_e2e.verification import assert_installation, assert_installed_resolution, assert_rendered_global
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tests/release/common"))
from downloader_server import build_test_downloaders


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def log_request(self, code="-", size="-"):
        self.server.requests.append((self.command, self.path, code))


def exercise_public_crash(invoke, layout, info, response_language):
    """An interrupted public install leaves a recoverable transaction; the next run restores service."""
    before = layout.snapshot()
    interrupted = invoke(INSTALLER_TEST_CRASH="verify")
    if interrupted.returncode != 97 or not (layout.install / ".agent-work-kit-txn").is_dir():
        raise AssertionError(f"public entry did not leave a transaction at the verify interruption: {interrupted!r}")
    restarted = invoke()
    if restarted.returncode:
        raise AssertionError(f"public entry recovery failed: {restarted.stdout!r}, {restarted.stderr!r}")
    after = layout.snapshot()
    assert_installation(layout, info, global_instructions=True, response_language=response_language)
    state = json.loads(layout.state.read_text(encoding="utf-8"))
    if after != before or state["status"] != "installed" or state["version"] != info["version"] or any(layout.install.glob(".agent-work-kit-txn*")):
        raise AssertionError("public entry recovery did not restore the installed resources")
    subprocess.run([str(layout.work), "--help"], check=True, capture_output=True, timeout=30)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--zip", required=True, type=Path)
    parser.add_argument("--checksums", required=True, type=Path)
    parser.add_argument("--platform", required=True, choices=("macos-arm64", "windows-x64-msvc"))
    args = parser.parse_args()
    if args.platform == "macos-arm64" and sys.platform != "darwin":
        parser.error("macOS runner required")
    if args.platform == "windows-x64-msvc" and sys.platform != "win32":
        parser.error("Windows runner required")
    info = verify_readme_download(args.zip, args.checksums, args.platform)
    with tempfile.TemporaryDirectory(prefix="agent-work-kit-downloader-e2e-") as directory:
        root = Path(directory).resolve()
        assets = root / info["tag"]
        assets.mkdir()
        shutil.copyfile(args.zip, assets / args.zip.name)
        shutil.copyfile(args.checksums, assets / "SHA256SUMS.txt")
        home = root / "home"
        scratch = root / "scratch"
        home.mkdir()
        scratch.mkdir()
        base_dir = root / "中文 path & symbols"
        global_dir = root / "全域 path & symbols"
        handler = functools.partial(QuietHandler, directory=str(root))
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
        server.requests = []
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            environment = os.environ.copy()
            environment.update({
                "HOME": str(home), "USERPROFILE": str(home),
                "TMPDIR": str(scratch), "TEMP": str(scratch), "TMP": str(scratch),
                "AGENT_WORK_KIT_RELEASE_TEST_MODE": "1",
                "AGENT_WORK_KIT_RELEASE_TEST_BASE_URL": f"http://127.0.0.1:{server.server_port}",
            })
            repo = Path(__file__).resolve().parents[3]
            downloaders = {path.name: path for path in build_test_downloaders(repo, root / "downloaders")}
            if args.platform == "windows-x64-msvc":
                entry = downloaders["install-agent-work-kit-from-github-release.bat"]
                command = ["cmd.exe", "/D", "/C", str(entry)]
            else:
                entry = downloaders["install-agent-work-kit-from-github-release.command"]
                command = ["/bin/bash", str(entry)]
            response_language = "English (US)"
            command += ["--response-language", response_language, "--host", info["host"], "--non-interactive", "--global-instructions", "yes", "--base-dir", str(base_dir),
                        "--instructions-dir", str(global_dir)]
            entry_command = command[:4] if args.platform == "windows-x64-msvc" else command[:2]
            help_result = subprocess.run(entry_command + ["--help"], cwd=home, env=environment,
                                         stdin=subprocess.DEVNULL, capture_output=True, timeout=30)
            if help_result.returncode or server.requests or list(scratch.glob("agent-work-kit-release*")):
                raise AssertionError(f"Downloader help did not exit cleanly without temporary files: "
                                     f"{help_result.returncode}, {help_result.stdout!r}, {help_result.stderr!r}")
            short_help = subprocess.run(entry_command + ["-h"], cwd=home, env=environment,
                                        stdin=subprocess.DEVNULL, capture_output=True, timeout=30)
            if (short_help.returncode or short_help.stdout != help_result.stdout or server.requests
                    or list(scratch.glob("agent-work-kit-release*"))):
                raise AssertionError("Downloader short help did not match zero-download help")
            result = subprocess.run(command, cwd=home, env=environment, stdin=subprocess.DEVNULL,
                                    capture_output=True, timeout=180)
            if result.returncode:
                raise AssertionError(f"Downloader failed: {result.returncode}, {result.stdout!r}, {result.stderr!r}")
            layout = HostLayout(home, info["host"], args.platform, base_dir=base_dir)
            state_path = layout.state
            state = json.loads(state_path.read_text(encoding="utf-8"))
            if (state["host"] != info["host"] or state["version"] != info["version"] or
                    state["rust_workspace_version"] != info["rust_workspace_version"] or
                    Path(state["base_dir"]) != layout.base_dir or state["status"] != "installed" or
                    state["global_instructions_dir"] != str(global_dir)):
                raise AssertionError(f"Downloader installed the wrong state: {state!r}")
            layout.global_dir = global_dir
            layout.global_file = global_dir / ("AGENTS.md" if info["host"] == "codex" else "CLAUDE.md")
            entries = assert_installation(layout, info, global_instructions=True, response_language=response_language)
            assert_installed_resolution(entries, home)
            suffix = ".exe" if sys.platform == "win32" else ""
            cli_bin = layout.install / "bin"
            if {path.name for path in cli_bin.iterdir()} != {f"work{suffix}", f"skill{suffix}"}:
                raise AssertionError("Downloader installed the wrong CLI set")
            instruction_name = "AGENTS.md" if info["host"] == "codex" else "CLAUDE.md"
            repository = Path(__file__).resolve().parents[3]
            assert_rendered_global((repository / "instructions/global-instructions.md").read_bytes(),
                                   (global_dir / instruction_name).read_bytes(), response_language)
            before_state = state_path.read_bytes()
            before_agents = (global_dir / instruction_name).read_bytes()
            for options, expected in ((["--host", info["host"], "--non-interactive", "--dry-run",
                                      "--base-dir", str(base_dir), "--instructions-dir", str(global_dir)], 0),
                                      (["--host", info["host"], "--unknown"], 2),
                                      (["--host", info["host"], "--skills"], 2),
                                      (["--host", info["host"], "--skills-dir", "legacy"], 2),
                                      (["--host", info["host"], "--migrate"], 2),
                                      (["--host", info["host"], "--base-dir"], 2),
                                      (["--host", info["host"], "--install-dir", "legacy"], 2),
                                      (["--host", info["host"], "--global-instructions", "no", "--instructions-dir", str(global_dir)], 2),
                                      (["--host", info["host"], "--verbose", "--verbose"], 2)):
                check = subprocess.run(entry_command + options, cwd=home, env=environment,
                                       stdin=subprocess.DEVNULL, capture_output=True, timeout=180)
                if check.returncode != expected:
                    raise AssertionError(f"Downloader CLI status for {options!r}: {check.returncode}")
                if "--dry-run" in options and b"Dry run:" not in check.stdout:
                    raise AssertionError("Downloader omitted Package dry-run summary")
                if state_path.read_bytes() != before_state or (global_dir / instruction_name).read_bytes() != before_agents:
                    raise AssertionError(f"Downloader CLI probe changed an installation target: {options!r}")
            if list(scratch.glob("agent-work-kit-release*")):
                raise AssertionError("Downloader retained temporary files")
            def invoke_update(**extra):
                request_start = len(server.requests)
                result = subprocess.run(command, cwd=home, env={**environment, **extra},
                                        stdin=subprocess.DEVNULL, capture_output=True, timeout=180)
                received = set(server.requests[request_start:])
                expected = {("GET", f"/{info['tag']}/{name}", 200)
                            for name in ("SHA256SUMS.txt", args.zip.name)}
                if not expected <= received:
                    raise AssertionError(f"Downloader update did not fetch both release assets: {result!r}")
                return result

            exercise_public_crash(invoke_update, layout, info, response_language)
            print(f"Public Downloader interruption recovery passed: {args.platform}", flush=True)
            if list(scratch.glob("agent-work-kit-release*")):
                raise AssertionError("public crash recovery retained downloader scratch files")
        finally:
            server.shutdown()
            thread.join()
            server.server_close()
    print(f"Actual ZIP Downloader E2E passed: {args.platform}, {info['tag']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
