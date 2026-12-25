#!/usr/bin/env bash

# installer_global_plan DESIRED_SHA TARGET ENABLED NON_INTERACTIVE PREVIOUS_SHA
# Sets installer_global_action to skip, install, unchanged, replace or confirm; fails on unsafe targets.
# A target whose bytes equal the previously installed copy is still ours and may be replaced.
installer_global_plan() {
    local desired="$1" target="$2" enabled="$3" non_interactive="$4" previous="$5"
    installer_global_action=skip
    installer_global_source_sha=''
    installer_global_target_sha=''
    local target_class=not-inspected row interactive=$((1-non_interactive))
    if [[ "$enabled" == 1 ]]; then
        [[ "$desired" =~ ^[0-9a-f]{64}$ ]] || return 1
        installer_global_source_sha="$desired"
        if [[ ! -e "$target" && ! -L "$target" ]]; then target_class=absent
        elif [[ ! -f "$target" || -L "$target" ]]; then target_class=unsafe
        else
            installer_global_target_sha="$(installer_sha256 "$target")" || return 1
            if [[ "$desired" == "$installer_global_target_sha" ]]; then target_class=identical
            elif [[ -n "$previous" && "$installer_global_target_sha" == "$previous" ]]; then target_class=owned-different
            else target_class=unknown-different; fi
        fi
    fi
    for row in "${installer_policy[@]}"; do
        if [[ "${row%:*}" == "$enabled:$interactive:$target_class" ]]; then
            installer_global_action="${row##*:}"
            [[ "$installer_global_action" != reject ]]
            return
        fi
    done
    return 1
}
