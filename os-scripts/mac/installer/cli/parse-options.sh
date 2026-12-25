#!/usr/bin/env bash

# Parsing never reads stdin or writes files.
installer_cli_usage() {
    cat <<'USAGE'
Usage: install-agent-work-kit-from-{source,package}.command [options]
  --host codex|claude
  --base-dir <directory>  Base for .agents/agent-work-kit or .claude/agent-work-kit (default: user home)
  --instructions-dir <directory>
  --global-instructions yes|no
  --response-language <language>
  --non-interactive
  --dry-run
  --verbose
  --help, -h
USAGE
}

installer_cli_error() {
    printf 'Error: %s. Use --help for usage.\n' "$1" >&2
    return 2
}

installer_cli_option() {
    local row
    for row in "${installer_options[@]}"; do
        if [[ "${row%%:*}" == "$1" ]]; then
            IFS=: read -r _ flag arity value_kind <<< "$row"
            return 0
        fi
    done
    return 1
}

installer_cli_parse() {
    installer_cli_action=install
    installer_cli_host=''
    installer_cli_response_language=''
    installer_cli_global_instructions=''
    installer_cli_base_dir=''
    installer_cli_instructions_dir=''
    installer_cli_non_interactive=0
    installer_cli_dry_run=0
    installer_cli_verbose=0
    local seen=, flag value arity value_kind
    while (( $# )); do
        flag="$1"
        shift
        installer_cli_option "$flag" || { installer_cli_error "unknown option $flag"; return 2; }
        [[ "$seen" != *",$flag,"* ]] || { installer_cli_error "duplicate option $flag"; return 2; }
        seen+="$flag,"
        if [[ "$arity" == 0 ]]; then
            case "$flag" in
                --help) installer_cli_action=help ;;
                --non-interactive) installer_cli_non_interactive=1 ;;
                --dry-run) installer_cli_dry_run=1 ;;
                --verbose) installer_cli_verbose=1 ;;
            esac
        else
            (( $# )) || { installer_cli_error "missing value for $flag"; return 2; }
            value="$1"
            shift
            [[ -n "$value" && "$value" != --* ]] || { installer_cli_error "missing value for $flag"; return 2; }
            case "$value_kind" in
                host)
                    installer_host_index "$value" >/dev/null || { installer_cli_error 'invalid Host'; return 2; }
                    installer_cli_host="$value" ;;
                language) installer_cli_response_language="$value" ;;
                path)
                    if [[ "$flag" == --base-dir ]]; then installer_cli_base_dir="$value"
                    else installer_cli_instructions_dir="$value"; fi ;;
                yes_no)
                    [[ "$value" == yes || "$value" == no ]] || { installer_cli_error 'invalid Global Instructions choice'; return 2; }
                    installer_cli_global_instructions="$value" ;;
            esac
        fi
    done
    [[ "$installer_cli_global_instructions" != no || -z "$installer_cli_instructions_dir" ]] || { installer_cli_error 'conflicting Global Instructions options'; return 2; }
    [[ "$installer_cli_action" != install || "$installer_cli_non_interactive" != 1 || -n "$installer_cli_host" ]] || { installer_cli_error 'missing --host'; return 2; }
    [[ "$installer_cli_action" == install || "$seen" != *',--dry-run,'* ]] || { installer_cli_error 'conflicting actions'; return 2; }
    return 0
}
