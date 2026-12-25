#!/usr/bin/env bash

# Bash 3.2 has indexed arrays only. Validate every field before exposing the
# finite dispatch tables. Never evaluate a field as shell syntax.
installer_read_table() {
    local LC_ALL=C file="$1" header="$2" data row
    local field='[A-Za-z0-9._/-]+' pattern
    [[ -f "$file" && ! -L "$file" ]] || return 1
    # A successful read here means a NUL delimiter, which is forbidden.
    if IFS= read -r -d '' data < "$file"; then return 1; fi
    [[ "$data" == "$header"$'\n'*$'\n' ]] || return 1
    data=${data#*$'\n'}
    pattern="^$field"
    while [[ "$header" == *$'\t'* ]]; do
        header=${header#*$'\t'}
        pattern+=$'\t'"$field"
    done
    pattern+='$'
    rows=()
    while [[ -n "$data" ]]; do
        row=${data%%$'\n'*}
        data=${data#*$'\n'}
        [[ "$row" =~ $pattern && "$row" != *//* && "$row" != *'/../'* ]] || return 1
        rows+=("$row")
    done
}

installer_load_contract() {
    local directory="$1" LC_ALL=C row kind name value a b c d e f g index=0
    local -a rows keys
    [[ -d "$directory" && ! -L "$directory" ]] || return 1
    installer_read_table "$directory/options.tsv" $'kind\tname\tcanonical\tarity\tvalue_kind' || return 1
    keys=(--help -h --host --base-dir --instructions-dir --response-language --global-instructions --non-interactive --dry-run --verbose)
    [[ ${#rows[@]} == ${#keys[@]} ]] || return 1
    installer_options=()
    for row in "${rows[@]}"; do
        IFS=$'\t' read -r kind name a b c <<< "$row"
        [[ "$kind" == option && "$name" == "${keys[index]}" ]] || return 1
        case "$name" in
            -h) [[ "$a" == --help ]] || return 1 ;;
            *) [[ "$a" == "$name" ]] || return 1 ;;
        esac
        case "$name:$b:$c" in
            --help:0:none|-h:0:none|--non-interactive:0:none|--dry-run:0:none|--verbose:0:none) ;;
            --host:1:host|--base-dir:1:path|--instructions-dir:1:path|--response-language:1:language|--global-instructions:1:yes_no) ;;
            *) return 1 ;;
        esac
        installer_options+=("$name:$a:$b:$c")
        index=$((index+1))
    done

    installer_read_table "$directory/identity.tsv" $'host\troot_parent\tglobal_parent\tglobal_file' || return 1
    [[ ${#rows[@]} == 2 ]] || return 1
    installer_hosts=()
    installer_parents=()
    installer_global_parents=()
    installer_global_files=()
    for row in "${rows[@]}"; do
        IFS=$'\t' read -r name a b c <<< "$row"
        [[ "$b" == ".$name" ]] || return 1
        case "${#installer_hosts[@]}:$name" in
            0:codex) [[ "$a" == .agents && "$c" == AGENTS.md ]] || return 1 ;;
            1:claude) [[ "$a" == "$b" && "$c" == CLAUDE.md ]] || return 1 ;;
            *) return 1 ;;
        esac
        installer_hosts+=("$name")
        installer_parents+=("$a")
        installer_global_parents+=("$b")
        installer_global_files+=("$c")
    done

    installer_read_table "$directory/resources.tsv" $'component\tsource_kind\tsource_path\tscope\trelative_path\tmanifest_kind\tparticipant' || return 1
    keys=(work tooling shared work-cli skill-cli host-work host-tooling global)
    [[ ${#rows[@]} == ${#keys[@]} ]] || return 1
    index=0
    installer_trees=()
    installer_entries=()
    installer_binaries=()
    for row in "${rows[@]}"; do
        IFS=$'\t' read -r name kind a b c d e <<< "$row"
        [[ "$name" == "${keys[index]}" ]] || return 1
        case "$kind:$b:$d:$e" in
            skill_tree:install:tree:root)
                [[ "$a" == "skills/$name" && "$a" == "$c" && "$name" != *-* && "$name" != global ]] || return 1
                installer_trees+=("$c") ;;
            binary:install:file:root)
                [[ "$name" == *-cli && "$a" == "bin/${name%-cli}" && "$a" == "$c" ]] || return 1
                installer_binaries+=("$c") ;;
            entry_template:host:file:host-*)
                [[ "$name" == host-* && "$e" == "$name" && "$a" == "skills/${name#host-}/SKILL.md" && "$c" == "host-$a" ]] || return 1
                installer_entries+=("$c") ;;
            global_template:global:file:global)
                [[ "$name" == global && "$a" == instructions/global-instructions.md && "$c" == "$name" ]] || return 1
                installer_global_template="$a"
                installer_global_prefix="$c" ;;
            *) return 1 ;;
        esac
        index=$((index+1))
    done

    installer_read_table "$directory/state.tsv" $'kind\tname\tvalue' || return 1
    keys=(host version rust_workspace_version base_dir global_instructions_dir response_language status files path sha256
          state-file status language-default language-max-utf8-bytes)
    [[ ${#rows[@]} == 24 ]] || return 1
    index=0
    installer_state_keys=()
    installer_file_keys=()
    installer_trim=''
    installer_reject=''
    for row in "${rows[@]}"; do
        IFS=$'\t' read -r kind name value <<< "$row"
        if (( index < 14 )); then
            [[ "$name" == "${keys[index]}" ]] || return 1
            if (( index < 8 )); then [[ "$kind" == root-field ]] || return 1
            elif (( index < 10 )); then [[ "$kind" == file-field ]] || return 1
            else [[ "$kind" == constant ]] || return 1; fi
            case "$kind:$name:$value" in
                root-field:host:host|root-field:version:version|root-field:rust_workspace_version:version|root-field:base_dir:absolute-path|\
                root-field:global_instructions_dir:nullable-path|root-field:response_language:language|root-field:status:status|root-field:files:manifest)
                    installer_state_keys+=("$name") ;;
                file-field:path:relative-path|file-field:sha256:sha256) installer_file_keys+=("$name") ;;
                constant:state-file:install-state.json) installer_state_file="$value" ;;
                constant:status:installed) installer_status="$value" ;;
                constant:language-default:auto) installer_language_default="$value" ;;
                constant:language-max-utf8-bytes:256) installer_language_limit="$value" ;;
                *) return 1 ;;
            esac
        else
            if (( index < 21 )); then [[ "$kind" == language-trim ]] || return 1
            else [[ "$kind" == language-reject ]] || return 1; fi
            [[ "$name" =~ ^[0-9A-F]{4}$ && "$value" =~ ^[0-9A-F]{4}$ ]] || return 1
            case "$kind" in
                language-trim) installer_trim+="$name-$value," ;;
                language-reject) installer_reject+="$name-$value," ;;
                *) return 1 ;;
            esac
        fi
        index=$((index+1))
    done
    [[ ${#installer_state_keys[@]} == 8 && ${#installer_file_keys[@]} == 2 &&
       "$installer_trim" == 0020-0020,00A0-00A0,1680-1680,2000-200A,202F-202F,205F-205F,3000-3000, &&
       "$installer_reject" == 0000-001F,007F-009F,2028-2029, ]] || return 1

    installer_read_table "$directory/transaction.tsv" $'kind\tname\tclassification\tordinal' || return 1
    keys=(root host-work host-tooling global basename format marker plan temporary created staged backup fingerprints
          prepare apply verify commit after-commit publish cleanup uncommitted committed)
    [[ ${#rows[@]} == ${#keys[@]} ]] || return 1
    index=0
    installer_participants=()
    installer_phases=()
    for row in "${rows[@]}"; do
        IFS=$'\t' read -r kind name a b <<< "$row"
        [[ "$name" == "${keys[index]}" ]] || return 1
        if (( index < 4 )); then [[ "$kind" == participant ]] || return 1
        elif (( index < 13 )); then [[ "$kind" == journal ]] || return 1
        elif (( index < 20 )); then [[ "$kind" == phase ]] || return 1
        else [[ "$kind" == recovery ]] || return 1; fi
        case "$kind:$name:$a:$b" in
            participant:root:directory:1|participant:host-work:directory:2|participant:host-tooling:directory:3)
                installer_participants+=("$name") ;;
            participant:global:external-copy:4) installer_external="$name" ;;
            journal:basename:.agent-work-kit-txn:-) installer_tx_basename="$a" ;;
            journal:format:host-directory-v3:-) installer_tx_format="$a" ;;
            journal:marker:committed:-) installer_tx_marker="$a" ;;
            journal:temporary:plan.tmp:-) installer_tx_temporary="$a" ;;
            journal:plan:plan:-|journal:created:created:-|journal:staged:staged:-|journal:backup:backup:-|journal:fingerprints:fingerprints:-)
                [[ "$name" == "$a" ]] || return 1 ;;
            phase:*:-:*) [[ "$b" == "$((index-12))" ]] || return 1; installer_phases+=("$name") ;;
            recovery:uncommitted:rollback:-) installer_rollback="$a" ;;
            recovery:committed:finish:-) installer_finish="$a" ;;
            *) return 1 ;;
        esac
        index=$((index+1))
    done
    [[ ${#installer_phases[@]} == 7 ]] || return 1

    installer_read_table "$directory/global-policy.tsv" $'enabled\tinteractive\ttarget\taction' || return 1
    keys=(0:0:not-inspected 0:1:not-inspected)
    for a in 0 1; do
        for b in absent identical owned-different unknown-different unsafe; do keys+=("1:$a:$b"); done
    done
    [[ ${#rows[@]} == ${#keys[@]} ]] || return 1
    index=0
    installer_policy=()
    for row in "${rows[@]}"; do
        IFS=$'\t' read -r a b c d <<< "$row"
        [[ "$a:$b:$c" == "${keys[index]}" ]] || return 1
        case "$b:$c:$d" in
            *:not-inspected:skip|*:absent:install|*:identical:unchanged|*:owned-different:replace|0:unknown-different:skip|1:unknown-different:confirm|*:unsafe:reject) ;;
            *) return 1 ;;
        esac
        installer_policy+=("$a:$b:$c:$d")
        index=$((index+1))
    done
}

installer_host_index() {
    case "$1" in
        "${installer_hosts[0]}") printf 0 ;;
        "${installer_hosts[1]}") printf 1 ;;
        *) return 1 ;;
    esac
}
