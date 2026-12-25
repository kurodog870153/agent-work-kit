param([Parameter(Mandatory = $true)][string] $VerifiedEntry)
$ErrorActionPreference = 'Stop'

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

if ($PSVersionTable.PSVersion.Major -ne 5 -or $PSVersionTable.PSVersion.Minor -ne 1) {
    throw 'Windows PowerShell 5.1 is required for the direct Batch entry test'
}
$request = $env:AGENT_WORK_KIT_TEST_BATCH_ARGUMENTS | ConvertFrom-Json
if ($request.host -ceq 'codex') {
    Test-FailureDiagnostics (Get-Location).Path
    Write-Output '[PASS] Windows PowerShell 5.1 exit 37 diagnostics and success control'
}
$result = Invoke-BatchEntry $VerifiedEntry $request.options
Assert-EntrySuccess $request.host 'install verified Package entry' $result
Write-Output $result.Output
Write-Output "[PASS] Windows PowerShell 5.1 direct Batch entry ($($request.host))"
exit 0
