#!/usr/bin/env bash

# Read-only checks of the environment, sources and installation targets.
installer_fail() { printf 'Error: %s\n' "$1" >&2; return 1; }

installer_absolute_path() {
    local input="$1" component result='' index
    local -a components stack=()
    [[ "$input" == /* ]] || input="$PWD/$input"
    IFS=/ read -r -a components <<< "$input"
    for component in "${components[@]}"; do
        case "$component" in
            ''|.) ;;
            ..) if (( ${#stack[@]} )); then index=$((${#stack[@]} - 1)); unset 'stack[index]'; fi ;;
            *) stack+=("$component") ;;
        esac
    done
    for component in "${stack[@]}"; do result+="/$component"; done
    printf '%s\n' "${result:-/}"
}

installer_derive_install_dir() {
    local base="$1" host="$2" host_dir
    installer_path_valid "$base" && [[ "$(installer_absolute_path "$base")" == "$base" ]] || return 1
    case "$host" in
        codex) host_dir=.agents ;;
        claude) host_dir=.claude ;;
        *) return 1 ;;
    esac
    printf '%s/%s/agent-work-kit\n' "${base%/}" "$host_dir"
}

installer_state_matches_target() {
    [[ "$installer_state_host" == "$selected_host" &&
        "$installer_state_base_dir" == "$installer_base_dir" &&
        "$(installer_derive_install_dir "$installer_state_base_dir" "$installer_state_host")" == "$installer_install_dir" ]]
}

# Every existing component of the path must be a real directory (no links, no files).
installer_directory_path_safe() {
    local probe="$1"
    while [[ "$probe" != / ]]; do
        [[ ! -L "$probe" && ( ! -e "$probe" || -d "$probe" ) ]] || return 1
        probe="${probe%/*}"
        [[ -n "$probe" ]] || probe=/
    done
}

installer_path_overlaps() {
    [[ "$1" == "$2" || "$1" == "$2"/* || "$2" == "$1"/* ]]
}

# Walk the existing source's ancestors by identity so aliases on a
# case-insensitive volume cannot hide a source inside a managed directory.
installer_directory_contains() {
    local root="$1" probe="$2"
    while [[ "$probe" != / ]]; do
        [[ "$root" != "$probe" && ! "$root" -ef "$probe" ]] || return 0
        probe="${probe%/*}"
        [[ -n "$probe" ]] || probe=/
    done
    return 1
}

installer_global_target_separate() {
    local target="$1" managed
    for managed in "$installer_tx" "$installer_install_dir" "$installer_host_skills_dir/work" "$installer_host_skills_dir/tooling"; do
        if installer_path_overlaps "$target" "$managed" || installer_directory_contains "$managed" "${target%/*}"; then
            return 1
        fi
    done
}

# A source tree holds only regular, non-linked Markdown or YAML files below real directories.
installer_source_tree_safe() {
    local source="$1" entry
    [[ -d "$source" && ! -L "$source" ]] || return 1
    while IFS= read -r -d '' entry; do
        [[ ! -L "$entry" && ( -d "$entry" || -f "$entry" ) ]] || return 1
        if [[ -f "$entry" ]]; then
            [[ "$entry" == *.md || "$entry" == *.yaml || "$entry" == *.yml ]] || return 1
            installer_relative_valid "${entry#"$source"/}" || return 1
        fi
    done < <(find "$source" -mindepth 1 -print0)
}

installer_sources_safe() {
    local root="$1"
    installer_source_tree_safe "$root/skills/work" && [[ -f "$root/skills/work/SKILL.md" ]] &&
        grep -q '^name: work$' "$root/skills/work/SKILL.md" || { installer_fail 'Work Skill source is missing or unsafe'; return 1; }
    installer_source_tree_safe "$root/skills/tooling" && [[ -f "$root/skills/tooling/SKILL.md" ]] &&
        grep -q '^name: tooling$' "$root/skills/tooling/SKILL.md" || { installer_fail 'Tooling Skill source is missing or unsafe'; return 1; }
    installer_source_tree_safe "$root/skills/shared" && [[ -f "$root/skills/shared/bootstrap.md" && ! -e "$root/skills/shared/SKILL.md" ]] ||
        { installer_fail 'Shared source is missing or unsafe'; return 1; }
}

# Validate each owned root without traversing unrelated Host Skills.
installer_owned_directory_safe() {
    local root="$1" parent_device device invalid
    installer_directory_path_safe "$root" || return 1
    [[ -e "$root" ]] || return 0
    parent_device="$(stat -f %d "${root%/*}")" || return 1
    invalid="$(find -x "$root" ! -type f ! -type d -print -quit)" || return 1
    [[ -z "$invalid" ]] || return 1
    device="$(find -x "$root" -type d -exec stat -f %d {} + | LC_ALL=C sort -u)" || return 1
    [[ "$device" == "$parent_device" ]]
}

installer_read_previous_settings() {
    installer_state_clear
    if ! installer_state_read "$installer_install_dir/install-state.json" || ! installer_state_matches_target; then
        installer_state_clear
    fi
}
