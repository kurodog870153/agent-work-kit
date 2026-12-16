#!/usr/bin/env bash
# Installer core scenarios on a temporary target with native Work and Skill binaries from the preceding build.
set -uo pipefail
repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../../../../.." && pwd -P)"
core="$repo_root/os-scripts/mac/installer/install/install-core.sh"
scratch="$(mktemp -d "$repo_root/.installer-test-core.XXXXXX")"
cross_home=''
trap 'rm -rf -- "$scratch"; if [[ -n "$cross_home" ]]; then rm -rf -- "$cross_home"; fi' EXIT
fail() { printf '[FAIL] %s\n' "$1" >&2; if [[ -f "$scratch/out" ]]; then cat "$scratch/out" >&2; fi; exit 1; }
pass() { printf '[PASS] %s\n' "$1"; }
root="$scratch/package"; mkdir -p "$root/bin" "$root/instructions" "$scratch/home" "$scratch/shims"
cp -R -- "$repo_root/skills" "$root/skills"
cp -- "$repo_root/instructions/global-instructions.md" "$root/instructions/"
for name in work skill; do
    binary="$repo_root/cli/target/release/$name"
    [[ -f "$binary" && ! -L "$binary" && -x "$binary" ]] || fail "Native binary required: $binary"
    cp -- "$binary" "$root/bin/$name" || fail "Copy native binary: $name"
done
printf '{\n  "host": "codex",\n  "version": "2.5.0",\n  "rust_workspace_version": "3.0.0",\n  "target": "aarch64-apple-darwin"\n}\n' > "$root/release-info.json"
printf '#!/bin/sh\nexit 1\n' > "$scratch/shims/lsof"; chmod 755 "$scratch/shims/lsof"
cc -std=c11 -Wall -Wextra -Werror -o "$root/bin/work-install-lock" "$repo_root/os-scripts/mac/installer/lock/native-lock.c" || exit 1
source "$core"
export PATH="$scratch/shims:$PATH" HOME="$scratch/home"
base="$scratch/t"; install="$base/.agents/agent-work-kit"; skills="$install/skills"; globaldir="$scratch/g"
hostentries="$base/.agents/skills"
run() { installer_run package "$root" --host codex --non-interactive --base-dir "$base" "$@" >"$scratch/out" 2>&1; }
is_expected_rejection() {
    [[ "$1" == 1 ]] && grep -Fq -- "$2" "$3"
}
reject_install() {
    local name="$1" expected="$2" status=0
    shift 2
    run "$@" || status=$?
    if ! is_expected_rejection "$status" "$expected" "$scratch/out"; then
        fail "$name: expected rejection ($expected), actual exit code $status"
    fi
}
# Exercise the same rejection predicate used by the actual negative cases.
printf 'Error: expected test rejection\n' > "$scratch/rejection.log"
is_expected_rejection 1 'expected test rejection' "$scratch/rejection.log" || fail 'rejection regression: expected rejection not recognized'
for code in 0 2 77 97 126 127; do
    if is_expected_rejection "$code" 'expected test rejection' "$scratch/rejection.log"; then
        fail "rejection regression: accepted unrelated exit code $code"
    fi
done
printf 'Error: unrelated environment failure\n' > "$scratch/rejection.log"
if is_expected_rejection 1 'expected test rejection' "$scratch/rejection.log"; then
    fail 'rejection regression: accepted unrelated error'
fi
pass 'Expected rejection classification'

