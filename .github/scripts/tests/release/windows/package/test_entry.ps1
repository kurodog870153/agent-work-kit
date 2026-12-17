param([Parameter(Mandatory = $true)][string] $PackageDirectory)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem

function Invoke-BatchEntry([string] $Entry, [string[]] $Tokens) {
    # Windows PowerShell 5.1 may turn native stderr into ErrorRecord objects.
    # Capture both streams and inspect the actual native exit code explicitly.
    $previousPreference = $ErrorActionPreference
    try {
        $ErrorActionPreference = 'Continue'
        $global:LASTEXITCODE = $null
        $output = @(& $Entry @Tokens 2>&1)
        $code = $global:LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousPreference
    }
    return [pscustomobject]@{
        Code = $code
        Output = ($output | ForEach-Object { $_.ToString() }) -join [Environment]::NewLine
    }
}
function Fail-Entry([string] $InstallerHost, [string] $Case, [string] $Reason, $Result) {
    $code = if ($null -eq $Result -or $null -eq $Result.Code) { 'unavailable' } else { $Result.Code }
    $output = if ($null -eq $Result) { '(entry not executed)' } else { $Result.Output }
    throw ("[FAIL] Windows Package entry: host={0}, case={1}; expected exit 0 and valid installation; actual exit {2}; {3}{4}{5}" -f
        $InstallerHost, $Case, $code, $Reason, [Environment]::NewLine, $output)
}
function Assert-EntrySuccess([string] $InstallerHost, [string] $Case, $Result) {
    if ($null -eq $Result -or $null -eq $Result.Code -or $Result.Code -ne 0) {
        Fail-Entry $InstallerHost $Case 'Batch entry failed' $Result
    }
}
function Test-FailureDiagnostics([string] $Directory) {
    # Run a real Batch process through the same invocation/assertion as the
    # formal ZIP. This fixture never builds or installs another package.
    $probe = Join-Path $Directory 'failure-probe.bat'
    $lines = @('@echo off', 'echo injected batch stdout', 'echo injected batch stderr 1>&2', 'exit /b 37')
    [IO.File]::WriteAllLines($probe, $lines, [Text.Encoding]::ASCII)
    $result = Invoke-BatchEntry $probe @()
    $message = $null
    try {
        Assert-EntrySuccess 'probe' 'failure diagnostics regression' $result
    } catch {
        $message = $_.Exception.Message
    }
    foreach ($fragment in @('[FAIL] Windows Package entry: host=probe, case=failure diagnostics regression',
            'actual exit 37', 'injected batch stdout', 'injected batch stderr')) {
        if ($null -eq $message -or -not $message.Contains($fragment)) {
            throw "[FAIL] Windows Package entry: failure diagnostics regression missing '$fragment'; actual: $message"
        }
    }
    [IO.File]::WriteAllLines($probe, @('@echo off', 'echo batch control', 'exit /b 0'), [Text.Encoding]::ASCII)
    $result = Invoke-BatchEntry $probe @()
    Assert-EntrySuccess 'probe' 'control after injected failure' $result
    if (-not $result.Output.Contains('batch control')) {
        Fail-Entry 'probe' 'control after injected failure' 'expected stdout was missing' $result
    }
}

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '../../../../../..')).Path
$output = (Resolve-Path -LiteralPath $PackageDirectory).Path
$scratch = Join-Path $repoRoot ('.pkgtest.' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratch | Out-Null
$resolved = (Resolve-Path -LiteralPath $scratch).Path
if (-not $resolved.StartsWith($repoRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase) -or
    -not ([IO.Path]::GetFileName($resolved) -match '^\.pkgtest\.[0-9a-f]{32}$')) { throw 'unsafe cleanup path' }
$originalUserProfile = $env:USERPROFILE
$originalHome = $env:HOME
$testHome = Join-Path $scratch 'home'
New-Item -ItemType Directory -Path $testHome | Out-Null
$env:USERPROFILE = $testHome
$env:HOME = $testHome
try {
    Test-FailureDiagnostics $scratch
    foreach ($installerHost in @('codex', 'claude')) {
        $result = $null
        $caseName = 'read formal ZIP'
        try {
            $version = (Get-Content (Join-Path $repoRoot 'VERSION') -Raw).Trim()
            $archive = Join-Path $output "agent-work-kit-v${version}-${installerHost}-windows-x64-msvc.zip"
            if (-not (Test-Path -LiteralPath $archive -PathType Leaf)) { throw 'expected Windows Host ZIP' }
            $package = Join-Path $scratch "p-$installerHost"
            [IO.Compression.ZipFile]::ExtractToDirectory($archive, $package)
            $entry = Join-Path $package 'install-agent-work-kit-from-package.bat'
            if (-not (Test-Path -LiteralPath $entry)) { throw 'new Package entry is missing' }
            $baseDir = Join-Path $scratch "i-$installerHost"
            $hostDir = if ($installerHost -ceq "codex") { ".agents" } else { ".claude" }
            $installDir = Join-Path $baseDir "$hostDir/agent-work-kit"
            $skillsParent = Join-Path $installDir "skills"
            $caseName = 'install formal ZIP'
            $language = ([string] [char] 0x65E5) + [char] 0x672C + [char] 0x8A9E + ' (JP)'
            $result = Invoke-BatchEntry $entry @('--response-language', $language, '--host', $installerHost, '--non-interactive', '--global-instructions', 'no', '--base-dir', $baseDir)
            Assert-EntrySuccess $installerHost $caseName $result
            $caseName = 'verify installed resources'
            $statePath = Join-Path $installDir 'install-state.json'
            $cliBin = Join-Path $installDir 'bin'
            if (-not (Test-Path -LiteralPath $statePath -PathType Leaf) -or
                ((Get-ChildItem -LiteralPath $skillsParent -Force).Name | Sort-Object) -join '|' -cne 'shared|tooling|work' -or
                ((Get-ChildItem -LiteralPath $cliBin -Force).Name | Sort-Object) -join '|' -cne 'skill.exe|work.exe') {
                Fail-Entry $installerHost $caseName 'unexpected installed Skill roots or CLI set' $result
            }
            foreach ($file in 'skills/shared/bootstrap.md', 'skills/work/instructions/instructions.md',
                     'skills/tooling/instructions/instructions.md', 'bin/work.exe', 'bin/skill.exe') {
                if (-not (Test-Path -LiteralPath (Join-Path $installDir $file) -PathType Leaf)) {
                    Fail-Entry $installerHost $caseName "missing installed resource: $file" $result
                }
            }
            $caseName = 'verify installed State'
            $state = Get-Content -LiteralPath $statePath -Raw -Encoding UTF8 | ConvertFrom-Json
            $releaseInfo = Get-Content -LiteralPath (Join-Path $package 'release-info.json') -Raw | ConvertFrom-Json
            if ($state.host -cne $installerHost -or $releaseInfo.host -cne $installerHost -or
                $state.status -ne 'installed' -or $state.version -ne $releaseInfo.version -or
                $state.rust_workspace_version -ne $releaseInfo.rust_workspace_version -or
                $state.base_dir -ne $baseDir -or $state.response_language -cne $language) { Fail-Entry $installerHost $caseName 'Windows Package state is invalid' $result }
        } catch {
            if ($_.Exception.Message.StartsWith('[FAIL] Windows Package entry:')) { throw }
            Fail-Entry $installerHost $caseName $_.Exception.Message $result
        }
    }
    Write-Output '[PASS] Windows Package entry'
} finally {
    $env:USERPROFILE = $originalUserProfile
    $env:HOME = $originalHome
    if ((Resolve-Path -LiteralPath $scratch).Path -eq $resolved) { Remove-Item -LiteralPath $resolved -Recurse -Force }
}
