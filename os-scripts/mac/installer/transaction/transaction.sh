#!/usr/bin/env bash

# One transaction covers Work, Tooling, Shared, the CLI binaries, optional Global Instructions and the
# install state. Nothing is valid until the "committed" marker exists; recovery before the marker restores
# every previous component, recovery after it only finishes the state publication.
#
# TX layout: plan (name<TAB>had-previous<TAB>final path), created (directories created for this install),
# staged/<name> (new content), backup/<name> (previous content), committed (commit marker).
installer_inject() {
    [[ "${INSTALLER_TEST_CRASH:-}" != "$1" ]] || exit 97
    if [[ "${INSTALLER_TEST_FAILURE:-}" == "$1" ]]; then printf 'Error: injected failure at %s\n' "$1" >&2; return 1; fi
}

installer_tx_final() {
    case "$1" in
        root) printf '%s\n' "$installer_install_dir" ;;
        host-work|host-tooling) printf '%s/%s\n' "$installer_host_skills_dir" "${1#host-}" ;;
        state) printf '%s/%s\n' "$installer_install_dir" "$installer_state_file" ;;
        global) printf '%s\n' "$installer_global_target" ;;
    esac
}

installer_tx_external_file() {
    [[ "$1" == "$installer_external" ]]
}

# The staged tree contains only validated names. Include directories so that
# an externally added empty directory is also detected before rollback.
installer_tx_tree_digest() (
    cd -- "$1" || return 1
    set -o pipefail
    find -s . -type d -print &&
        find -s . -type f -exec shasum -a 256 -- {} +
)

installer_tx_tree_matches() {
    local actual
    installer_owned_directory_safe "$2" && [[ -d "$2" && ! -L "$2" ]] || return 1
    actual="$(installer_tx_tree_digest "$2")" || return 1
    [[ "$actual" == "$(cat -- "$installer_tx/fingerprints/$1")" ]]
}