snapshot() (
    local base="$1" directory file
    cd -- "$base" || return $?
    # The custom base includes the install and Host entries.
    for directory in t home; do
        if [[ ! -d "$directory" || -L "$directory" || ! -r "$directory" || ! -x "$directory" ]]; then
            printf 'Snapshot required directory is missing or inaccessible: %s\n' "$directory" >&2
            return 1
        fi
    done
    for directory in g; do
        if [[ -e "$directory" || -L "$directory" ]]; then
            if [[ ! -d "$directory" || -L "$directory" || ! -r "$directory" || ! -x "$directory" ]]; then
                printf 'Snapshot optional directory is unsafe or inaccessible: %s\n' "$directory" >&2
                return 1
            fi
        fi
    done
    : > "$base/snapshot.hashes" || return $?
    for directory in t g; do
        [[ -d "$directory" ]] || continue
        find "$directory" -type f -print0 > "$base/snapshot.files" || return $?
        # Do not rely on find -exec's handling of a failed checksum command.
        while IFS= read -r -d '' file; do
            shasum -a 256 -- "$file" >> "$base/snapshot.hashes" || return $?
        done < "$base/snapshot.files" || return $?
    done
    LC_ALL=C sort "$base/snapshot.hashes" || return $?
)
capture_snapshot() {
    local case_name="$1" status=0
    snapshot_value="$(snapshot "$2")" || status=$?
    [[ "$status" == 0 ]] || fail "Snapshot $case_name: expected exit 0, actual exit code $status"
}
assert_snapshot() {
    local case_name="$1" expected="$2"
    capture_snapshot "$case_name" "$scratch"
    [[ "$snapshot_value" == "$expected" ]] || fail "Snapshot $case_name: managed content changed"
}
# Regression: exercise the same capture path, not just an exit-code predicate.
probe="$scratch/snapshot-probe"
mkdir -p "$probe/t" "$probe/home" || fail 'Snapshot regression: create fixture'
printf 'original\n' > "$probe/t/file with space" || fail 'Snapshot regression: write fixture'
capture_snapshot 'optional directories absent' "$probe"
probe_before="$snapshot_value"
[[ -n "$probe_before" ]] || fail 'Snapshot regression: existing content missing'
printf 'changed\n' > "$probe/t/file with space" || fail 'Snapshot regression: modify fixture'
capture_snapshot 'modified content' "$probe"
[[ "$snapshot_value" != "$probe_before" ]] || fail 'Snapshot regression: modification not detected'
# Fail in a later tree after the installation files have already been read.
mkdir -p "$probe/g" || fail 'Snapshot regression: create optional directory'
printf 'global\n' > "$probe/g/global" || fail 'Snapshot regression: write optional file'
for tool in find shasum sort; do
    status=0
    (
        case "$tool" in
            find) find() {
                if [[ "$1" == g ]]; then printf 'injected find failure\n' >&2; return 37; fi
                command find "$@"
            } ;;
            shasum) shasum() {
                if [[ "$4" == g/global ]]; then printf 'injected shasum failure\n' >&2; return 37; fi
                command shasum "$@"
            } ;;
            sort) sort() { printf 'injected sort failure\n' >&2; return 37; } ;;
        esac
        capture_snapshot "$tool regression" "$probe"
    ) > "$scratch/snapshot-regression.log" 2>&1 || status=$?
    if [[ "$status" != 1 ]] ||
        ! grep -Fq "[FAIL] Snapshot $tool regression: expected exit 0, actual exit code 37" "$scratch/snapshot-regression.log" ||
        ! grep -Fq "injected $tool failure" "$scratch/snapshot-regression.log"; then
        cat "$scratch/snapshot-regression.log" >&2
        fail "Snapshot regression: $tool failure not propagated (exit $status)"
    fi
done
capture_snapshot 'control after injected failures' "$probe"
pass 'macOS snapshot failure propagation'

source "$repo_root/os-scripts/mac/installer/state/state.sh"
decoded_language="$(installer_state_language ' AUTO ')" || fail 'read response language from the installer input pipe'
[[ "$decoded_language" == $'auto\t"auto"' ]] || fail 'normalize and serialize piped response language'
decoded_language="$(installer_state_language '')" || fail 'read an empty response language from the installer input pipe'
[[ "$decoded_language" == $'\t""' ]] || fail 'preserve an empty response language for the interactive default'
if installer_state_language $'\xff' >"$scratch/out" 2>&1; then fail 'accept invalid UTF-8 response language'; fi
pass 'Response language input pipe'

