#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../../../../.." && pwd -P)"
source "$repo_root/os-scripts/mac/installer/cli/parse-options.sh"

fail() { printf '[FAIL] %s\n' "$1" >&2; exit 1; }
[[ "$(installer_cli_catalog_path)" == "$repo_root/os-scripts/mac/installer/cli/../../../common/installer/options.tsv" ]] || fail 'shared option catalog path'
[[ "$(awk -F '\t' '$1 == "skill" { print; exit }' "$(installer_cli_catalog_path)")" == '' ]] || fail 'option-only catalog'
expect_invalid() {
    local expected="$1" status=0 diagnostic
    shift
    diagnostic="$(installer_cli_parse "$@" </dev/null 2>&1)" || status=$?
    if [[ "$status" != 2 || "$diagnostic" != "Error: $expected. Use --help for usage." ]]; then
        fail "Installer CLI parser: $*; expected rejection ($expected), exit 2; actual exit $status; output: $diagnostic"
    fi
    installer_cli_parse --help </dev/null || fail "CLI control after $*"
    [[ "$installer_cli_action" == help ]] || fail "CLI control after $*"
}

installer_cli_parse --help </dev/null
[[ "$installer_cli_action" == help ]] || fail 'help action'
installer_cli_parse -h </dev/null
[[ "$installer_cli_action" == help ]] || fail 'short help action'
installer_cli_parse --host claude --global-instructions yes --base-dir '目錄 有空白 !&' --instructions-dir '全域 有空白 !&' --non-interactive --dry-run --verbose </dev/null
[[ "$installer_cli_base_dir" == '目錄 有空白 !&' && "$installer_cli_instructions_dir" == '全域 有空白 !&' ]] || fail 'path boundary'
[[ "$installer_cli_non_interactive" == 1 && "$installer_cli_dry_run" == 1 && "$installer_cli_verbose" == 1 ]] || fail 'boolean options'
[[ "$installer_cli_host" == claude && "$installer_cli_global_instructions" == yes ]] || fail 'Host and global override'
installer_cli_parse --host codex --global-instructions no </dev/null
[[ "$installer_cli_global_instructions" == no ]] || fail 'global override'

expect_invalid 'duplicate option --help' --help -h
expect_invalid 'missing value for --instructions-dir' --instructions-dir --dry-run
expect_invalid 'missing value for --base-dir' --base-dir
expect_invalid 'missing value for --base-dir' --base-dir ''
expect_invalid 'duplicate option --base-dir' --base-dir a --base-dir b
expect_invalid 'unknown option --install-dir' --install-dir legacy
expect_invalid 'unknown option --skills-dir' --skills-dir legacy
expect_invalid 'unknown option --global-agent' --global-agent --no-global-agent
expect_invalid 'duplicate option --global-instructions' --global-instructions yes --global-instructions no
expect_invalid 'missing value for --instructions-dir' --instructions-dir
expect_invalid 'invalid Host' --host other
expect_invalid 'invalid Global Instructions choice' --host codex --global-instructions maybe
expect_invalid 'conflicting Global Instructions options' --host codex --global-instructions no --instructions-dir /tmp/global
expect_invalid 'missing --host' --non-interactive
expect_invalid 'unknown option --unknown' --unknown
expect_invalid 'unknown option --yes' --yes
expect_invalid 'unknown option --HELP' --HELP
expect_invalid 'duplicate option --verbose' --verbose --verbose

expect_invalid 'conflicting actions' --help --dry-run
language='"繁體中文 (TW) \ ?&"'
installer_cli_parse --response-language "$language" </dev/null
[[ "$installer_cli_response_language" == "$language" ]] || fail 'response language token boundary'
installer_cli_usage | grep -Fq -- '--response-language <language>' || fail 'response language help'
expect_invalid 'missing value for --response-language' --response-language --dry-run
expect_invalid 'missing value for --response-language' --response-language ''
expect_invalid 'duplicate option --response-language' --response-language auto --response-language English
printf '[PASS] Installer CLI parser\n'
