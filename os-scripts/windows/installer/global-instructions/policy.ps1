Set-StrictMode -Version Latest

# Returns @{ Action = skip|install|unchanged|replace|confirm; SourceSha256; TargetSha256 }; throws on unsafe targets.
# A target equal to the previously installed copy is still ours and may be replaced.
function Get-InstallerGlobalPlan {
    param([string] $DesiredSha, [string] $Target, [bool] $Enabled, [bool] $NonInteractive, [string] $PreviousSha)
    $sourceHash = ''
    $targetHash = ''
    $targetClass = 'not-inspected'
    if ($Enabled) {
        if ($DesiredSha -cnotmatch '\A[0-9a-f]{64}\z') { throw 'invalid desired Global Instructions digest' }
        $sourceHash = $DesiredSha
        try { $item = Get-Item -LiteralPath $Target -Force -ErrorAction Stop }
        catch [System.Management.Automation.ItemNotFoundException] { $item = $null }
        if ($null -eq $item) { $targetClass = 'absent' }
        elseif ($item.PSIsContainer -or (Test-InstallerReparse $item)) { $targetClass = 'unsafe' }
        else {
            $targetHash = Get-InstallerFileSha256 -Path $Target
            if ($sourceHash -ceq $targetHash) { $targetClass = 'identical' }
            elseif ($PreviousSha -and $targetHash -ceq $PreviousSha) { $targetClass = 'owned-different' }
            else { $targetClass = 'unknown-different' }
        }
    }
    $action = $script:InstallerContract.Policy["$([int]$Enabled):$([int](-not $NonInteractive)):$targetClass"]
    if (-not $action -or $action -ceq 'reject') { throw 'Global Instructions target is not a regular file' }
    return @{ Action = $action; SourceSha256 = $sourceHash; TargetSha256 = $targetHash }
}