run --global-instructions no --dry-run || fail 'dry run'
[[ ! -e "$scratch/t" ]] || fail 'dry run changed target'
pass 'Dry run'
INSTALLER_TEST_FAILURE=apply-host-work reject_install 'First-entry rollback' 'injected failure at apply-host-work' --global-instructions no
[[ ! -e "$install" && ! -e "$hostentries/work" && ! -L "$hostentries/work" ]] || {
    printf 'First-entry failure output:\n' >&2
    cat "$scratch/out" >&2
    printf 'Remaining entries:\n' >&2
    find "$scratch/t" "$HOME/.agents" -maxdepth 6 -print 2>/dev/null >&2 || true
    fail 'first-entry rollback left resources'
}
run --instructions-dir "$globaldir" || { cat "$scratch/out"; fail 'first install'; }
for path in "$hostentries/work/SKILL.md" "$hostentries/tooling/SKILL.md" "$skills/work/instructions/instructions.md" "$skills/tooling/instructions/instructions.md" "$skills/shared/bootstrap.md" "$install/install-state.json" "$install/bin/work" "$install/bin/skill" "$globaldir/AGENTS.md"; do
    [[ -f "$path" ]] || fail "missing $path"
done
for name in work tooling; do
    [[ -d "$hostentries/$name" && ! -L "$hostentries/$name" && -f "$hostentries/$name/SKILL.md" && ! -L "$hostentries/$name/SKILL.md" ]] || fail 'physical Host entry missing'
    [[ ! -e "$skills/$name/SKILL.md" ]] || fail 'Runtime entry template installed'
done
[[ ! -e "$skills/contract" && ! -e "$skills/shared/SKILL.md" && ! -e "$skills/work/scripts" ]] || fail 'obsolete resources installed'
[[ ! -e "$install/.agent-work-kit-txn" ]] || fail 'transaction left behind'
pass 'First installation'
run --instructions-dir "$globaldir" || fail 'reinstall'
grep -q 'unchanged' "$scratch/out" || fail 'reinstall should keep Global Instructions'
pass 'Reinstallation'


# State reader contract: reordered keys/records, escaped keys, and malformed or ambiguous JSON.
expected_global() {
    local language="${2:-auto}"
    sed "s/^{{RESPONSE_LANGUAGE}}$/$language/" "$1"
}
source "$repo_root/os-scripts/mac/installer/target/preflight.sh"
state="$install/install-state.json"
cp -- "$state" "$scratch/state.orig"
hash="$(printf '%064d' 0)"
fixture='{"files":[{"sha256":"'"$hash"'","path":"host-skills/tooling/SKILL.md"},{"path":"host-skills/work/SKILL.md","sha256":"'"$hash"'"}],"status":"installed","global_instructions_dir":null,"response_language":"auto","base_dir":"/tmp/state","rust_workspace_version":"1.2.3","version":"1.2.3","host":"codex"}'
printf '%s\n' "$fixture" > "$scratch/state.fixture"
installer_state_read "$scratch/state.fixture" || fail 'reordered compact State rejected'
printf '%s\n' "$fixture" | sed 's/"host":/"\\u0068ost":/' > "$scratch/state.fixture"
installer_state_read "$scratch/state.fixture" || fail 'valid escaped JSON key rejected'
reject_state() {
    local name="$1" value="$2" expected="$3" status=0 diagnostic
    printf '%s\n' "$value" > "$scratch/state.fixture" || fail "write State fixture: $name"
    [[ -f "$scratch/state.fixture" && -r "$scratch/state.fixture" ]] || fail "unreadable State fixture: $name"
    installer_state_read "$scratch/state.fixture" 2>"$scratch/state.err" || status=$?
    diagnostic="$(cat "$scratch/state.err")"
    if [[ "$status" != 1 || ( "$expected" == silent && -n "$diagnostic" ) ]] ||
       { [[ "$expected" != silent ]] && ! printf '%s\n' "$diagnostic" | grep -Eiq -- "$expected"; }; then
        printf '[FAIL] State reader validation\nCase: %s\nExpected: rejected (%s)\nActual exit code: %s\n%s\n' "$name" "$expected" "$status" "$diagnostic" >&2
        exit 1
    fi
    # A known valid fixture must still be readable after a negative case.
    printf '%s\n' "$fixture" > "$scratch/state.fixture" || fail 'write control State fixture'
    installer_state_read "$scratch/state.fixture" || fail "State reader control after $name"
}
ascii_limit="$(printf '%0256d' 0)"
bmp_limit="$(printf '語%.0s' {1..85})a"
non_bmp_limit="$(printf '😀%.0s' {1..64})"
for language in "$ascii_limit" "$bmp_limit" "$non_bmp_limit"; do
    decoded_language="$(installer_state_language "$language")" || fail 'reject a 256-byte response language'
    [[ "$decoded_language" == "$language"$'\t'"\"$language\"" ]] || fail 'change a 256-byte response language'
    printf '%s\n' "${fixture/\"auto\"/\"$language\"}" > "$scratch/state.fixture"
    installer_state_read "$scratch/state.fixture" || fail 'reject a 256-byte State response language'
    [[ "$installer_state_response_language" == "$language" ]] || fail 'change a 256-byte State response language'
    if installer_state_language "${language}a" >"$scratch/out" 2>&1 ||
       ! grep -Fq 'response language exceeds 256 UTF-8 bytes' "$scratch/out"; then
        fail 'expected byte-limit rejection for a 257-byte response language'
    fi
    reject_state overlong-language "${fixture/\"auto\"/\"${language}a\"}" 'response language exceeds 256 UTF-8 bytes'
