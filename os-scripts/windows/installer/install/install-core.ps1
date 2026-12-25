$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($args.Count -lt 4 -or $args[0] -cne '-Mode' -or $args[2] -cne '-Root' -or
    $args[1] -cnotin @('source', 'package') -or [string]::IsNullOrEmpty($args[3])) {
    [Console]::Error.WriteLine('Error: installer core requires -Mode source|package -Root PATH.')
    exit 2
}
$Mode = [string] $args[1]
$Root = [string] $args[3]
$CliArgs = @()
if ($args.Count -gt 4) { $CliArgs = [string[]] $args[4..($args.Count - 1)] }
$installerRoot = Split-Path -Parent $PSScriptRoot
foreach ($module in @('contract.ps1', 'cli/parse-options.ps1', 'state/state.ps1', 'target/preflight.ps1', 'lock/mutex.ps1', 'install/resources.ps1',
    'global-instructions/policy.ps1', 'transaction/transaction.ps1')) {
    . (Join-Path $installerRoot $module)
}

function Read-InstallerChoice {
    param([string] $Prompt, [string] $Default)
    $answer = Read-Host "$Prompt [$Default]"
    if ([string]::IsNullOrWhiteSpace($answer)) { return $Default }
    return $answer.Trim()
}

function Invoke-InstallerCore {
    $directory = if ($Mode -ceq 'package' -and (Test-InstallerPathEqual $installerRoot (Join-Path $Root 'installer'))) {
        Join-Path $installerRoot 'common'
    } elseif ($installerRoot -match '[\\/]os-scripts[\\/]windows[\\/]installer$') {
        # Source and the native Core fixture both execute repository modules.
        Join-Path $installerRoot '../../common/installer'
    } else { throw 'Invalid installer module origin' }
    Import-InstallerContract $directory
    $cli = Parse-InstallerCli -Tokens $CliArgs
    if ($cli.Action -eq 'help') { Get-InstallerCliUsage; return }
    function Write-InstallerLog([string] $Message) { if ($cli.Verbose) { Write-Output "Installer: $Message" } }
    $responseLanguage = $null
    if ($null -ne $cli.ResponseLanguage) {
        try { $responseLanguage = ConvertTo-InstallerResponseLanguage $cli.ResponseLanguage }
        catch { throw (New-InstallerCliError 'Invalid --response-language') }
        if (!$responseLanguage) { throw (New-InstallerCliError 'Empty --response-language') }
    }
    $selectedHost = $cli.InstallerHost
    if ($null -eq $selectedHost) {
        switch (Read-InstallerChoice -Prompt 'Select Host: 1) Codex, 2) Claude Code' -Default '') {
            '1' { $selectedHost = 'codex' }
            '2' { $selectedHost = 'claude' }
            default { throw 'Host selection is required' }
        }
    }

    # --- Release identity ---
    if ($Mode -eq 'package') {
        $info = Join-Path $Root 'release-info.json'
        $packageHost = Get-InstallerReleaseField -Path $info -Name 'host'
        $packageTarget = Get-InstallerReleaseField -Path $info -Name 'target'
        $version = Get-InstallerReleaseField -Path $info -Name 'version'
        $rustVersion = Get-InstallerReleaseField -Path $info -Name 'rust_workspace_version'
        if ($packageHost -cne $selectedHost -or $packageTarget -cne 'x86_64-pc-windows-msvc') {
            throw 'release package Host or platform does not match the selected installation'
        }
        $workBinary = Join-Path $Root 'bin/work.exe'
        $skillBinary = Join-Path $Root 'bin/skill.exe'
    } else {
        $version = ([IO.File]::ReadAllText((Join-Path $Root 'VERSION'))).Trim()
        $match = [regex]::Match([IO.File]::ReadAllText((Join-Path $Root 'cli/Cargo.toml')), '(?m)^version = "([0-9]+\.[0-9]+\.[0-9]+)"\r?$')
        if (-not $match.Success) { throw 'Rust workspace version is missing or invalid' }
        $rustVersion = $match.Groups[1].Value
        $workBinary = Join-Path $Root 'cli/target/release/work.exe'
        $skillBinary = Join-Path $Root 'cli/target/release/skill.exe'
    }
    if (-not (Test-InstallerVersion $version) -or -not (Test-InstallerVersion $rustVersion)) { throw 'release or Rust workspace version is missing or invalid' }
    Assert-InstallerSources -Root $Root
    $globalSource = Join-Path $Root $script:InstallerContract.Resources.global.Source

    # --- Locations ---
    $identity = $script:InstallerContract.Hosts[$selectedHost]
    $defaultGlobalDir = Join-Path $env:USERPROFILE $identity.Parent
    $globalFilename = $identity.File
    $baseInput = if ($null -ne $cli.BaseDir) { $cli.BaseDir } else { $env:USERPROFILE }
    if ($null -eq $cli.BaseDir -and -not $cli.NonInteractive) {
        switch (Read-InstallerChoice -Prompt "Base directory: 1) default ($baseInput), 2) custom" -Default '1') {
            '1' { }
            '2' {
                $baseInput = Read-InstallerChoice -Prompt 'Custom base directory' -Default ''
                if ([string]::IsNullOrWhiteSpace($baseInput)) { throw 'Base directory cannot be empty' }
            }
            default { throw 'invalid base directory choice' }
        }
    }
    try {
        $baseDir = Get-InstallerNormalizedBase $baseInput
        $installDir = Get-InstallerDerivedInstallDir $baseDir $selectedHost
    } catch { throw "invalid --base-dir path <$baseInput>: $_" }
    $hostSkillsDir = Join-Path (Split-Path -Parent $installDir) 'skills'
    if (-not (Test-InstallerDirectoryPathSafe -Path $installDir)) { throw 'unsafe installation directory' }
    if (-not (Test-InstallerDirectoryPathSafe -Path $hostSkillsDir)) { throw 'unsafe Host Skills directory' }
    if (Test-InstallerPathOverlap $installDir $hostSkillsDir) { throw 'installation directory must not overlap the Host Skills directory' }
    $sourceDirectory = [IO.Path]::GetFullPath($Root)
    $workingDirectory = (Get-Location).ProviderPath
    foreach ($managed in $installDir, (Join-Path $hostSkillsDir 'work'), (Join-Path $hostSkillsDir 'tooling')) {
        $prefix = $managed.TrimEnd('\', '/') + '\'
        foreach ($directory in $sourceDirectory, $workingDirectory) {
            if (($directory.TrimEnd('\', '/') + '\').StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
                throw "installation target contains the source or working directory: $managed"
            }
        }
    }
    $skillsDir = Join-Path $installDir 'skills'
    $script:InstallerInstallDir = $installDir
    $script:InstallerHostSkillsDir = $hostSkillsDir
    $script:InstallerSelectedHost = $selectedHost
    $script:InstallerSkillsDir = $skillsDir
    $script:InstallerBaseDir = $baseDir
    $script:InstallerTx = Join-Path (Split-Path -Parent $installDir) $script:InstallerContract.Journal.basename
    $legacyTx = Join-Path $installDir $script:InstallerContract.Journal.basename
    $script:InstallerCreatedDirs = @()
    $script:InstallerRecordCreated = $false
    $script:InstallerGlobalTarget = ''

    # --- Recovery and target inspection ---
    if (Test-InstallerExists $legacyTx) { throw "unsupported legacy installation transaction; preserved for review: $legacyTx" }
    if (Test-InstallerExists $script:InstallerTx) {
        if ($cli.DryRun) { throw 'dry run cannot resolve a pending installation transaction' }
        Restore-InstallerInterrupted
        if (Test-InstallerExists $script:InstallerTx) { throw 'installation transaction still awaits cleanup' }
    }
    foreach ($managed in $installDir, (Join-Path $hostSkillsDir 'work'), (Join-Path $hostSkillsDir 'tooling')) {
        Get-InstallerOwnedTree $managed | Out-Null
    }
    $previousState = Read-InstallerState -Path (Join-Path $installDir $script:InstallerContract.State["state-file"])
    if (-not (Test-InstallerStateTarget $previousState)) { $previousState = $null }
    $previousGlobalDir = ''
    $previousGlobalSha = ''
    if ($null -ne $previousState -and $null -ne $previousState.global_instructions_dir) {
        $previousGlobalDir = [string] $previousState.global_instructions_dir
        foreach ($entry in $previousState.files) { if ($entry.path.StartsWith('global/', [StringComparison]::Ordinal)) { $previousGlobalSha = $entry.sha256 } }
    }

    # --- Global Instructions ---
    $globalEnabled = ($null -eq $previousState) -or ($previousGlobalDir -ne '')
    if ($null -ne $cli.GlobalInstructions) { $globalEnabled = [bool] $cli.GlobalInstructions }
    elseif (-not $cli.NonInteractive) {
        $choice = Read-InstallerChoice -Prompt 'Include Global Instructions in this installation? (y/n)' -Default $(if ($globalEnabled) { 'y' } else { 'n' })
        if ($choice -notin @('y', 'n')) { throw 'invalid Global Instructions choice' }
        $globalEnabled = $choice -eq 'y'
    }
    if ($null -eq $responseLanguage) {
        $defaultLanguage = if ($null -ne $previousState) { $previousState.response_language } else { $script:InstallerContract.State['language-default'] }
        $responseLanguage = $defaultLanguage
        if ($globalEnabled -and -not $cli.NonInteractive) {
            $answer = Read-Host "Response language [$defaultLanguage]"
            if ($null -eq $answer) { throw 'installation cancelled' }
            $normalized = ConvertTo-InstallerResponseLanguage $answer
            if ($normalized) { $responseLanguage = $normalized }
        }
    }
    $globalDir = ''
    if ($globalEnabled) {
        $globalInput = if ($previousGlobalDir -ne '') { $previousGlobalDir } else { $defaultGlobalDir }
        if ($null -ne $cli.InstructionsDir) { $globalInput = $cli.InstructionsDir }
        elseif (-not $cli.NonInteractive) {
            switch (Read-InstallerChoice -Prompt "Global Instructions directory: 1) default ($globalInput), 2) custom" -Default '1') {
                '1' { }
                '2' {
                    $globalInput = Read-InstallerChoice -Prompt 'Custom Global Instructions directory' -Default ''
                    if ([string]::IsNullOrWhiteSpace($globalInput)) { throw 'Global Instructions directory cannot be empty' }
                }
                default { throw 'invalid Global Instructions directory choice' }
            }
        }
        try { $globalDir = [IO.Path]::GetFullPath($globalInput).TrimEnd('\', '/') } catch { throw "invalid --instructions-dir path <$globalInput>: $_" }
        if (-not (Test-InstallerDirectoryPathSafe -Path $globalDir)) { throw 'unsafe Global Instructions directory' }
        $script:InstallerGlobalTarget = Join-Path $globalDir $globalFilename
        if ((Test-InstallerPathOverlap $script:InstallerGlobalTarget $script:InstallerTx) -or
            (Test-InstallerPathOverlap $script:InstallerGlobalTarget $installDir) -or
            (Test-InstallerPathOverlap $script:InstallerGlobalTarget (Join-Path $hostSkillsDir 'work')) -or
            (Test-InstallerPathOverlap $script:InstallerGlobalTarget (Join-Path $hostSkillsDir 'tooling'))) {
            throw 'Global Instructions must be outside the managed and transaction directories'
        }
        if (-not (Test-InstallerPathEqual $globalDir $previousGlobalDir)) { $previousGlobalSha = '' }
    }
    $globalBytes = $null
    $desiredGlobalSha = ''
    if ($globalEnabled) {
        $globalBytes = New-InstallerGlobalBytes -Path $globalSource -ResponseLanguage $responseLanguage
        $sha = [Security.Cryptography.SHA256]::Create()
        try { $desiredGlobalSha = [BitConverter]::ToString($sha.ComputeHash($globalBytes)).Replace('-', '').ToLowerInvariant() }
        finally { $sha.Dispose() }
    }
    try {
        $plan = Get-InstallerGlobalPlan -DesiredSha $desiredGlobalSha -Target $script:InstallerGlobalTarget -Enabled $globalEnabled `
            -NonInteractive $cli.NonInteractive -PreviousSha $previousGlobalSha
    } catch {
        throw "Global Instructions target is unsafe or could not be read: $($_.Exception.Message)"
    }
    $globalAction = $plan.Action
    if ($globalAction -eq 'confirm') {
        Write-Output "Global $globalFilename differs (current SHA-256 $($plan.TargetSha256), new $($plan.SourceSha256))."
        if ((Read-InstallerChoice -Prompt "Replace Global ${globalFilename}? (y/n)" -Default 'n') -eq 'y') { $globalAction = 'replace' }
        else { $globalAction = 'skip' }
    }
    if ($globalEnabled -and $globalAction -eq 'skip') {
        Write-Output "Global Instructions differ; leaving $script:InstallerGlobalTarget unchanged."
        $globalDir = ''
        $script:InstallerGlobalTarget = ''
    }

    Write-InstallerLog 'locations selected'

    # --- Installed binaries in use ---
    foreach ($binary in 'work', 'skill') {
        while (Test-InstallerBinaryInUse -Binary (Join-Path $installDir "bin/$binary.exe")) {
            if ($cli.NonInteractive) { throw "installed $binary binary is in use; close it and retry" }
            if ((Read-InstallerChoice -Prompt "Installed $binary is in use. Close it, then choose r) recheck or c) cancel" -Default 'c') -ne 'r') { throw 'installation cancelled' }
        }
    }

    # --- Plan and confirmation ---
    Write-Output "Host: $selectedHost; version: $version; Rust workspace: $rustVersion"
    Write-Output 'Installation replaces these directories entirely, including custom files:'
    Write-Output "  $installDir"
    Write-Output "  $(Join-Path $hostSkillsDir 'work')"
    Write-Output "  $(Join-Path $hostSkillsDir 'tooling')"
    Write-Output "Response language: $responseLanguage"
    if (($previousGlobalDir -and -not (Test-InstallerPathEqual $globalDir $previousGlobalDir)) -or
        ($globalEnabled -and $globalAction -eq 'skip')) {
        Write-Output 'Previous Global Instructions may remain and affect the Host context.'
    }
    Write-Output "Global Instructions: $(if ($script:InstallerGlobalTarget) { $script:InstallerGlobalTarget } else { 'disabled' }) ($globalAction)"
    if ($cli.DryRun) { Write-Output 'Dry run: no installation target changed.'; return }
    if (-not $cli.NonInteractive -and (Read-InstallerChoice -Prompt 'Apply all planned installation changes? (y/n)' -Default 'n') -ne 'y') { throw 'installation cancelled' }

    # --- Prepare and check release binaries ---
    if (-not $cli.DryRun) {
        if ($Mode -eq 'source') {
            Push-Location (Join-Path $Root 'cli')
            try {
                & cargo build --release --locked -p work-cli -p skill-cli
                if ($LASTEXITCODE -ne 0) { throw 'Rust build failed' }
            } finally { Pop-Location }
        }
        foreach ($binary in @($workBinary, $skillBinary)) {
            if (-not (Test-Path -LiteralPath $binary -PathType Leaf) -or (Test-InstallerReparse (Get-Item -LiteralPath $binary -Force))) { throw "release binary is missing: $binary" }
            & $binary --help *> $null
            if ($LASTEXITCODE -ne 0) { throw "release binary failed its startup check: $binary" }
        }
    }

    # --- Transaction: Prepare, Apply, Verify, Commit ---
    $script:InstallerCreatedDirs = @()
    $started = $false
    try {
        New-InstallerDirectories -Path (Split-Path -Parent $installDir)
        Start-InstallerTx
        $started = $true
        $script:InstallerRecordCreated = $true
        Invoke-InstallerInject $script:InstallerContract.Phases[0]
        Copy-InstallerPayload -Root $Root -WorkBinary $workBinary -SkillBinary $skillBinary -GlobalBytes $globalBytes -GlobalAction $globalAction
        $entries = Get-InstallerNewManifest -GlobalDir $globalDir -GlobalTarget $script:InstallerGlobalTarget -GlobalSourceSha $plan.SourceSha256
        $statePath = Join-Path $script:InstallerTx 'staged/state'
        Write-InstallerState -Path $statePath -InstallerHost $selectedHost -Version $version -RustVersion $rustVersion `
            -BaseDir $baseDir -GlobalDir $globalDir -ResponseLanguage $responseLanguage -Files $entries
        if (-not (Test-InstallerStateTarget (Read-InstallerState -Path $statePath))) { throw 'prepared install state is invalid' }
        New-InstallerDirectories -Path $hostSkillsDir
        if ($globalDir -ne '') { New-InstallerDirectories -Path $globalDir }
        $components = $script:InstallerContract.Required
        if ($globalAction -in @('install', 'replace')) { $components += $script:InstallerContract.External }
        Write-InstallerTxPlan -Names $components
        foreach ($component in $components) { Invoke-InstallerTxApply -Name $component }
        Write-InstallerLog 'prepared and applied'
        Invoke-InstallerInject $script:InstallerContract.Phases[2]
        if (-not (Test-InstallerInstallation -Entries $entries -GlobalDir $globalDir -GlobalTarget $script:InstallerGlobalTarget -GlobalSourceSha $plan.SourceSha256)) {
            throw 'installed result failed verification'
        }
        Invoke-InstallerInject $script:InstallerContract.Phases[3]
        [IO.File]::WriteAllText((Join-Path $script:InstallerTx $script:InstallerContract.Journal.marker), '', [Text.UTF8Encoding]::new($false))
    } catch {
        $reason = $_.Exception.Message
        if ($started) {
            try { Undo-InstallerTx; [Console]::Error.WriteLine('The previous installation state was restored.') }
            catch { [Console]::Error.WriteLine("Recovery is incomplete ($($_.Exception.Message)); the next installer run retries it.") }
        } else { Remove-InstallerDirectories -Directories $script:InstallerCreatedDirs }
        throw $reason
    }
    Invoke-InstallerInject $script:InstallerContract.Phases[4]
    try { Complete-InstallerTx } catch { throw "installation is committed; rerun the installer to finish cleanup: $($_.Exception.Message)" }
    Write-Output "Installed Work, Tooling, Shared and the Work/Skill CLI for $selectedHost."
}

try {
    Invoke-InstallerLocked -Transaction { Invoke-InstallerCore }
    exit 0
} catch {
    [Console]::Error.WriteLine("Error: $($_.Exception.Message)")
    if ($_.Exception.Data.Contains('ExitCode')) { exit [int]$_.Exception.Data['ExitCode'] }
    exit 1
}