installer_tx_move_directory() {
    local from="$1" to="$2" source_device target_device
    installer_owned_directory_safe "$from" && installer_directory_path_safe "${to%/*}" &&
        [[ -d "$from" && ! -e "$to" && ! -L "$to" ]] || return 1
    source_device="$(stat -f %d "$from")" && target_device="$(stat -f %d "${to%/*}")" &&
        [[ "$source_device" == "$target_device" ]] || return 1
    mv -- "$from" "$to"
}

installer_create_directories() {
    local probe="$1" index
    local -a missing=()
    while [[ ! -d "$probe" ]]; do
        [[ ! -e "$probe" && ! -L "$probe" && "$probe" != / ]] || return 1
        missing+=("$probe")
        probe="${probe%/*}"
        [[ -n "$probe" ]] || probe=/
    done
    for ((index=${#missing[@]}-1; index>=0; index--)); do
        mkdir -- "${missing[index]}" || return 1
        installer_created_dirs+=("${missing[index]}")
        if [[ "${installer_record_created:-0}" == 1 ]]; then
            printf '%s\n' "${missing[index]}" >> "$installer_tx/created" || return 1
        fi
    done
}

installer_remove_created_directories() {
    local index
    for ((index=${#installer_created_dirs[@]}-1; index>=0; index--)); do
        rmdir -- "${installer_created_dirs[index]}" 2>/dev/null || break
    done
}

installer_tx_remove() {
    installer_owned_directory_safe "$installer_tx" && [[ -d "$installer_tx" ]] || return 1
    rm -rf -- "$installer_tx"
}

installer_tx_begin() {
    local entry
    mkdir -- "$installer_tx" && mkdir -- "$installer_tx/staged" "$installer_tx/backup" "$installer_tx/fingerprints" || return 1
    printf '%s\n' "$installer_tx_format" > "$installer_tx/format" || return 1
    : > "$installer_tx/created" || return 1
    for entry in "${installer_created_dirs[@]+"${installer_created_dirs[@]}"}"; do printf '%s\n' "$entry" >> "$installer_tx/created"; done
}

# installer_tx_write_plan NAME...: records the components and whether each had a previous version.
installer_tx_write_plan() {
    local name final had
    : > "$installer_tx/$installer_tx_temporary" || return 1
    for name in "$@"; do
        final="$(installer_tx_final "$name")"
        if installer_tx_external_file "$name"; then
            [[ ! -e "$final.agent-work-kit-tmp" && ! -L "$final.agent-work-kit-tmp" ]] || return 1
        else
            installer_owned_directory_safe "$final" &&
                installer_tx_tree_digest "$installer_tx/staged/$name" > "$installer_tx/fingerprints/$name" || return 1
        fi
        had=0
        [[ ! -e "$final" && ! -L "$final" ]] || had=1
        printf '%s\t%s\t%s\n' "$name" "$had" "$final" >> "$installer_tx/$installer_tx_temporary" || return 1
    done
    mv -- "$installer_tx/$installer_tx_temporary" "$installer_tx/plan"
}

# External file participants may be on a different volume. Keep the prepared
# file and an intact backup in the transaction; publish from a sibling temp file.
installer_tx_copy_file() {
    local from="$1" to="$2" tmp="$2.agent-work-kit-tmp"
    installer_directory_path_safe "${to%/*}" || return 1
    [[ -f "$from" && ! -L "$from" && ! -L "$to" &&
       ( ! -e "$to" || -f "$to" ) && ! -e "$tmp" && ! -L "$tmp" ]] || return 1
    (set -C; : > "$tmp") || return 1
    cp -- "$from" "$tmp" || return 1
    cmp -s "$from" "$tmp" || return 1
    mv -f -- "$tmp" "$to"
}

installer_tx_restore_file() {
    local final="$1" staged="$2" backup="$3" had="$4" tmp="$1.agent-work-kit-tmp"
    installer_directory_path_safe "${final%/*}" || return 1
    [[ ! -L "$final" && ( ! -e "$final" || -f "$final" ) &&
       ! -L "$tmp" && ( ! -e "$tmp" || -f "$tmp" ) ]] || return 1
    if [[ -f "$backup" && ! -L "$backup" ]]; then
        if [[ -e "$final" ]]; then
            cmp -s "$final" "$backup" || cmp -s "$final" "$staged" || return 1
        fi
        rm -f -- "$tmp" || return 1
        installer_tx_copy_file "$backup" "$final" || return 1
    elif [[ "$had" == 0 && -e "$final" ]]; then
        cmp -s "$final" "$staged" || return 1
        rm -- "$final" || return 1
    fi
    rm -f -- "$tmp"
}

installer_tx_apply_component() {
    local name="$1" final staged backup
    final="$(installer_tx_final "$name")"
    staged="$installer_tx/staged/$name"
    backup="$installer_tx/backup/$name"
    if installer_tx_external_file "$name"; then
        [[ -f "$staged" && ! -L "$staged" ]] || return 1
        if [[ -e "$final" || -L "$final" ]]; then
            installer_tx_copy_file "$final" "$backup" || return 1
        fi
        installer_inject "${installer_phases[1]}-$name-moved" || return 1
        installer_tx_copy_file "$staged" "$final" || return 1
        installer_inject "${installer_phases[1]}-$name"
        return
    fi
    if [[ "$name" != state ]]; then
        installer_tx_tree_matches "$name" "$staged" || return 1
        if [[ -e "$final" || -L "$final" ]]; then installer_tx_move_directory "$final" "$backup" || return 1; fi
        installer_inject "${installer_phases[1]}-$name-moved" || return 1
        installer_tx_move_directory "$staged" "$final" || return 1
        installer_inject "${installer_phases[1]}-$name"
        return
    fi
    [[ ! -e "$final" && ! -L "$final" && -f "$staged" && ! -L "$staged" ]] || return 1
    installer_inject "${installer_phases[1]}-$name-moved" || return 1
    mv -- "$staged" "$final" || return 1
    installer_inject "${installer_phases[1]}-$name"
}

installer_tx_rollback_component() {
    local name="$1" had="$2" final="$3" staged backup
    staged="$installer_tx/staged/$name"
    backup="$installer_tx/backup/$name"
    if installer_tx_external_file "$name"; then
        installer_tx_restore_file "$final" "$staged" "$backup" "$had"
        return
    fi
    if [[ ! -e "$staged" && ! -L "$staged" ]]; then
        [[ "$had" == 0 || -d "$backup" ]] &&
            installer_tx_tree_matches "$name" "$final" &&
            installer_tx_move_directory "$final" "$staged" || return 1
    fi
    if [[ -e "$backup" || -L "$backup" ]]; then
        [[ "$had" == 1 ]] && installer_tx_move_directory "$backup" "$final" || return 1
    elif [[ "$had" == 1 ]]; then
        installer_owned_directory_safe "$final" && [[ -d "$final" ]] || return 1
    else
        [[ ! -e "$final" && ! -L "$final" ]] || return 1
    fi
    return 0
}

# Reads and validates the recorded plan into installer_tx_names/had/finals. Returns 2 when no plan exists.
installer_tx_load_plan() {
    local name had final entry state_file global_target="" global_name seen="|" required
    local -a required_names=("${installer_participants[@]}")
    installer_tx_names=(); installer_tx_had=(); installer_tx_finals=()
    installer_owned_directory_safe "$installer_tx" && [[ -d "$installer_tx" ]] || return 1
    [[ -f "$installer_tx/format" && ! -L "$installer_tx/format" &&
       "$(cat "$installer_tx/format")" == "$installer_tx_format" ]] || return 1
    for entry in "$installer_tx"/* "$installer_tx"/.[!.]*; do
        [[ -e "$entry" || -L "$entry" ]] || continue
        case "${entry##*/}" in
            staged|backup|fingerprints) [[ -d "$entry" && ! -L "$entry" ]] || return 1 ;;
            plan|plan.tmp|created|committed|format) [[ -f "$entry" && ! -L "$entry" ]] || return 1 ;;
            *) return 1 ;;
        esac
    done
    [[ -f "$installer_tx/plan" ]] || return 2
    state_file="$installer_tx/staged/state"
    [[ -f "$state_file" ]] || state_file="$installer_install_dir/$installer_state_file"
    installer_state_read "$state_file" || return 1
    installer_state_matches_target || return 1
    global_name="${installer_global_files[$(installer_host_index "$selected_host")]}"
    [[ -z "$installer_state_global_dir" ]] || global_target="$installer_state_global_dir/$global_name"
    while IFS=$'\t' read -r name had final; do
        case "$name" in
            root|host-work|host-tooling)
                [[ " ${required_names[*]} " == *" $name "* && "$final" == "$(installer_tx_final "$name")" ]] || return 1
                [[ -f "$installer_tx/fingerprints/$name" && ! -L "$installer_tx/fingerprints/$name" ]] || return 1 ;;
            global)
                [[ -n "$global_target" && "$final" == "$global_target" ]] &&
                    installer_path_valid "$final" && installer_global_target_separate "$final" || return 1 ;;
            *) return 1 ;;
        esac
        [[ "$had" == 0 || "$had" == 1 ]] || return 1
        [[ "$seen" != *"|$name|"* ]] && installer_directory_path_safe "${final%/*}" || return 1
        seen="$seen$name|"
        installer_tx_names+=("$name"); installer_tx_had+=("$had"); installer_tx_finals+=("$final")
    done < "$installer_tx/plan"
    for required in "${required_names[@]}"; do
        [[ "$seen" == *"|$required|"* ]] || return 1
    done
}

