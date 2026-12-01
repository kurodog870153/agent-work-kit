#!/usr/bin/env bash
set -euo pipefail
repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../../../../.." && pwd -P)"
scratch="$(mktemp -d "/private/tmp/agent-work-kit-test-lock.XXXXXXXX")"
holder=''
trap 'if [[ -n "$holder" ]]; then kill -9 "$holder" 2>/dev/null || true; wait "$holder" 2>/dev/null || true; fi; rm -rf -- "$scratch"' EXIT
fail() { printf '[FAIL] User installation lock: %s\n' "$*" >&2; exit 1; }
run_case() {
    local case_name="$1" status=0
    shift
    "$@" > "$scratch/command.log" 2>&1 || status=$?
    command_output="$(cat "$scratch/command.log")" || fail "$case_name: cannot read command diagnostics"
    if [[ "$status" != 0 ]]; then
        printf '%s\n' "$command_output" >&2
        fail "$case_name: expected exit 0, actual exit $status"
    fi
}
# Regression of the actual command wrapper: nonzero and both streams survive.
status=0
(run_case 'command failure regression' /bin/bash -c 'printf "injected command stdout\n"; printf "injected command stderr\n" >&2; exit 37') > "$scratch/command-regression.log" 2>&1 || status=$?
if [[ "$status" != 1 ]] ||
    ! grep -Fq '[FAIL] User installation lock: command failure regression: expected exit 0, actual exit 37' "$scratch/command-regression.log" ||
    ! grep -Fq 'injected command stdout' "$scratch/command-regression.log" ||
    ! grep -Fq 'injected command stderr' "$scratch/command-regression.log"; then
    cat "$scratch/command-regression.log" >&2
    fail "command failure regression did not propagate diagnostics (exit $status)"
fi
run_case 'scratch permissions' chmod 755 "$scratch"
run_case 'compile native lock' cc -std=c11 -Wall -Wextra -Werror -o "$scratch/work-install-lock" "$repo_root/os-scripts/mac/installer/lock/native-lock.c"
helper="$scratch/work-install-lock"
marker="$scratch/ready"

# Normal exit releases the lock, allowing the next installation.
run_case 'normal lock acquisition' "$helper" /usr/bin/true
run_case 'normal lock reacquisition' "$helper" /usr/bin/true
"$helper" /bin/bash -c 'printf ready > "$1"; exec sleep 120' bash "$marker" > "$scratch/holder.log" 2>&1 &
holder=$!
for ((attempt=1; attempt<=100; attempt++)); do
    [[ -f "$marker" ]] && break
    if ! kill -0 "$holder" 2>/dev/null; then
        status=0; wait "$holder" || status=$?; holder=''
        cat "$scratch/holder.log" >&2
        fail "holder readiness: expected running process, actual exit $status"
    fi
    sleep 0.1
done
if [[ ! -f "$marker" ]]; then
    cat "$scratch/holder.log" >&2
    fail 'holder readiness: expected ready marker, actual timeout'
fi
status=0
"$helper" /usr/bin/true >"$scratch/contend.log" 2>&1 || status=$?
if [[ "$status" != 1 ]] || ! grep -Fxq 'Error: another Work installation is running.' "$scratch/contend.log"; then
    printf '[FAIL] User installation lock: expected contention rejection, exit 1; actual exit %s\n' "$status" >&2
    cat "$scratch/contend.log" >&2
    exit 1
fi
run_case 'current UID' id -u
uid="$command_output"
run_case 'UID lock permissions' stat -f %Lp "/private/tmp/agent-work-kit-user-$uid.lock"
[[ "$command_output" == 600 ]] || fail "UID lock permissions: expected mode 600, actual $command_output"

# Lightweight check of a different real UID, not a second Installer E2E.
if [[ "${GITHUB_ACTIONS:-}" == true ]]; then
    run_case 'other UID identity' id -u nobody
    [[ "$uid" != "$command_output" ]] || fail "UID identity: expected different UID, actual $command_output"
    run_case 'other UID lock acquisition' sudo -n -u nobody "$helper" /usr/bin/true
fi
run_case 'holder before abnormal exit' kill -0 "$holder"
run_case 'terminate holder' kill -9 "$holder"
status=0
wait "$holder" 2>/dev/null || status=$?
holder=''
[[ "$status" == 137 ]] || fail "abnormal holder exit: expected exit 137, actual exit $status"
run_case 'lock recovery after abnormal exit' "$helper" /usr/bin/true
printf '[PASS] User installation lock\n'
