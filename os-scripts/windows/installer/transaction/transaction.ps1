Set-StrictMode -Version Latest

# One transaction covers Work, Tooling, Shared, the CLI binaries, optional Global Instructions and the install state.
# Nothing is valid until the "committed" marker exists; recovery before the marker restores every previous
# component, recovery after it only finishes the state publication. Layout matches the macOS installer:
# plan (name<TAB>had-previous<TAB>final path), created, staged/<name>, backup/<name>, committed.
function Invoke-InstallerInject {
    param([string] $Point)
    if ($env:INSTALLER_TEST_CRASH -ceq $Point) { exit 97 }
    if ($env:INSTALLER_TEST_FAILURE -ceq $Point) { throw "injected failure at $Point" }
}

function Get-InstallerTxFinal {
    param([string] $Name)
    switch -CaseSensitive ($Name) {
        'root' { return $script:InstallerInstallDir }
        { $_ -in 'host-work', 'host-tooling' } { return (Join-Path $script:InstallerHostSkillsDir ($Name.Substring(5))) }
        'state' { return (Join-Path $script:InstallerInstallDir $script:InstallerContract.State['state-file']) }
        'global' { return $script:InstallerGlobalTarget }
    }
    throw "unknown component $Name"
}

function Test-InstallerExists { param([string] $Path) return (Test-Path -LiteralPath $Path) -or ($null -ne (Get-Item -LiteralPath $Path -Force -ErrorAction SilentlyContinue)) }

function Test-InstallerExternalParticipant([string] $Name) {
    return $Name -ceq $script:InstallerContract.External
}

function Get-InstallerTreeFingerprint([string] $Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Container)) { throw "missing prepared directory: $Path" }
    $prefix = (Get-Item -LiteralPath $Path -Force).FullName.TrimEnd('\', '/')
    [string[]] $entries = @(foreach ($entry in Get-InstallerOwnedTree $Path) {
        $relative = $entry.FullName.Substring($prefix.Length)
        if ($entry.PSIsContainer) { "directory $relative" }
        else { "$(Get-InstallerFileSha256 $entry.FullName)  $relative" }
    })
    [Array]::Sort($entries, [StringComparer]::Ordinal)
    return ($entries -join "`n")
}

function Confirm-InstallerPreparedTree([string] $Name, [string] $Path) {
    $expected = [IO.File]::ReadAllText((Join-Path $script:InstallerTx "fingerprints/$Name"))
    if ((Get-InstallerTreeFingerprint $Path) -cne $expected) { throw "prepared resources were modified: $Path" }
}

function Move-InstallerDirectory([string] $From, [string] $To) {
    Get-InstallerOwnedTree $From | Out-Null
    if (-not (Test-InstallerDirectoryPathSafe (Split-Path -Parent $To)) -or (Test-InstallerExists $To)) {
        throw "unsafe transaction destination: $To"
    }
    [IO.Directory]::Move($From, $To)
}

function New-InstallerDirectories {
    param([string] $Path)
    $missing = @()
    $probe = $Path
    while (-not (Test-Path -LiteralPath $probe -PathType Container)) {
        if (Test-InstallerExists $probe) { throw "not a directory: $probe" }
        $missing += $probe
        $next = Split-Path -Path $probe -Parent
        if ([string]::IsNullOrEmpty($next) -or $next -eq $probe) { throw 'cannot resolve parent directory' }
        $probe = $next
    }
    for ($index = $missing.Count - 1; $index -ge 0; $index--) {
        New-Item -ItemType Directory -Path $missing[$index] -ErrorAction Stop | Out-Null
        $script:InstallerCreatedDirs += $missing[$index]
        if ($script:InstallerRecordCreated) { Add-InstallerTxCreated -Directories @($missing[$index]) }
    }
}

function Remove-InstallerDirectories {
    param([string[]] $Directories)
    for ($index = $Directories.Count - 1; $index -ge 0; $index--) {
        $path = $Directories[$index]
        if (-not (Test-Path -LiteralPath $path -PathType Container)) { continue }
        if (-not (Test-InstallerDirectoryPathSafe $path) -or @(Get-ChildItem -LiteralPath $path -Force).Count -gt 0) { continue }
        [IO.Directory]::Delete($path)
    }
}

