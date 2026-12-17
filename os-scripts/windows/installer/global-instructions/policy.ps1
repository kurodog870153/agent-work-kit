Set-StrictMode -Version Latest

# Returns @{ Action = skip|install|unchanged|replace|confirm; SourceSha256; TargetSha256 }; throws on unsafe targets.
# A target equal to the previously installed copy is still ours and may be replaced.
function Get-InstallerGlobalPlan {
    param([string] $DesiredSha, [string] $Target, [bool] $Enabled, [bool] $NonInteractive, [string] $PreviousSha)
    if (-not $Enabled) { return @{ Action = 'skip'; SourceSha256 = ''; TargetSha256 = '' } }
    if ($DesiredSha -cnotmatch '\A[0-9a-f]{64}\z') { throw 'invalid desired Global Instructions digest' }
    $sourceHash = $DesiredSha
    try { $item = Get-Item -LiteralPath $Target -Force -ErrorAction Stop }
    catch [System.Management.Automation.ItemNotFoundException] {
        return @{ Action = 'install'; SourceSha256 = $sourceHash; TargetSha256 = '' }
    }
    if ($item.PSIsContainer -or (Test-InstallerReparse $item)) { throw 'Global Instructions target is not a regular file' }
    $targetHash = Get-InstallerFileSha256 -Path $Target
    if ($sourceHash -ceq $targetHash) { return @{ Action = 'unchanged'; SourceSha256 = $sourceHash; TargetSha256 = $targetHash } }
    if (-not [string]::IsNullOrEmpty($PreviousSha) -and $targetHash -ceq $PreviousSha) {
        return @{ Action = 'replace'; SourceSha256 = $sourceHash; TargetSha256 = $targetHash }
    }
    if ($NonInteractive) { return @{ Action = 'skip'; SourceSha256 = $sourceHash; TargetSha256 = $targetHash } }
    return @{ Action = 'confirm'; SourceSha256 = $sourceHash; TargetSha256 = $targetHash }
}
