"""Exercise the final extracted release ZIP on its intended native runner."""

import argparse
import sys
from pathlib import Path

from .isolation import assert_macos_network_sandbox
from .runner import run


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--codex-zip", required=True, type=Path)
    parser.add_argument("--claude-zip", required=True, type=Path)
    parser.add_argument("--checksums", required=True, type=Path)
    parser.add_argument("--platform", required=True, choices=("macos-arm64", "windows-x64-msvc"))
    parser.add_argument("--installed-host-evidence", required=True, type=Path,
                        help="save the Host simulation evidence produced against the installed CLIs")
    parser.add_argument("--package-evidence", type=Path)
    args = parser.parse_args()
    if args.platform == "windows-x64-msvc" and sys.platform != "win32":
        parser.error("Windows ZIP requires a Windows runner")
    if args.platform == "macos-arm64" and sys.platform != "darwin":
        parser.error("macOS ZIP requires a macOS runner")
    if args.platform == "macos-arm64":
        assert_macos_network_sandbox()
    return run(args)


if __name__ == "__main__":
    sys.exit(main())
