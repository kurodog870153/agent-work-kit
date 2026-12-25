$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '../../../../../..')).Path
. (Join-Path $repoRoot 'os-scripts/windows/installer/contract.ps1')
Import-InstallerContract (Join-Path $repoRoot 'os-scripts/common/installer')
. (Join-Path $repoRoot 'os-scripts/windows/installer/state/state.ps1')
. (Join-Path $repoRoot 'os-scripts/windows/installer/global-instructions/policy.ps1')
. (Join-Path $repoRoot 'os-scripts/windows/installer/install/resources.ps1')
$scratch = Join-Path $repoRoot ('.installer-test-global.' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratch | Out-Null
$resolved = (Resolve-Path -LiteralPath $scratch).Path
if (-not $resolved.StartsWith($repoRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase) -or
    -not ([IO.Path]::GetFileName($resolved) -match '^\.installer-test-global\.[0-9a-f]{32}$')) { throw 'unsafe cleanup path' }
function Get-Action { param($Enabled, $NonInteractive, $Previous = '') (Get-InstallerGlobalPlan -DesiredSha $sourceSha -Target $target -Enabled $Enabled -NonInteractive $NonInteractive -PreviousSha $Previous).Action }
try {
    $source = Join-Path $scratch 'source.md'
    $target = Join-Path $scratch 'AGENTS.md'
    [IO.File]::WriteAllText($source, "new`n")
    $sourceSha = Get-InstallerFileSha256 -Path $source
    if ((Get-Action $false $true) -ne 'skip') { throw '[FAIL] Global Instructions policy: disabled' }
    if ((Get-Action $true $true) -ne 'install') { throw '[FAIL] Global Instructions policy: missing' }
    [IO.File]::WriteAllText($target, "new`n")
    if ((Get-Action $true $true) -ne 'unchanged') { throw '[FAIL] Global Instructions policy: identical' }
    [IO.File]::WriteAllText($target, "old`n")
    if ((Get-Action $true $false) -ne 'confirm') { throw '[FAIL] Global Instructions policy: conflict needs confirmation' }
    $previous = Get-InstallerFileSha256 -Path $target
    if ((Get-Action $true $true $previous) -ne 'replace') { throw '[FAIL] Global Instructions policy: previously installed copy is replaceable' }
    $conflict = Get-InstallerGlobalPlan -DesiredSha $sourceSha -Target $target -Enabled $true -NonInteractive $true -PreviousSha ''
    if ($conflict.Action -ne 'skip' -or $conflict.SourceSha256 -cne $sourceSha -or $conflict.TargetSha256 -cne $previous) {
        throw '[FAIL] Global Instructions policy: noninteractive conflict must skip and retain both digests'
    }
    if ([IO.File]::ReadAllText($target) -ne "old`n") { throw '[FAIL] Global Instructions policy: target changed' }
    if ((Get-Action $true $false) -ne 'confirm') { throw '[FAIL] Global Instructions policy: interactive control after skip' }
    $target = Join-Path $scratch 'directory'
    New-Item -ItemType Directory -Path $target | Out-Null
    $rejected = $false
    try { $null = Get-Action $true $true }
    catch {
        if ($_.Exception.Message -ne 'Global Instructions target is not a regular file') { throw }
        $rejected = $true
    }
    if (-not $rejected) { throw '[FAIL] Global Instructions policy: noninteractive unsafe target accepted' }
    $template = Join-Path $repoRoot 'instructions/global-instructions.md'
    $language = 'quote" and \path ``` {{RESPONSE_LANGUAGE}}'
    $expected = [IO.File]::ReadAllText($template).Replace('{{RESPONSE_LANGUAGE}}', 'quote\" and \\path \`\`\` \{\{RESPONSE\_LANGUAGE\}\}')
    $actual = [Text.Encoding]::UTF8.GetString((New-InstallerGlobalBytes -Path $template -ResponseLanguage $language))
    if (-not [string]::Equals($actual, $expected, [StringComparison]::Ordinal)) {
        throw '[FAIL] Global Instructions: response language changed the template structure'
    }
    Write-Output '[PASS] Global Instructions policy'
} finally {
    if ((Resolve-Path -LiteralPath $scratch).Path -eq $resolved) { Remove-Item -LiteralPath $resolved -Recurse -Force }
}