installer_tx_cleanup() {
    installer_inject "${installer_phases[6]}" || return 1
    installer_tx_remove || { printf 'Warning: installation transaction awaits cleanup: %s\n' "$installer_tx" >&2; return 1; }
}

installer_tx_rollback() {
    local index status
    installer_tx_load_plan; status=$?
    if (( status == 1 )); then installer_fail "unsafe installation transaction; preserved for review: $installer_tx"; return 1; fi
    installer_tx_read_created ||
        { installer_fail "unsafe installation transaction directory records: $installer_tx"; return 1; }
    if (( status == 0 )); then
        for ((index=${#installer_tx_names[@]}-1; index>=0; index--)); do
            installer_tx_rollback_component "${installer_tx_names[index]}" "${installer_tx_had[index]}" "${installer_tx_finals[index]}" ||
                { installer_fail "could not restore ${installer_tx_names[index]}; previous content remains under $installer_tx/backup"; return 1; }
        done
    fi
    installer_tx_restore_created || return 1
}

# Removes the transaction and then the directories it created (the transaction directory itself lives in one of them).
installer_tx_read_created() {
    local entry target valid global_dir=''
    installer_tx_created=()
    if [[ -f "$installer_tx/staged/state" ]] &&
        installer_state_read "$installer_tx/staged/state" && installer_state_matches_target; then
        global_dir="$installer_state_global_dir"
    fi
    if [[ -f "$installer_tx/created" && ! -L "$installer_tx/created" ]]; then
        while IFS= read -r entry; do
            installer_path_valid "$entry" && [[ "$(installer_absolute_path "$entry")" == "$entry" && "$entry" != / ]] &&
                installer_directory_path_safe "$entry" || return 1
            valid=0
            for target in "${installer_install_dir%/*}" "$installer_host_skills_dir" "$global_dir"; do
                [[ "$target" == "$entry" || "$target" == "$entry"/* ]] && valid=1
            done
            [[ "$valid" == 1 ]] || return 1
            installer_tx_created+=("$entry")
        done < "$installer_tx/created"
    fi
}

installer_tx_restore_created() {
    local index
    installer_tx_remove || { installer_fail "could not remove installation transaction: $installer_tx"; return 1; }
    for ((index=${#installer_tx_created[@]}-1; index>=0; index--)); do
        rmdir -- "${installer_tx_created[index]}" 2>/dev/null || true
    done
}

installer_tx_finish() {
    local index status
    installer_tx_load_plan; status=$?
    (( status == 0 )) || { installer_fail "unsafe installation transaction; preserved for review: $installer_tx"; return 1; }
    # The plan loader has read the staged or already published State.
    if [[ -n "$installer_state_global_dir" ]]; then
        local entry target name="${installer_global_files[$(installer_host_index "$installer_state_host")]}"
        target="$installer_state_global_dir/$name"
        installer_directory_path_safe "$installer_state_global_dir" &&
            [[ -f "$target" && ! -L "$target" ]] ||
            { installer_fail 'committed Global Instructions are missing or unsafe'; return 1; }
        for entry in "${installer_state_files[@]}"; do
            [[ "$entry" != *"  global/$name" ]] || [[ "$(installer_sha256 "$target")" == "${entry%%  *}" ]] ||
                { installer_fail 'committed Global Instructions differ from the transaction State'; return 1; }
        done
    fi
    installer_manifest_matches "$installer_install_dir" "${installer_state_files[@]}" ||
        { installer_fail 'committed resources differ from the transaction State'; return 1; }
    if [[ -e "$installer_tx/staged/state" ]]; then installer_tx_apply_component state || return 1; fi
    installer_state_read "$installer_install_dir/$installer_state_file" || { installer_fail 'published install state is invalid'; return 1; }
    installer_state_matches_target || return 1
    installer_tx_cleanup
}

# Called at the start of a run: completes or undoes an interrupted transaction.
installer_tx_recover() {
    local status
    [[ -e "$installer_tx" || -L "$installer_tx" ]] || return 0
    local direction="$installer_rollback"
    [[ ! -f "$installer_tx/$installer_tx_marker" ]] || direction="$installer_finish"
    case "$direction" in
        finish) installer_tx_finish ;;
        rollback) installer_tx_rollback ;;
        *) return 1 ;;
    esac
}