done
pass 'Response language UTF-8 byte limits'

reject_state legacy-seven "${fixture/,\"response_language\":\"auto\"/}" 'invalid state structure'
reject_state language-null "${fixture/\"response_language\":\"auto\"/\"response_language\":null}" 'invalid state response language'
reject_state language-blank "${fixture/\"response_language\":\"auto\"/\"response_language\":\" \"}" 'invalid state response language'
reject_state language-not-normalized "${fixture/\"response_language\":\"auto\"/\"response_language\":\"AUTO\"}" 'invalid state response language'
reject_state legacy-base "${fixture/\"base_dir\"/\"install_dir\"}" 'invalid state structure'
reject_state both-bases "$(printf '%s' "$fixture" | sed 's@"base_dir":@"install_dir":"/tmp/state","base_dir":@')" 'invalid state structure'
reject_state relative-base "${fixture/\/tmp\/state/state}" 'silent'
reject_state non-normalized-base "$(printf '%s' "$fixture" | sed 's@/tmp/state@/tmp/state/../other@')" 'silent'
reject_state duplicate-root "$(printf '%s' "$fixture" | sed 's/"host":"codex"/"host":"codex","\\u0068ost":"codex"/')" 'duplicate JSON key'
reject_state duplicate-field "$(printf '%s' "$fixture" | sed 's/"path":"host-skills\/work\/SKILL.md"/"path":"host-skills\/work\/SKILL.md","\\u0070ath":"host-skills\/work\/SKILL.md"/')" 'duplicate JSON key'
reject_state unknown-field "$(printf '%s' "$fixture" | sed 's/"status":"installed"/"extra":"x","status":"installed"/')" 'invalid state structure'
reject_state unknown-file-field "$(printf '%s' "$fixture" | sed 's/"path":"host-skills\/work\/SKILL.md"/"extra":"x","path":"host-skills\/work\/SKILL.md"/')" 'invalid file record'
reject_state case-collision "$(printf '%s' "$fixture" | sed 's/"host":"codex"/"HOST":"codex","host":"codex"/')" 'invalid state structure'
reject_state wrong-type "$(printf '%s' "$fixture" | sed 's/"version":"1.2.3"/"version":null/')" 'invalid state fields'
reject_state empty-files "$(printf '%s' "$fixture" | sed 's/\[{.*}\]/[]/')" 'invalid state structure'
reject_state wrong-files-type "$(printf '%s' "$fixture" | sed 's/\[{.*}\]/null/')" 'invalid state structure'
reject_state duplicate-path "$(printf '%s' "$fixture" | sed 's@host-skills/tooling/SKILL.md@host-skills/work/SKILL.md@')" 'silent'
reject_state invalid-path "$(printf '%s' "$fixture" | sed 's@host-skills/tooling/SKILL.md@skills/../tooling/SKILL.md@')" 'silent'
reject_state missing-entry "$(printf '%s' "$fixture" | sed 's@host-skills/tooling/SKILL.md@bin/work@')" 'silent'
reject_state wrong-hash "$(printf '%s' "$fixture" | sed "s/$hash/abc/")" 'invalid file record'
reject_state wrong-host "$(printf '%s' "$fixture" | sed 's/"host":"codex"/"host":"other"/')" 'invalid state structure'
reject_state wrong-global "$(printf '%s' "$fixture" | sed 's@"global_instructions_dir":null@"global_instructions_dir":"/tmp/global"@')" 'silent'
reject_state invalid-json "$fixture," 'SyntaxError|JSON Parse error'
reject_state missing-field "$(printf '%s' "$fixture" | sed 's/,"host":"codex"//')" 'invalid state structure'

