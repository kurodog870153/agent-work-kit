#!/usr/bin/env bash
set -euo pipefail
repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../../../../.." && pwd -P)"
source "$repo_root/os-scripts/mac/installer/state/state.sh"
source "$repo_root/os-scripts/mac/installer/global-instructions/policy.sh"
source "$repo_root/os-scripts/mac/installer/install/resources.sh"
scratch="$(mktemp -d "$repo_root/.installer-test-global.XXXXXX")"
trap 'rm -rf -- "$scratch"' EXIT
fail() { printf '[FAIL] Global Instructions policy: %s\n' "$*" >&2; exit 1; }
assert_action() { [[ "$installer_global_action" == "$1" ]] || fail "expected action $1; actual $installer_global_action"; }
expect_action() {
    local case_name="$1" expected="$2" status=0
    shift 2
    installer_global_action=unavailable
    installer_global_plan "$@" >"$scratch/policy.log" 2>&1 || status=$?
    if [[ "$status" != 0 || "$installer_global_action" != "$expected" ]]; then
        cat "$scratch/policy.log" >&2
        fail "$case_name: expected action $expected, exit 0; actual action $installer_global_action, exit $status"
    fi
}
source_file="$scratch/source.md"; target="$scratch/AGENTS.md"
printf 'new\n' > "$source_file"
source_sha="$(installer_sha256 "$source_file")" || fail 'source checksum'
expect_action 'disabled' skip "$source_sha" "$target" 0 1 ''
expect_action 'missing target' install "$source_sha" "$target" 1 1 ''
cp -- "$source_file" "$target"
expect_action 'identical target' unchanged "$source_sha" "$target" 1 1 ''
printf 'old\n' > "$target"
expect_action 'interactive conflict' confirm "$source_sha" "$target" 1 0 ''
previous="$(installer_sha256 "$target")" || fail 'previous target checksum: expected exit 0'
expect_action 'replace owned target' replace "$source_sha" "$target" 1 1 "$previous"
status=0
installer_global_plan "$source_sha" "$target" 1 1 '' >"$scratch/policy.log" 2>&1 || status=$?
diagnostic="$(cat "$scratch/policy.log")"
[[ "$status" == 1 && -z "$diagnostic" &&
   "$installer_global_source_sha" == "$source_sha" && "$installer_global_target_sha" == "$previous" &&
   "$source_sha" != "$previous" ]] || fail "noninteractive conflict: expected rejection after reading both files, exit 1; actual exit $status; output: $diagnostic"
assert_action skip
[[ "$(cat -- "$target")" == old ]] || fail 'target changed'
expect_action 'interactive control after rejection' confirm "$source_sha" "$target" 1 0 ''
# Exercise a real failure path with an injected planner status and output.
status=0
(
    installer_global_plan() {
        installer_global_action=skip
        printf 'injected planner stdout\n'
        printf 'injected planner stderr\n' >&2
        return 37
    }
    expect_action 'planner failure regression' install "$source_sha" "$target" 1 1 ''
) > "$scratch/policy-regression.log" 2>&1 || status=$?
if [[ "$status" != 1 ]] ||
    ! grep -Fq '[FAIL] Global Instructions policy: planner failure regression: expected action install, exit 0; actual action skip, exit 37' "$scratch/policy-regression.log" ||
    ! grep -Fq 'injected planner stdout' "$scratch/policy-regression.log" ||
    ! grep -Fq 'injected planner stderr' "$scratch/policy-regression.log"; then
    cat "$scratch/policy-regression.log" >&2
    fail "planner failure regression did not propagate diagnostics (exit $status)"
fi
expect_action 'control after injected failure' confirm "$source_sha" "$target" 1 0 ''
template="$repo_root/instructions/global-instructions.md"
language='quote" and \path ``` {{RESPONSE_LANGUAGE}}'
installer_render_global "$template" "$language" > "$scratch/rendered" || fail 'render language'
sed 's/^{{RESPONSE_LANGUAGE}}$/quote\\" and \\\\path \\`\\`\\` \\{\\{RESPONSE\\_LANGUAGE\\}\\}/' "$template" > "$scratch/expected"
cmp -s "$scratch/rendered" "$scratch/expected" || fail 'response language changed the template structure'
printf '[PASS] Global Instructions policy\n'
