"""Offline source build and installation with producer inputs preserved."""

import os
import sys
from pathlib import Path

from rust_toolchain import rust_toolchain

from ..layout import HostLayout
from ..verification import assert_cli_help, assert_installation, assert_installed_resolution, assert_success, expected_skill_tree


def verify_source_install(source, root, host, platform, info, common, run_installer):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2].parent / "ci"))
    from cli_validation_steps import consume_binaries

    source_home = root / "source install"
    source_home.mkdir()
    source_layout = HostLayout(source_home, host, platform)
    target = "x86_64-pc-windows-msvc" if platform == "windows-x64-msvc" else "aarch64-apple-darwin"
    source_environment = {
        "PATH": os.environ["PATH"],
        "RUSTUP_TOOLCHAIN": rust_toolchain(target),
        "RUSTUP_AUTO_INSTALL": "0",
        "CARGO_NET_OFFLINE": "true",
        "RUSTUP_HOME": os.environ.get("RUSTUP_HOME", str(Path.home() / ".rustup")),
        "CARGO_HOME": os.environ.get("CARGO_HOME", str(Path.home() / ".cargo")),
    }
    expected_skills = expected_skill_tree(source.parents[2] / "skills")
    language = "Français (CA)"
    assert_success(run_installer(source, source_home, [*common, "--response-language", language],
                                 extra_env=source_environment, stream_output=True))
    official = Path(os.environ["VALIDATED_BINARY_IDENTITY"]).parent
    consume_binaries(official, platform, os.environ["GITHUB_SHA"], os.environ["GITHUB_RUN_ID"],
                     os.environ["BINARY_PRODUCER_ATTEMPT"])

    entries = assert_installation(source_layout, info, expected_skills, global_instructions=False, response_language=language)
    assert_cli_help(source_layout.work)
    assert_installed_resolution(entries, source_layout.home)
