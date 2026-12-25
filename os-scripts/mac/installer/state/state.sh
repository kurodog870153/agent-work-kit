#!/usr/bin/env bash

# One authoritative State, strict semantic validation; no legacy schema or migration.
installer_version_valid() { [[ "$1" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; }
installer_path_valid() { [[ "$1" == /* && "$1" != *[[:cntrl:]\"\\]* ]]; }
installer_relative_valid() { [[ "$1" =~ ^[A-Za-z0-9._/-]+$ && "/$1/" != *'/../'* && "/$1/" != *'/./'* && "$1" != /* && "$1" != */ && "$1" != *//* ]]; }

installer_sha256() {
    local digest
    digest="$(shasum -a 256 -- "$1")" || return 1
    printf '%s\n' "${digest%% *}"
}

installer_state_clear() {
    installer_state_host=''
    installer_state_version=''
    installer_state_rust_version=''
    installer_state_base_dir=''
    installer_state_global_dir=''
    installer_state_response_language=''
    installer_state_files=()
}

# Decode using the macOS system JavaScript engine; no third-party parser or installed CLI.
# JSON.parse alone silently accepts repeated keys, so check decoded keys in each object.
installer_state_decode() {
    /usr/bin/osascript -l JavaScript - "$@" "${installer_state_keys[*]}" "${installer_file_keys[*]}" "${installer_hosts[*]}" \
        "$installer_status" "$installer_trim" "$installer_reject" "$installer_language_limit" "$installer_language_default" 3<&0 <<'JXA'
ObjC.import('Foundation');
function characterClass(ranges) {
    return '[' + ranges.slice(0, -1).split(',').map(function (range) {
        return '\\u' + range.replace('-', '-\\u');
    }).join('') + ']';
}
function normalizeLanguage(value, argv) {
    if (typeof value !== 'string' || new RegExp(characterClass(argv[6])).test(value)) {
        throw new Error('invalid response language');
    }
    var trim = characterClass(argv[5]);
    value = value.replace(new RegExp('^' + trim + '+|' + trim + '+$', 'g'), '');
    if (encodeURIComponent(value).replace(/%[0-9A-F]{2}/g, 'x').length > Number(argv[7])) {
        throw new Error('response language exceeds ' + argv[7] + ' UTF-8 bytes');
    }
    return /^[aA][uU][tT][oO]$/.test(value) ? argv[8] : value;
}
function exactKeys(value, keys) {
    return value !== null && typeof value === 'object' && !Array.isArray(value) &&
        Object.keys(value).length === keys.length &&
        keys.every(function (key) { return Object.prototype.hasOwnProperty.call(value, key); });
}
function rejectDuplicates(text) {
    var tokens = /"(?:[^"\\]|\\.)*"|[{}\[\]:,]/g, stack = [], match;
    while ((match = tokens.exec(text)) !== null) {
        var token = match[0];
        if (token === '{') stack.push([]);
        else if (token === '[') stack.push(null);
        else if (token === '}' || token === ']') stack.pop();
        else if (token[0] === '"' && /^[ \t\r\n]*:/.test(text.slice(tokens.lastIndex))) {
            var keys = stack[stack.length - 1], key = JSON.parse(token);
            if (!keys || keys.indexOf(key) !== -1) throw new Error('duplicate JSON key');
            keys.push(key);
        }
    }
}
function run(argv) {
    if (argv[0] === 'language') {
        var input = $.NSFileHandle.alloc.initWithFileDescriptor(3);
        var data = input.readDataToEndOfFile;
        var raw = ObjC.unwrap($.NSString.alloc.initWithDataEncoding(data, $.NSUTF8StringEncoding));
        if (typeof raw !== 'string' || raw[0] !== '.') throw new Error('invalid response language encoding');
        var language = normalizeLanguage(raw.slice(1), argv);
        return language + '\t' + JSON.stringify(language);
    }
    var text = ObjC.unwrap($.NSString.stringWithContentsOfFileEncodingError(argv[0], $.NSUTF8StringEncoding, null));
    if (typeof text !== 'string') throw new Error('invalid state encoding');
    var state = JSON.parse(text);
    rejectDuplicates(text);
    if (!exactKeys(state, argv[1].split(' ')) ||
        argv[3].split(' ').indexOf(state.host) < 0 || state.status !== argv[4] ||
        !Array.isArray(state.files) || state.files.length === 0) throw new Error('invalid state structure');
    function safeString(value) {
        return typeof value === 'string' && value.length > 0 && !/[\u0000-\u001f\u007f]/.test(value);
    }
    if (![state.version, state.rust_workspace_version, state.base_dir].every(safeString) ||
        (state.global_instructions_dir !== null && (!safeString(state.global_instructions_dir) || state.global_instructions_dir[0] !== '/'))) throw new Error('invalid state fields');
    if (!state.response_language || normalizeLanguage(state.response_language, argv) !== state.response_language) throw new Error('invalid state response language');
    var result = [state.host, state.version, state.rust_workspace_version, state.base_dir,
        state.global_instructions_dir === null ? '-' : state.global_instructions_dir, state.response_language];
    state.files.forEach(function (file) {
        if (!exactKeys(file, argv[2].split(' ')) || !safeString(file.path) || !safeString(file.sha256) ||
            !/^[A-Za-z0-9._/-]+$/.test(file.path) || !/^[0-9a-f]{64}$/.test(file.sha256)) throw new Error('invalid file record');
        result.push(file.sha256 + '  ' + file.path);
    });
    // Tab is excluded from all accepted values; avoid Apple event newline conversion.
    return result.join('\t');
}
JXA
}

installer_state_language() {
    # A leading UTF-8 BOM in the value is data. Prefix the stream before decoding it.
    printf '.%s' "$1" | installer_state_decode language
}

installer_state_read() {
    local file="$1" parsed line index count hash relative seen="|" global_count=0 global_name
    local re_entry='^([0-9a-f]{64})  ([A-Za-z0-9._/-]+)$'
    local -a lines=() entries=()
    installer_state_clear
    [[ -f "$file" && ! -L "$file" ]] || return 1
    parsed="$(installer_state_decode "$file")" || return 1
    while IFS= read -r line; do lines+=("$line"); done <<< "$(printf '%s' "$parsed" | tr '\t' '\n')"
    count=${#lines[@]}
    (( count >= 8 )) || return 1
    installer_version_valid "${lines[1]}" && installer_version_valid "${lines[2]}" || return 1
    installer_derive_install_dir "${lines[3]}" "${lines[0]}" >/dev/null || return 1
    [[ "${lines[4]}" == '-' ]] || installer_path_valid "${lines[4]}" || return 1
    local host_index
    host_index="$(installer_host_index "${lines[0]}")" || return 1
    global_name="${installer_global_files[host_index]}"
    for ((index=6; index<count; index++)); do
        [[ "${lines[index]}" =~ $re_entry ]] || return 1
        hash="${BASH_REMATCH[1]}"; relative="${BASH_REMATCH[2]}"
        installer_relative_valid "$relative" || return 1
        [[ "$seen" != *"|$relative|"* ]] || return 1
        seen="$seen$relative|"
        case "$relative" in
            "${installer_trees[0]}"/*|"${installer_trees[1]}"/*|"${installer_trees[2]}"/*|bin/*|"${installer_entries[0]}"|"${installer_entries[1]}") ;;
            "$installer_global_prefix/$global_name") global_count=$((global_count + 1)) ;;
            *) return 1 ;;
        esac
        entries+=("$hash  $relative")
    done
    if [[ "${lines[4]}" != '-' ]]; then [[ "$global_count" == 1 ]] || return 1
    else [[ "$global_count" == 0 ]] || return 1; fi
    [[ "$seen" == *"|${installer_entries[0]}|"* && "$seen" == *"|${installer_entries[1]}|"* ]] || return 1
    installer_state_host="${lines[0]}"
    installer_state_version="${lines[1]}"
    installer_state_rust_version="${lines[2]}"
    installer_state_base_dir="${lines[3]}"
    if [[ "${lines[4]}" != '-' ]]; then installer_state_global_dir="${lines[4]}"; fi
    installer_state_response_language="${lines[5]}"
    installer_state_files=("${entries[@]}")
}

# installer_state_write FILE HOST VERSION RUST_VERSION BASE_DIR GLOBAL_DIR_OR_EMPTY LANGUAGE_JSON ENTRY...
installer_state_write() {
    local file="$1" host="$2" version="$3" rust="$4" base="$5" global="$6" language_json="$7" entry sorted index=0 total
    shift 7
    total=$#
    (( total > 0 )) || return 1
    sorted="$(printf '%s\n' "$@" | LC_ALL=C sort -k2,2)" || return 1
    {
        printf '{\n  "host": "%s",\n  "version": "%s",\n  "rust_workspace_version": "%s",\n' "$host" "$version" "$rust"
        printf '  "base_dir": "%s",\n' "$base"
        if [[ -n "$global" ]]; then printf '  "global_instructions_dir": "%s",\n' "$global"
        else printf '  "global_instructions_dir": null,\n'; fi
        printf '  "response_language": %s,\n' "$language_json"
        printf '  "status": "%s",\n  "files": [\n' "$installer_status"
        while IFS= read -r entry; do
            index=$((index + 1))
            printf '    {\n      "path": "%s",\n      "sha256": "%s"\n    }' "${entry#*  }" "${entry%%  *}"
            if (( index < total )); then printf ',\n'; else printf '\n'; fi
        done <<< "$sorted"
        printf '  ]\n}\n'
    } > "$file"
}

# Exact SHA-256 manifest of managed Skills and CLI files; never scan the Host Skills parent.
installer_actual_manifest() {
    local install="$1" host_entries="${2:-$installer_host_skills_dir}" name dir file relative source="$1/skills"
    local unexpected
    installer_directory_path_safe "$install" && installer_directory_path_safe "$source" || return 1
    unexpected="$(find "$install" -mindepth 1 -maxdepth 1 ! -name skills ! -name bin ! -name "$installer_state_file" -print -quit)" || return 1
    [[ -z "$unexpected" ]] || return 1
    unexpected="$(find "$source" -mindepth 1 -maxdepth 1 ! -name work ! -name tooling ! -name shared -print -quit)" || return 1
    [[ -z "$unexpected" ]] || return 1
    for file in "$source/work/instructions/instructions.md" "$source/tooling/instructions/instructions.md" "$source/shared/bootstrap.md" "$install/bin/work" "$install/bin/skill"; do
        [[ -f "$file" && ! -L "$file" ]] || return 1
    done
    for name in work tooling shared; do
        dir="$source/$name"
        [[ -e "$dir" || -L "$dir" ]] || continue
        [[ -d "$dir" && ! -L "$dir" ]] || return 1
        while IFS= read -r -d '' file; do
            [[ -f "$file" && ! -L "$file" ]] || return 1
            relative="${file#"$install"/}"
            installer_relative_valid "$relative" || return 1
            [[ "$relative" != skills/*/SKILL.md ]] || return 1
            local digest
            digest="$(installer_sha256 "$file")" || return 1
            printf '%s  %s\n' "$digest" "$relative"
        done < <(find "$dir" -type f -print0)
        [[ -z "$(find "$dir" ! -type f ! -type d -print -quit)" ]] || return 1
    done
    local entry_index=0
    for name in work tooling; do
        dir="$host_entries/$name"
        [[ "$host_entries" == "$installer_host_skills_dir" ]] || dir="$host_entries/host-$name"
        installer_directory_path_safe "$dir" && [[ -d "$dir" ]] || return 1
        file="$dir/SKILL.md"
        unexpected="$(find "$dir" -mindepth 1 ! -path "$file" -print -quit)" || return 1
        [[ -z "$unexpected" ]] || return 1
        [[ -f "$file" && ! -L "$file" ]] || return 1
        local digest
        digest="$(installer_sha256 "$file")" || return 1
        printf '%s  %s\n' "$digest" "${installer_entries[entry_index]}"
        entry_index=$((entry_index+1))
    done
    dir="$install/bin"
    if [[ -e "$dir" || -L "$dir" ]]; then
        [[ -d "$dir" && ! -L "$dir" ]] || return 1
        while IFS= read -r -d '' file; do
            [[ -f "$file" && ! -L "$file" ]] || return 1
            relative="${file#"$install"/}"
            installer_relative_valid "$relative" || return 1
            local digest
            digest="$(installer_sha256 "$file")" || return 1
            printf '%s  %s\n' "$digest" "$relative"
        done < <(find "$dir" -type f -print0)
        [[ -z "$(find "$dir" ! -type f ! -type d -print -quit)" ]] || return 1
    fi
}

# installer_manifest_matches INSTALL_DIR ENTRY...; Global Instructions are verified independently.
installer_manifest_matches() {
    local install="$1" expected actual
    shift
    expected="$(printf '%s\n' "$@" | grep -v '^[0-9a-f]\{64\}  global/' | LC_ALL=C sort)" || true
    actual="$(installer_actual_manifest "$install")" || return 1
    actual="$(printf '%s\n' "$actual" | LC_ALL=C sort)"
    [[ "$expected" == "$actual" ]]
}
