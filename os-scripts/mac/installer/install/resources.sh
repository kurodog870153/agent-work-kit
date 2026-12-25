#!/usr/bin/env bash

installer_render_global() {
    local source="$1" language="$2" line literal count=0
    local marker='{{RESPONSE_LANGUAGE}}'
    [[ -f "$source" && ! -L "$source" ]] || return 1
    # Escape ASCII punctuation so the preference stays a literal Markdown paragraph.
    literal="$(printf '%s\n' "$language" | LC_ALL=C sed 's/[[:punct:]]/\\&/g')" || return 1
    while IFS= read -r line; do
        if [[ "$line" == "$marker" ]]; then
            count=$((count + 1))
            printf '%s\n' "$literal" || return 1
        elif [[ "$line" == *"$marker"* ]]; then
            return 1
        else
            printf '%s\n' "$line" || return 1
        fi
    done < "$source"
    [[ -z "$line" && "$count" == 1 ]]
}

installer_release_field() {
    local lines
    lines="$(sed -n "s/^  \"$2\": \"\([^\"]*\)\",\{0,1\}\$/\1/p" "$1")" || return 1
    [[ -n "$lines" && "$lines" != *$'\n'* ]] || return 1
    printf '%s\n' "$lines"
}

installer_binary_in_use() {
    local path="$1" pids lsof_bin
    [[ -f "$path" ]] || return 1
    # macOS ships lsof in /usr/sbin, which a minimal PATH may omit.
    lsof_bin="$(command -v lsof 2>/dev/null)" || lsof_bin=/usr/sbin/lsof
    [[ -x "$lsof_bin" ]] || { installer_fail 'lsof is required to check installed binaries'; return 0; }
    pids="$("$lsof_bin" -t -- "$path" 2>/dev/null)" || return 1
    [[ -n "$pids" ]]
}

# Render the existing entry template. Paths are JSON strings; macOS path validation
# excludes characters requiring JSON escaping.
installer_render_entry() {
    local name="$1" output="$2" line key value seen=' ' count=0
    while IFS= read -r line || [[ -n "$line" ]]; do
        case "$line" in
            '- Shared Bootstrap: {{SHARED_BOOTSTRAP}}') key=shared; value="$installer_skills_dir/shared/bootstrap.md" ;;
            '- Skill Root: {{SKILL_ROOT}}') key=root; value="$installer_skills_dir/$name/instructions/instructions.md" ;;
            '- Work CLI: {{WORK_CLI}}') [[ "$name" == work ]] || return 1; key=work; value="$installer_install_dir/bin/work" ;;
            '- Skill CLI: {{SKILL_CLI}}') key=skill; value="$installer_install_dir/bin/skill" ;;
            '- Skill CLI --install: {{SKILL_INSTALL}}') key=install; value="$installer_skills_dir" ;;
            '- Installation State: {{INSTALL_STATE}}') key=state; value="$installer_install_dir/$installer_state_file" ;;
            *'{{'*|*'}}'*) return 1 ;;
            *) printf '%s\n' "$line" || return 1; continue ;;
        esac
        [[ "$seen" != *" $key "* ]] && installer_path_valid "$value" || return 1
        seen+="$key "; count=$((count+1))
        printf '%s "%s"\n' "${line%% \{\{*}" "$value" || return 1
    done < "$installer_root/skills/$name/SKILL.md" > "$output"
    if [[ "$name" == work ]]; then [[ "$count" == 6 ]]; else [[ "$count" == 5 ]]; fi
}

# Copies the verified sources into the transaction. Shared is copied once and used by both Skills.
installer_stage_payload() {
    local name stage="$installer_tx/staged"
    mkdir -p -- "$stage/root/skills" "$stage/root/bin" "$stage/host-work" "$stage/host-tooling" || return 1
    for name in "${installer_trees[@]}"; do
        cp -R -- "$installer_root/$name" "$stage/root/$name" || return 1
    done
    for name in "${installer_entries[@]}"; do
        name=${name#host-skills/}
        name=${name%/SKILL.md}
        installer_render_entry "$name" "$stage/host-$name/SKILL.md" || return 1
        rm -- "$stage/root/skills/$name/SKILL.md" || return 1
    done
    cp -- "$installer_work_binary" "$stage/root/${installer_binaries[0]}" || return 1
    cp -- "$installer_skill_binary" "$stage/root/${installer_binaries[1]}" || return 1
    chmod 755 "$stage/root/bin/work" "$stage/root/bin/skill" || return 1
    if [[ "$installer_global_action" == install || "$installer_global_action" == replace ]]; then
        printf '%s' "$installer_global_bytes" > "$installer_tx/staged/global" || return 1
    fi
}

# Expected entries of the new installation: managed files plus the Global Instructions copy it owns.
installer_build_manifest() {
    local line manifest binary
    installer_new_files=()
    for binary in work skill; do
        local source="$installer_work_binary"
        [[ "$binary" != skill ]] || source="$installer_skill_binary"
        cmp -s "$source" "$installer_tx/staged/root/bin/$binary" || return 1
    done
    if [[ "$installer_global_action" == install || "$installer_global_action" == replace ]]; then
        [[ "$(installer_sha256 "$installer_tx/staged/global")" == "$installer_global_source_sha" ]] || return 1
    fi
    manifest="$(installer_actual_manifest "$installer_tx/staged/root" "$installer_tx/staged" | LC_ALL=C sort)" || return 1
    while IFS= read -r line; do installer_new_files+=("$line"); done <<< "$manifest"
    (( ${#installer_new_files[@]} > 0 )) || return 1
    if [[ -n "$installer_global_dir" ]]; then
        installer_new_files+=("$installer_global_source_sha  $installer_global_prefix/${installer_global_target##*/}")
    fi
}

# Checks the installed result: exact managed content, runnable binaries and the Global Instructions copy.
installer_verify_installation() {
    local name
    installer_manifest_matches "$installer_install_dir" "${installer_new_files[@]}" || return 1
    for name in work skill; do
        "$installer_install_dir/bin/$name" --help >/dev/null 2>&1 || return 1
    done
    if [[ -n "$installer_global_dir" ]]; then
        [[ -f "$installer_global_target" && ! -L "$installer_global_target" &&
           "$(installer_sha256 "$installer_global_target")" == "$installer_global_source_sha" ]] || return 1
    fi
}