function Remove-InstallerTx {
    $tx = $script:InstallerTx
    if (-not (Test-Path -LiteralPath $tx -PathType Container) -or (Test-InstallerReparse (Get-Item -LiteralPath $tx -Force))) { throw 'unsafe installation transaction' }
    Get-InstallerOwnedTree $tx | Out-Null
    Remove-Item -LiteralPath $tx -Recurse -Force -ErrorAction Stop
}

function Start-InstallerTx {
    $tx = $script:InstallerTx
    New-Item -ItemType Directory -Path $tx -ErrorAction Stop | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $tx 'staged'), (Join-Path $tx 'backup'), (Join-Path $tx 'fingerprints') -ErrorAction Stop | Out-Null
    [IO.File]::WriteAllText((Join-Path $tx 'format'), $script:InstallerContract.Journal.format, [Text.UTF8Encoding]::new($false))
    Add-InstallerTxCreated -Directories $script:InstallerCreatedDirs -Reset
}

function Add-InstallerTxCreated {
    param([string[]] $Directories, [switch] $Reset)
    $path = Join-Path $script:InstallerTx 'created'
    $text = (@($Directories) | ForEach-Object { "$_`n" }) -join ''
    if ($Reset) { [IO.File]::WriteAllText($path, $text, [Text.UTF8Encoding]::new($false)) }
    else { [IO.File]::AppendAllText($path, $text, [Text.UTF8Encoding]::new($false)) }
}

function Write-InstallerTxPlan {
    param([string[]] $Names)
    $lines = foreach ($name in $Names) {
        $final = Get-InstallerTxFinal $name
        if (Test-InstallerExternalParticipant $name) {
            if (Test-InstallerExists "$final.agent-work-kit-tmp") { throw "transaction temporary file is occupied: $final" }
        } else {
            Get-InstallerOwnedTree $final | Out-Null
            $fingerprint = Get-InstallerTreeFingerprint (Join-Path $script:InstallerTx "staged/$name")
            [IO.File]::WriteAllText((Join-Path $script:InstallerTx "fingerprints/$name"), $fingerprint, [Text.UTF8Encoding]::new($false))
        }
        $had = if (Test-InstallerExists $final) { 1 } else { 0 }
        "$name`t$had`t$final"
    }
    $tmp = Join-Path $script:InstallerTx $script:InstallerContract.Journal.temporary
    [IO.File]::WriteAllText($tmp, (($lines -join "`n") + "`n"), [Text.UTF8Encoding]::new($false))
    Move-Item -LiteralPath $tmp -Destination (Join-Path $script:InstallerTx 'plan') -ErrorAction Stop
}

# External file participants may be on a different volume. Retain the prepared
# file and intact backup; publish through a same-volume sibling temporary file.
function Assert-InstallerPhysicalFileOrAbsent {
    param([string] $Path)
    if (Test-InstallerExists $Path) {
        $item = Get-Item -LiteralPath $Path -Force
        if ($item.PSIsContainer -or (Test-InstallerReparse $item)) { throw "unsafe transaction file: $Path" }
    }
}

function Copy-InstallerTransactionFile {
    param([string] $From, [string] $To)
    if (-not (Test-InstallerDirectoryPathSafe (Split-Path -Parent $To))) { throw "unsafe transaction destination: $To" }
    Assert-InstallerPhysicalFileOrAbsent $From
    Assert-InstallerPhysicalFileOrAbsent $To
    $tmp = "$To.agent-work-kit-tmp"
    if ((Test-InstallerExists $tmp) -or -not (Test-Path -LiteralPath $From -PathType Leaf)) { throw "unsafe or missing transaction file: $From" }
    [IO.File]::Copy($From, $tmp, $false)
    if ((Get-InstallerFileSha256 $From) -cne (Get-InstallerFileSha256 $tmp)) { throw "transaction copy failed verification: $To" }
    if (Test-InstallerExists $To) {
        [IO.File]::Replace($tmp, $To, [System.Management.Automation.Language.NullString]::Value)
    } else {
        [IO.File]::Move($tmp, $To)
    }
}

