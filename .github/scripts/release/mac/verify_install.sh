#!/usr/bin/env bash
set -euo pipefail

version=$(cat VERSION)
release_scripts="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
echo "Verifying both macOS release installations"
sandbox-exec -p '(version 1)(allow default)(deny network*)' \
  /usr/bin/env PYTHONPATH="$release_scripts" python3 -B -m release_install_e2e \
  --codex-zip "dist/agent-work-kit-v${version}-codex-macos-arm64.zip" \
  --claude-zip "dist/agent-work-kit-v${version}-claude-macos-arm64.zip" \
  --installed-host-evidence dist/installed-host-simulation \
  --checksums dist/SHA256SUMS.txt --platform macos-arm64