pass 'State reader validation'

# Reinstall accepts equivalent non-pretty State, then restores deterministic pretty output.
tr -d '\n' < "$scratch/state.orig" > "$state"
run --instructions-dir "$globaldir" || { cat "$scratch/out"; fail 'compact State reinstall'; }
cmp -s "$state" "$scratch/state.orig" || fail 'State output is not stable'
# A legacy manifest with all the original data must be rejected, not migrated.
installer_state_read "$state" || fail 'read original State'
{
    printf '{\n  "host": "%s",\n  "version": "%s",\n  "rust_workspace_version": "%s",\n' "$installer_state_host" "$installer_state_version" "$installer_state_rust_version"
    printf '  "base_dir": "%s",\n  "global_instructions_dir": "%s",\n  "response_language": "auto",\n  "status": "installed",\n  "files": [\n' "$installer_state_base_dir" "$installer_state_global_dir"
    for ((i=0; i<${#installer_state_files[@]}; i++)); do
        printf '    "%s"' "${installer_state_files[i]}"
        if (( i+1 < ${#installer_state_files[@]} )); then printf ',\n'; else printf '\n'; fi
    done
    printf '  ]\n}\n'
} > "$state"
capture_snapshot 'Legacy State' "$scratch"; before="$snapshot_value"
reject_install 'Legacy State' 'install-state.json is invalid' --instructions-dir "$globaldir"
assert_snapshot 'Legacy State' "$before"
cp -- "$scratch/state.orig" "$state"
pass 'State serialization'

# An older transaction is rejected even when it stopped before recording a plan.
tx="$install/.agent-work-kit-txn"
mkdir -- "$tx"
printf 'base-directory-v1\n' > "$tx/format"
capture_snapshot 'Legacy transaction' "$scratch"; before="$snapshot_value"
reject_install 'Legacy transaction' 'unsafe installation transaction' --instructions-dir "$globaldir"
assert_snapshot 'Legacy transaction' "$before"
rm -- "$tx/format"; rmdir -- "$tx"

# Failure injection: each stage fails, the previous installation stays intact.
capture_snapshot 'Rollback baseline' "$scratch"; before="$snapshot_value"
for stage in prepare apply-work-moved apply-work apply-shared apply-bin apply-host-work-moved apply-host-work apply-host-tooling verify commit; do
    INSTALLER_TEST_FAILURE="$stage" reject_install "Rollback $stage" "injected failure at $stage" --instructions-dir "$globaldir"
    assert_snapshot "Rollback $stage" "$before"
    [[ ! -e "$install/.agent-work-kit-txn" ]] || fail "failure at $stage left transaction resources"
done
# apply-global is only reached when Global Instructions change: our own previous copy is replaceable.
cp -- "$globaldir/AGENTS.md" "$scratch/global.orig"
cp -- "$root/instructions/global-instructions.md" "$scratch/global.src"
printf '
updated
' >> "$root/instructions/global-instructions.md"
capture_snapshot 'before Global Instructions mutation' "$scratch"; before_global="$snapshot_value"
INSTALLER_TEST_FAILURE=apply-global reject_install 'Rollback apply-global' 'injected failure at apply-global' --instructions-dir "$globaldir"
assert_snapshot 'Rollback apply-global' "$before_global"
[[ ! -e "$install/.agent-work-kit-txn" ]] || fail 'failure at apply-global left transaction resources'
run --instructions-dir "$globaldir" || fail 'replace own Global Instructions'
cmp -s <(expected_global "$root/instructions/global-instructions.md") "$globaldir/AGENTS.md" || fail 'Global Instructions not replaced'
cp -- "$scratch/global.src" "$root/instructions/global-instructions.md"
run --instructions-dir "$globaldir" || fail 'restore Global Instructions'
pass 'Transaction rollback'
# Crash then recovery on the next run (crash before the commit marker restores; after it completes).
capture_snapshot 'Crash baseline' "$scratch"; crash_before="$snapshot_value"
for stage in apply-work apply-bin apply-host-work apply-host-tooling verify commit; do
    status=0
    INSTALLER_TEST_CRASH="$stage" run --instructions-dir "$globaldir" || status=$?
    [[ "$status" -eq 97 ]] || fail "crash injection $stage (expected 97, actual $status)"
    run --instructions-dir "$globaldir" || { cat "$scratch/out"; fail "recovery after $stage"; }
    [[ ! -e "$install/.agent-work-kit-txn" ]] || fail "transaction left after $stage"
    assert_snapshot "Recovery $stage" "$crash_before"
done
status=0
INSTALLER_TEST_CRASH=after-commit run --instructions-dir "$globaldir" || status=$?
[[ "$status" -eq 97 ]] || fail "crash after commit (expected 97, actual $status)"
cp -- "$globaldir/AGENTS.md" "$scratch/committed-global.orig" || fail 'save committed Global Instructions'
printf 'external edit\n' >> "$globaldir/AGENTS.md" || fail 'change committed Global Instructions'
capture_snapshot 'Committed Global external edit' "$scratch"
tampered="$snapshot_value"
reject_install 'Committed Global verification' 'committed Global Instructions differ' --instructions-dir "$globaldir"
assert_snapshot 'Committed Global verification' "$tampered"
[[ -f "$install/.agent-work-kit-txn/committed" ]] || fail 'committed Global rejection cleared transaction'
cp -- "$scratch/committed-global.orig" "$globaldir/AGENTS.md" || fail 'restore committed Global Instructions'
run --instructions-dir "$globaldir" || fail 'recovery after commit'
[[ -f "$install/install-state.json" && ! -e "$install/.agent-work-kit-txn" ]] || fail 'commit recovery'
assert_snapshot 'Recovery after commit' "$crash_before"
# A changed source distinguishes completed-new recovery from restoring old bytes.
cp -- "$root/instructions/global-instructions.md" "$scratch/crash-global.old" || fail 'save crash source'
printf '\n# committed crash update\n' >> "$root/instructions/global-instructions.md" || fail 'change crash source'
cp -- "$root/instructions/global-instructions.md" "$scratch/crash-global.new" || fail 'save new crash source'
new_language=French
run --instructions-dir "$globaldir" --response-language "$new_language" || fail 'publish expected new crash state'
grep -Fq '"response_language": "French"' "$state" || fail 'wrong language in new crash baseline'
cmp -s "$globaldir/AGENTS.md" <(expected_global "$scratch/crash-global.new" "$new_language") || fail 'wrong Global language in new crash baseline'
capture_snapshot 'Expected new crash state' "$scratch"; crash_new="$snapshot_value"
[[ "$crash_new" != "$crash_before" ]] || fail 'changed source did not change installed state'
cp -- "$scratch/crash-global.old" "$root/instructions/global-instructions.md"
run --instructions-dir "$globaldir" --response-language auto || fail 'restore old crash baseline'
assert_snapshot 'Old crash baseline' "$crash_before"
cp -- "$scratch/crash-global.new" "$root/instructions/global-instructions.md"
status=0
INSTALLER_TEST_CRASH=verify run --instructions-dir "$globaldir" --response-language "$new_language" || status=$?
[[ "$status" == 97 ]] || fail "changed-source pre-verify interruption: expected 97, actual $status"
[[ ! -e "$install/.agent-work-kit-txn/committed" ]] || fail 'changed-source pre-verify interruption was already committed'
cmp -s "$globaldir/AGENTS.md" <(expected_global "$scratch/crash-global.new" "$new_language") || fail 'changed-source pre-verify interruption did not apply new bytes'
# Stop the next installation before Prepare writes anything, so a fresh
# installation cannot conceal whether recovery restored the old or new bytes.
INSTALLER_TEST_FAILURE=prepare reject_install 'Changed-source pre-verify recovery' 'injected failure at prepare' --instructions-dir "$globaldir" --response-language "$new_language"
assert_snapshot 'Changed-source pre-verify recovery' "$crash_before"
[[ ! -e "$install/.agent-work-kit-txn" ]] || fail 'changed-source pre-verify recovery left transaction resources'
pass 'Changed-source pre-verify crash recovery'
status=0
INSTALLER_TEST_CRASH=after-commit run --instructions-dir "$globaldir" --response-language "$new_language" || status=$?
[[ "$status" == 97 ]] || fail 'changed-source commit interruption was not injected'
run --instructions-dir "$globaldir" || fail 'recover changed committed state'
assert_snapshot 'Changed committed crash recovery' "$crash_new"
cp -- "$scratch/crash-global.old" "$root/instructions/global-instructions.md"
run --instructions-dir "$globaldir" --response-language auto || fail 'restore source after committed crash'
assert_snapshot 'Restored old state after committed crash' "$crash_before"
pass 'Transaction crash recovery'

# Reject a legacy entry and missing or modified physical entries.
cp "$hostentries/work/SKILL.md" "$scratch/entry.orig"
rm -rf -- "$hostentries/work"
mkdir -p "$scratch/foreign"
printf 'keep' > "$scratch/foreign/keep.txt"
ln -s "$scratch/foreign" "$hostentries/work"
reject_install 'Legacy discovery entry' 'installed content differs from the recorded installation' --instructions-dir "$globaldir"
[[ -L "$hostentries/work" && "$(cat "$scratch/foreign/keep.txt")" == keep ]] || fail 'legacy entry or foreign data changed'
rm -- "$hostentries/work"
reject_install 'Missing discovery entry' 'installed content differs from the recorded installation' --instructions-dir "$globaldir"
mkdir "$hostentries/work"
cp "$scratch/entry.orig" "$hostentries/work/SKILL.md"
printf 'tampered' >> "$hostentries/work/SKILL.md"
capture_snapshot 'Modified discovery entry' "$scratch"; before="$snapshot_value"
reject_install 'Modified discovery entry' 'installed content differs from the recorded installation' --instructions-dir "$globaldir"
assert_snapshot 'Modified discovery entry' "$before"
cp "$scratch/entry.orig" "$hostentries/work/SKILL.md"
pass 'Host entry protection'

# Unknown content is never taken over.
rm -rf -- "$hostentries/work" "$hostentries/tooling"; rm -rf -- "$scratch/t" "$globaldir"; mkdir -p "$skills/work"; printf 'mine' > "$skills/work/notes.txt"
capture_snapshot 'Unknown Work content' "$scratch"; before="$snapshot_value"
reject_install 'Unknown Work content' 'existing content without a valid install state' --global-instructions no
assert_snapshot 'Unknown Work content' "$before"
pass 'Foreign content protection'
rm -rf -- "$scratch/t"; mkdir -p "$scratch/g"; printf 'user\n' > "$scratch/g/AGENTS.md"
reject_install 'Differing Global Instructions' 'Global Instructions target differs, is unsafe, or needs interactive confirmation' --instructions-dir "$scratch/g"
[[ "$(cat "$scratch/g/AGENTS.md")" == user && ! -e "$skills/work" ]] || fail 'Global Instructions changed'
run --global-instructions no || fail 'install without Global Instructions'
echo x >> "$hostentries/work/SKILL.md"
capture_snapshot 'Modified installation' "$scratch"; before="$snapshot_value"; reject_install 'Modified installation' 'installed content differs from the recorded installation' --global-instructions no
assert_snapshot 'Modified installation' "$before"
pass 'Global Instructions protection'
# Wrong Host package.
rm -rf -- "$hostentries/work" "$hostentries/tooling"; rm -rf -- "$scratch/t"; status=0; installer_run package "$root" --host claude --non-interactive --base-dir "$base" >"$scratch/out" 2>&1 || status=$?
[[ "$status" == 1 ]] && grep -Fq 'release package Host or platform does not match the selected installation' "$scratch/out" || fail "Host mismatch: expected rejection, actual exit code $status"
[[ ! -e "$scratch/t" ]] || fail 'Host mismatch changed target'
pass 'Host mismatch rejection'

# External file participants may use a different volume. Use the existing
# temporary filesystem when available; never create or mount a volume.
temp_base="$(cd -- "${TMPDIR:-/private/tmp}" && pwd -P)" || fail 'cross-volume temporary directory unavailable'
install_device="$(stat -f %d "$scratch")" || fail 'cross-volume install device'
temp_device="$(stat -f %d "$temp_base")" || fail 'cross-volume Home device'
if [[ "$install_device" == "$temp_device" ]]; then
    printf '[SKIP] Cross-volume recovery: No separate Home volume available.\n'
else
    cross_home="$(mktemp -d "$temp_base/agent-work-kit-cross-volume.XXXXXXXX")" || fail 'cross-volume Home creation'
    cross_global="$cross_home/.codex"
    cross_entries="$hostentries"
    [[ "$(stat -f %d "$cross_home")" == "$temp_device" ]] || fail 'cross-volume Home device changed'
    HOME="$cross_home" run --global-instructions yes --instructions-dir "$cross_global" || fail 'cross-volume first installation'
    [[ ! -e "$cross_home/.agents/skills" ]] || fail 'cross-volume custom install created Home Skill entries'
    for name in work tooling; do
        [[ -d "$cross_entries/$name" && ! -L "$cross_entries/$name" &&
           -f "$cross_entries/$name/SKILL.md" && ! -L "$cross_entries/$name/SKILL.md" ]] || fail "cross-volume physical Host entry: $name"
        cp -- "$cross_entries/$name/SKILL.md" "$scratch/cross-$name.orig" || fail "save cross-volume Host entry: $name"
    done
    HOME="$cross_home" run --global-instructions yes --instructions-dir "$cross_global" || fail 'cross-volume reinstallation'
    status=0
    HOME="$cross_home" INSTALLER_TEST_CRASH=apply-host-work run --global-instructions yes --instructions-dir "$cross_global" || status=$?
    [[ "$status" == 97 ]] || fail "cross-volume Host interruption: expected 97, actual $status"
    HOME="$cross_home" run --global-instructions yes --instructions-dir "$cross_global" || fail 'cross-volume Host recovery'
    for name in work tooling; do
        cmp -s "$cross_entries/$name/SKILL.md" "$scratch/cross-$name.orig" || fail "cross-volume Host entry changed: $name"
    done
    [[ ! -e "$install/.agent-work-kit-txn" ]] || fail 'cross-volume Host transaction remains'
    global_source="$root/instructions/global-instructions.md"
    cmp -s <(expected_global "$global_source") "$cross_global/AGENTS.md" || fail 'cross-volume initial Global Instructions'
    cp -- "$global_source" "$scratch/cross-global.orig" || fail 'save cross-volume Global Instructions'
    printf '\n# cross-volume test update\n' >> "$global_source" || fail 'update cross-volume Global Instructions fixture'
    status=0
    HOME="$cross_home" INSTALLER_TEST_CRASH=apply-global-moved run --global-instructions yes --instructions-dir "$cross_global" || status=$?
    [[ "$status" == 97 ]] || fail "cross-volume Global interruption: expected 97, actual $status"
    cmp -s "$cross_global/AGENTS.md" "$scratch/cross-global.orig" || fail 'cross-volume Global backup changed original target'
    HOME="$cross_home" run --global-instructions yes --instructions-dir "$cross_global" || fail 'cross-volume Global recovery'
    cmp -s <(expected_global "$global_source") "$cross_global/AGENTS.md" || fail 'cross-volume Global update not published'
    [[ ! -e "$install/.agent-work-kit-txn" && ! -e "$cross_global/AGENTS.md.agent-work-kit-tmp" ]] || fail 'cross-volume recovery left transaction resources'
    pass 'Cross-volume recovery'
fi
printf 'Installer core tests passed.\n'