function Restore-InstallerTransactionFile {
    param([string] $Final, [string] $Staged, [string] $Backup, [string] $Had)
    if (-not (Test-InstallerDirectoryPathSafe (Split-Path -Parent $Final))) { throw "unsafe recovery destination: $Final" }
    $tmp = "$Final.agent-work-kit-tmp"
    foreach ($file in $Final, $Staged, $Backup, $tmp) { Assert-InstallerPhysicalFileOrAbsent $file }
    if (Test-InstallerExists $Backup) {
        if (Test-InstallerExists $Final) {
            $hash = Get-InstallerFileSha256 $Final
            if ($hash -cne (Get-InstallerFileSha256 $Backup) -and $hash -cne (Get-InstallerFileSha256 $Staged)) { throw "transaction file was modified: $Final" }
        }
        if (Test-InstallerExists $tmp) { [IO.File]::Delete($tmp) }
        Copy-InstallerTransactionFile -From $Backup -To $Final
    } elseif ($Had -ceq '0' -and (Test-InstallerExists $Final)) {
        if ((Get-InstallerFileSha256 $Final) -cne (Get-InstallerFileSha256 $Staged)) { throw "transaction file was modified: $Final" }
        [IO.File]::Delete($Final)
    }
    if (Test-InstallerExists $tmp) { [IO.File]::Delete($tmp) }
}

function Invoke-InstallerTxApply {
    param([string] $Name)
    $final = Get-InstallerTxFinal $Name
    $staged = Join-Path $script:InstallerTx "staged/$Name"
    $backup = Join-Path $script:InstallerTx "backup/$Name"
    if (Test-InstallerExternalParticipant $Name) {
        if (Test-InstallerExists $final) { Copy-InstallerTransactionFile -From $final -To $backup }
        Invoke-InstallerInject "$($script:InstallerContract.Phases[1])-$Name-moved"
        Copy-InstallerTransactionFile -From $staged -To $final
        Invoke-InstallerInject "$($script:InstallerContract.Phases[1])-$Name"
        return
    }
    if ($Name -cne 'state') {
        Confirm-InstallerPreparedTree $Name $staged
        if (Test-InstallerExists $final) { Move-InstallerDirectory $final $backup }
        Invoke-InstallerInject "$($script:InstallerContract.Phases[1])-$Name-moved"
        Move-InstallerDirectory $staged $final
        Invoke-InstallerInject "$($script:InstallerContract.Phases[1])-$Name"
        return
    }
    if (Test-InstallerExists $final) { throw "unexpected State at $final" }
    Assert-InstallerPhysicalFileOrAbsent $staged
    if (-not (Test-Path -LiteralPath $staged -PathType Leaf)) { throw "staged $Name is missing" }
    Invoke-InstallerInject "$($script:InstallerContract.Phases[1])-$Name-moved"
    Move-Item -LiteralPath $staged -Destination $final -ErrorAction Stop
    Invoke-InstallerInject "$($script:InstallerContract.Phases[1])-$Name"
}

function Restore-InstallerTxComponent {
    param([string] $Name, [string] $Had, [string] $Final)
    $staged = Join-Path $script:InstallerTx "staged/$Name"
    $backup = Join-Path $script:InstallerTx "backup/$Name"
    if (Test-InstallerExternalParticipant $Name) {
        Restore-InstallerTransactionFile -Final $Final -Staged $staged -Backup $backup -Had $Had
        return
    }
    if (-not (Test-InstallerExists $staged)) {
        if ($Had -ceq '1' -and -not (Test-Path -LiteralPath $backup -PathType Container)) {
            throw "missing original backup for $Name"
        }
        Confirm-InstallerPreparedTree $Name $Final
        Move-InstallerDirectory $Final $staged
    }
    if (Test-InstallerExists $backup) {
        if ($Had -cne '1') { throw "unexpected backup for $Name" }
        Move-InstallerDirectory $backup $Final
    } elseif ($Had -ceq '1') {
        if (-not (Test-Path -LiteralPath $Final -PathType Container)) { throw "missing original $Name" }
        Get-InstallerOwnedTree $Final | Out-Null
    } elseif (Test-InstallerExists $Final) {
        throw "unexpected content at $Final"
    }
}

