Set-StrictMode -Version Latest

function Read-InstallerTable {
    param([string] $Path, [string] $Header)
    $item = Get-Item -LiteralPath $Path -Force -ErrorAction Stop
    if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Unsafe installer contract: $Path"
    }
    $data = [Text.UTF8Encoding]::new($false, $true).GetString([IO.File]::ReadAllBytes($Path))
    $lines = $data.Split([char]10)
    $columns = $Header.Split([char]9).Count
    if (-not [string]::Equals($lines[0], $Header, [StringComparison]::Ordinal) -or $lines[-1].Length -ne 0 -or $lines.Count -lt 3) {
        throw "Invalid installer contract header or ending: $Path"
    }
    for ($index = 1; $index -lt $lines.Count - 1; $index++) {
        $fields = $lines[$index].Split([char]9)
        if ($fields.Count -ne $columns -or $lines[$index] -cnotmatch '\A[A-Za-z0-9._/\t-]+\z') {
            throw "Invalid installer contract fields: $Path"
        }
        foreach ($field in $fields) {
            if ($field -cmatch '(?:\A|/)\.{0,2}(?:/|\z)' -or $field.Length -eq 0) { throw "Invalid installer contract path: $Path" }
        }
        ,$fields
    }
}

function Import-InstallerContract {
    param([string] $Directory)
    if ((Get-Item -LiteralPath $Directory -Force -ErrorAction Stop).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Unsafe installer contract directory'
    }
    $options = @(Read-InstallerTable (Join-Path $Directory 'options.tsv') "kind`tname`tcanonical`tarity`tvalue_kind")
    $dispatch = [ordered]@{
        '--help' = 'none'; '-h' = 'none'; '--host' = 'host'; '--base-dir' = 'path'
        '--instructions-dir' = 'path'; '--response-language' = 'language'; '--global-instructions' = 'yes_no'
        '--non-interactive' = 'none'; '--dry-run' = 'none'; '--verbose' = 'none'
    }
    $names = @($dispatch.Keys)
    $catalog = [System.Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
    if ($options.Count -ne $names.Count) { throw 'Invalid installer options' }
    foreach ($row in $options) {
        $kind, $name, $canonical, $arity, $value = $row
        $alias = if ($name -ceq '-h') { '--help' } else { $name }
        if ($kind -cne 'option' -or $name -cne $names[$catalog.Count] -or $canonical -cne $alias -or
            $value -cne $dispatch[$name] -or $arity -cne [string][int]($value -cne 'none')) {
            throw 'Invalid installer options'
        }
        $catalog.Add($name, @{ canonical = $canonical; arity = [int]$arity; value_kind = $value })
    }

    $identities = @(Read-InstallerTable (Join-Path $Directory 'identity.tsv') "host`troot_parent`tglobal_parent`tglobal_file")
    $hosts = [Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
    if ($identities.Count -ne 2) { throw 'Invalid installer identity' }
    foreach ($row in $identities) {
        $name, $root, $parent, $file = $row
        if ($parent -cne ".$name" -or
            ($hosts.Count -eq 0 -and ($name -cne 'codex' -or $root -cne '.agents' -or $file -cne 'AGENTS.md')) -or
            ($hosts.Count -eq 1 -and ($name -cne 'claude' -or $root -cne $parent -or $file -cne 'CLAUDE.md'))) {
            throw 'Invalid installer identity'
        }
        $hosts.Add($name, @{ Root = $root; Parent = $parent; File = $file })
    }

    $resources = @(Read-InstallerTable (Join-Path $Directory 'resources.tsv') "component`tsource_kind`tsource_path`tscope`trelative_path`tmanifest_kind`tparticipant")
    $names = @('work','tooling','shared','work-cli','skill-cli','host-work','host-tooling','global')
    $paths = @{}
    if ($resources.Count -ne $names.Count) { throw 'Invalid installer resources' }
    foreach ($row in $resources) {
        $name, $kind, $source, $scope, $path, $manifest, $participant = $row
        if ($name -cne $names[$paths.Count]) { throw 'Invalid installer component' }
        $valid = switch -CaseSensitive ($kind) {
            'skill_tree' { $name -cin 'work','tooling','shared' -and $source -ceq "skills/$name" -and $path -ceq $source -and
                $scope -ceq 'install' -and $manifest -ceq 'tree' -and $participant -ceq 'root' }
            'binary' { $name.EndsWith('-cli') -and $source -ceq ('bin/' + $name.Substring(0, $name.Length - 4)) -and
                $path -ceq $source -and $scope -ceq 'install' -and $manifest -ceq 'file' -and $participant -ceq 'root' }
            'entry_template' { $name.StartsWith('host-') -and $source -ceq "skills/$($name.Substring(5))/SKILL.md" -and
                $path -ceq "host-$source" -and $scope -ceq 'host' -and $manifest -ceq 'file' -and $participant -ceq $name }
            'global_template' { $name -ceq 'global' -and $source -ceq 'instructions/global-instructions.md' -and
                $path -ceq $name -and $scope -ceq $name -and $manifest -ceq 'file' -and $participant -ceq $name }
            default { $false }
        }
        if (-not $valid) { throw 'Invalid installer resource mapping' }
        $paths[$name] = @{ Source = $source; Path = $path; Kind = $kind; Participant = $participant }
    }

    $state = @(Read-InstallerTable (Join-Path $Directory 'state.tsv') "kind`tname`tvalue")
    $fields = [ordered]@{
        host = 'host'; version = 'version'; rust_workspace_version = 'version'; base_dir = 'absolute-path'
        global_instructions_dir = 'nullable-path'; response_language = 'language'; status = 'status'; files = 'manifest'
    }
    $fileFields = [ordered]@{ path = 'relative-path'; sha256 = 'sha256' }
    $constants = [ordered]@{ 'state-file' = 'install-state.json'; status = 'installed'; 'language-default' = 'auto'; 'language-max-utf8-bytes' = '256' }
    $rootKeys = @()
    $fileKeys = @()
    $settings = @{}
    $ranges = @{ 'language-trim' = ''; 'language-reject' = '' }
    $kinds = @('root-field') * 8 + @('file-field') * 2 + @('constant') * 4 + @('language-trim') * 7 + @('language-reject') * 3
    if (($state | ForEach-Object { $_[0] }) -join ',' -cne ($kinds -join ',')) { throw 'Invalid State field order' }
    foreach ($row in $state) {
        $kind, $name, $value = $row
        switch -CaseSensitive ($kind) {
            'root-field' {
                if ($name -cne @($fields.Keys)[$rootKeys.Count] -or $value -cne $fields[$name]) { throw 'Invalid State field' }
                $rootKeys += $name
            }
            'file-field' {
                if ($name -cne @($fileFields.Keys)[$fileKeys.Count] -or $value -cne $fileFields[$name]) { throw 'Invalid file field' }
                $fileKeys += $name
            }
            'constant' {
                if ($name -cne @($constants.Keys)[$settings.Count] -or $value -cne $constants[$name]) { throw 'Invalid State constant' }
                $settings[$name] = $value
            }
            { $_ -cin 'language-trim','language-reject' } {
                if ($name -cnotmatch '\A[0-9A-F]{4}\z' -or $value -cnotmatch '\A[0-9A-F]{4}\z') { throw 'Invalid language range' }
                $ranges[$kind] += "\u$name-\u$value"
            }
            default { throw 'Invalid installer State schema' }
        }
    }
    if ($rootKeys.Count -ne $fields.Count -or $fileKeys.Count -ne $fileFields.Count -or $settings.Count -ne $constants.Count -or
        $ranges['language-trim'] -cne '\u0020-\u0020\u00A0-\u00A0\u1680-\u1680\u2000-\u200A\u202F-\u202F\u205F-\u205F\u3000-\u3000' -or
        $ranges['language-reject'] -cne '\u0000-\u001F\u007F-\u009F\u2028-\u2029') { throw 'Invalid State language rules' }

    $transaction = @(Read-InstallerTable (Join-Path $Directory 'transaction.tsv') "kind`tname`tclassification`tordinal")
    $journal = [ordered]@{
        basename = '.agent-work-kit-txn'; format = 'host-directory-v3'; marker = 'committed'; plan = 'plan'
        temporary = 'plan.tmp'; created = 'created'; staged = 'staged'; backup = 'backup'; fingerprints = 'fingerprints'
    }
    $participants = @('root','host-work','host-tooling','global')
    $phases = @('prepare','apply','verify','commit','after-commit','publish','cleanup')
    $required = @()
    $layout = @{}
    $stages = @()
    $recovery = @{}
    $kinds = @('participant') * 4 + @('journal') * 9 + @('phase') * 7 + @('recovery') * 2
    if (($transaction | ForEach-Object { $_[0] }) -join ',' -cne ($kinds -join ',')) { throw 'Invalid transaction order' }
    foreach ($row in $transaction) {
        $kind, $name, $classification, $ordinal = $row
        switch -CaseSensitive ($kind) {
            'participant' {
                if ($name -cne $participants[$required.Count] -or $ordinal -cne [string]($required.Count + 1)) { throw 'Invalid participant' }
                if ($name -ceq 'global') {
                    if ($classification -cne 'external-copy') { throw 'Invalid external participant' }
                    $external = $name
                } else {
                    if ($classification -cne 'directory') { throw 'Invalid directory participant' }
                    $required += $name
                }
            }
            'journal' {
                if ($name -cne @($journal.Keys)[$layout.Count] -or $classification -cne $journal[$name] -or $ordinal -cne '-') {
                    throw 'Invalid journal layout'
                }
                $layout[$name] = $classification
            }
            'phase' {
                if ($name -cne $phases[$stages.Count] -or $classification -cne '-' -or $ordinal -cne [string]($stages.Count + 1)) {
                    throw 'Invalid transaction stage'
                }
                $stages += $name
            }
            'recovery' {
                if ($ordinal -cne '-' -or ($recovery.Count -eq 0 -and ($name -cne 'uncommitted' -or $classification -cne 'rollback')) -or
                    ($recovery.Count -eq 1 -and ($name -cne 'committed' -or $classification -cne 'finish'))) { throw 'Invalid recovery rule' }
                $recovery.Add($name, $classification)
            }
            default { throw 'Invalid installer transaction' }
        }
    }
    if ($required.Count -ne 3 -or $external -cne 'global' -or $layout.Count -ne $journal.Count -or
        $stages.Count -ne $phases.Count -or $recovery.Count -ne 2) { throw 'Incomplete installer transaction' }

    $policy = @(Read-InstallerTable (Join-Path $Directory 'global-policy.tsv') "enabled`tinteractive`ttarget`taction")
    $keys = @('0:0:not-inspected', '0:1:not-inspected')
    foreach ($interactive in 0,1) {
        foreach ($target in 'absent','identical','owned-different','unknown-different','unsafe') {
            $keys += "1:${interactive}:$target"
        }
    }
    $actions = @{}
    if ($policy.Count -ne $keys.Count) { throw 'Incomplete Global policy' }
    foreach ($row in $policy) {
        $enabled, $interactive, $target, $action = $row
        $key = "${enabled}:${interactive}:$target"
        if ($key -cne $keys[$actions.Count]) { throw 'Invalid Global policy key' }
        $expected = switch -CaseSensitive ($target) {
            'not-inspected' { 'skip' }
            'absent' { 'install' }
            'identical' { 'unchanged' }
            'owned-different' { 'replace' }
            'unknown-different' { if ($interactive -ceq '1') { 'confirm' } else { 'skip' } }
            'unsafe' { 'reject' }
        }
        if ($action -cne $expected) { throw 'Invalid Global policy action' }
        $actions.Add($key, $action)
    }
    $script:InstallerContract = @{
        Options = $catalog; Hosts = $hosts; Resources = $paths; RootKeys = $rootKeys; FileKeys = $fileKeys
        State = $settings; Ranges = $ranges; Required = $required; External = $external; Journal = $layout
        Phases = $stages; Recovery = $recovery; Policy = $actions
    }
}