# Loads and validates the recorded plan; returns $null when no plan was recorded, throws when the transaction is unsafe.
function Read-InstallerTxPlan {
    $tx = $script:InstallerTx
    if (-not (Test-Path -LiteralPath $tx -PathType Container) -or (Test-InstallerReparse (Get-Item -LiteralPath $tx -Force))) { throw 'unsafe installation transaction' }
    $format = Join-Path $tx 'format'
    $requiredNames = $script:InstallerContract.Required
    if (-not (Test-Path -LiteralPath $format -PathType Leaf) -or (Test-InstallerReparse (Get-Item -LiteralPath $format -Force)) -or
        [IO.File]::ReadAllText($format) -cne $script:InstallerContract.Journal.format) { throw 'unsafe or unsupported installation transaction' }
    foreach ($item in @(Get-ChildItem -LiteralPath $tx -Force)) {
        if (Test-InstallerReparse $item) { throw 'unsafe installation transaction' }
        $valid = switch -CaseSensitive ($item.Name) {
            { $_ -in 'staged', 'backup', 'fingerprints' } { $item.PSIsContainer }
            { $_ -in 'plan', 'plan.tmp', 'created', 'committed', 'format' } { -not $item.PSIsContainer }
            default { $false }
        }
        if (-not $valid) { throw "unexpected entry in installation transaction: $($item.Name)" }
    }
    Get-InstallerOwnedTree $tx | Out-Null
    $planPath = Join-Path $tx 'plan'
    if (-not (Test-Path -LiteralPath $planPath -PathType Leaf)) { return $null }
    $statePath = Join-Path $tx 'staged/state'
    if (-not (Test-Path -LiteralPath $statePath -PathType Leaf)) { $statePath = Join-Path $script:InstallerInstallDir $script:InstallerContract.State['state-file'] }
    $state = Read-InstallerState -Path $statePath
    if (-not (Test-InstallerStateTarget $state)) { throw 'invalid transaction state' }
    $globalTarget = if ($null -ne $state.global_instructions_dir) {
        Join-Path $state.global_instructions_dir $script:InstallerContract.Hosts[$state.host].File
    } else { '' }
    $entries = @()
    $seen = @()
    foreach ($line in [IO.File]::ReadAllText($planPath).TrimEnd("`n").Split("`n")) {
        $parts = $line.Split("`t")
        if ($parts.Count -ne 3 -or $parts[1] -cnotin @('0', '1')) { throw 'invalid installation plan' }
        $name = $parts[0]
        if ($name -cin $requiredNames) {
            if (-not (Test-InstallerPathEqual (Get-InstallerTxFinal $name) $parts[2])) { throw 'installation plan targets another location' }
            if (-not (Test-Path -LiteralPath (Join-Path $tx "fingerprints/$name") -PathType Leaf)) {
                throw "missing prepared tree fingerprint: $name"
            }
        } elseif ($name -ceq 'global') {
            if (-not $globalTarget -or -not (Test-InstallerPathEqual $globalTarget $parts[2]) -or
                (Test-InstallerPathOverlap $globalTarget $tx) -or
                (Test-InstallerPathOverlap $globalTarget $script:InstallerInstallDir) -or
                (Test-InstallerPathOverlap $globalTarget (Join-Path $script:InstallerHostSkillsDir 'work')) -or
                (Test-InstallerPathOverlap $globalTarget (Join-Path $script:InstallerHostSkillsDir 'tooling'))) { throw 'invalid installation plan' }
        } else { throw 'invalid installation plan' }
        if ($seen -ccontains $name -or -not (Test-InstallerDirectoryPathSafe (Split-Path -Parent $parts[2]))) { throw 'unsafe or duplicate installation participant' }
        $seen += $name
        $entries += , @($name, $parts[1], $parts[2])
    }
    foreach ($required in $requiredNames) {
        if ($seen -cnotcontains $required) { throw 'incomplete installation plan' }
    }
    return , $entries
}

function Read-InstallerTxCreated {
    $path = Join-Path $script:InstallerTx 'created'
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return }
    $targets = @((Split-Path -Parent $script:InstallerInstallDir), $script:InstallerHostSkillsDir)
    $state = Read-InstallerState -Path (Join-Path $script:InstallerTx 'staged/state')
    if ((Test-InstallerStateTarget $state) -and $state.global_instructions_dir) {
        $targets += $state.global_instructions_dir
    }
    foreach ($entry in [IO.File]::ReadAllText($path).TrimEnd("`n").Split("`n")) {
        if (-not $entry) { continue }
        if (-not (Test-InstallerAbsolutePath $entry) -or $entry -cne (Get-InstallerNormalizedBase $entry) -or
            (Test-InstallerPathEqual $entry ([IO.Path]::GetPathRoot($entry))) -or -not (Test-InstallerDirectoryPathSafe $entry)) {
            throw "unsafe installation transaction directory record: $entry"
        }
        $prefix = $entry.TrimEnd('\', '/') + '\'
        $ancestors = @($targets | Where-Object { ($_.TrimEnd('\', '/') + '\').StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase) })
        if ($ancestors.Count -eq 0) {
            throw "unrelated installation transaction directory record: $entry"
        }
        $entry
    }
}

function Undo-InstallerTx {
    $plan = Read-InstallerTxPlan
    $created = @(Read-InstallerTxCreated)
    if ($null -ne $plan) {
        for ($index = $plan.Count - 1; $index -ge 0; $index--) {
            Restore-InstallerTxComponent -Name $plan[$index][0] -Had $plan[$index][1] -Final $plan[$index][2]
        }
    }
    Remove-InstallerTx
    Remove-InstallerDirectories -Directories $created
}

function Complete-InstallerTx {
    $plan = Read-InstallerTxPlan
    if ($null -eq $plan) { throw 'committed installation transaction has no plan' }
    $published = Join-Path $script:InstallerInstallDir $script:InstallerContract.State['state-file']
    $staged = Join-Path $script:InstallerTx 'staged/state'
    $hasStaged = Test-InstallerExists $staged
    $state = Read-InstallerState -Path $(if ($hasStaged) { $staged } else { $published })
    if (-not (Test-InstallerStateTarget $state)) { throw 'invalid transaction state' }
    if ($null -ne $state.global_instructions_dir) {
        $name = $script:InstallerContract.Hosts[$state.host].File
        $target = Join-Path $state.global_instructions_dir $name
        $entry = $state.files | Where-Object { $_.path -ceq "global/$name" }
        if (-not (Test-InstallerDirectoryPathSafe $state.global_instructions_dir) -or
            -not (Test-Path -LiteralPath $target -PathType Leaf) -or (Test-InstallerReparse (Get-Item -LiteralPath $target -Force)) -or
            (Get-InstallerFileSha256 -Path $target) -cne $entry.sha256) {
            throw 'committed Global Instructions differ from the transaction State'
        }
    }
    if (-not (Test-InstallerManifestMatches -InstallDir $script:InstallerInstallDir -Entries @(ConvertTo-InstallerManifestLines -Files $state.files))) {
        throw 'committed resources differ from the transaction State'
    }
    if ($hasStaged) { Invoke-InstallerTxApply -Name 'state' }
    $state = Read-InstallerState -Path $published
    if (-not (Test-InstallerStateTarget $state)) { throw 'published installation is invalid' }
    Invoke-InstallerInject $script:InstallerContract.Phases[6]
    Remove-InstallerTx
}

# Called at the start of a run: completes or undoes an interrupted transaction.
function Restore-InstallerInterrupted {
    if (-not (Test-InstallerExists $script:InstallerTx)) { return }
    $marker = Join-Path $script:InstallerTx $script:InstallerContract.Journal.marker
    $direction = if (Test-Path -LiteralPath $marker -PathType Leaf) { 'committed' } else { 'uncommitted' }
    switch -CaseSensitive ($script:InstallerContract.Recovery[$direction]) {
        'finish' { Complete-InstallerTx }
        'rollback' { Undo-InstallerTx }
        default { throw 'Invalid recovery direction' }
    }
}
