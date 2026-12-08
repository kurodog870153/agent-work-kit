Set-StrictMode -Version Latest

# Read-only checks of the environment, sources and installation targets.
# Windows PowerShell 5.1 uses .NET Framework, where IsPathFullyQualified is absent.
function Test-InstallerAbsolutePath {
    param([string] $Path)
    if ([string]::IsNullOrWhiteSpace($Path)) { return $false }
    return $Path -match '^(?:[A-Za-z]:[\\/]|[\\/]{2}[^\\/]+[\\/][^\\/]+(?:[\\/]|$))'
}

function Get-InstallerNormalizedBase {
    param([string] $Path)
    if ([string]::IsNullOrWhiteSpace($Path) -or $Path -match '[\x00-\x1f\x7f<>"|?*]' -or $Path -match '^[\\/]{2}[?.][\\/]') {
        throw 'invalid base directory'
    }
    $full = [IO.Path]::GetFullPath($Path)
    $root = [IO.Path]::GetPathRoot($full)
    $relative = $full.Substring($root.Length)
    if ($full -notmatch '^(?:[A-Za-z]:)?[^:]*$' -or $relative -match '[. ](?:[\\/]|$)' -or
        $relative -match '(?:^|[\\/])(?:CON|PRN|AUX|NUL|(?:COM|LPT)[1-9\u00b9\u00b2\u00b3]) *(?:[.\\/]|$)') {
        throw 'invalid base directory'
    }
    if ($full.TrimEnd('\', '/') -eq $root.TrimEnd('\', '/')) { return $root }
    return $full.TrimEnd('\', '/')
}

function Get-InstallerDerivedInstallDir {
    param([string] $BaseDir, [string] $InstallerHost)
    if (-not (Test-InstallerAbsolutePath $BaseDir) -or $BaseDir -cne (Get-InstallerNormalizedBase $BaseDir)) {
        throw 'base directory must be a normalized absolute path'
    }
    $hostDir = switch -CaseSensitive ($InstallerHost) {
        'codex' { '.agents' }
        'claude' { '.claude' }
        default { throw 'invalid installation Host' }
    }
    return [IO.Path]::Combine($BaseDir, $hostDir, 'agent-work-kit')
}

function Test-InstallerStateTarget {
    param($State)
    return $null -ne $State -and $State.host -ceq $script:InstallerSelectedHost -and
        (Test-InstallerPathEqual $State.base_dir $script:InstallerBaseDir) -and
        (Test-InstallerPathEqual (Get-InstallerDerivedInstallDir $State.base_dir $State.host) $script:InstallerInstallDir)
}

function Test-InstallerDirectoryPathSafe {
    param([string] $Path)
    $probe = $Path
    while (-not [string]::IsNullOrEmpty($probe)) {
        if (Test-InstallerExists $probe) {
            $item = Get-Item -LiteralPath $probe -Force
            if (-not $item.PSIsContainer -or (Test-InstallerReparse $item)) { return $false }
        }
        $parent = Split-Path -Path $probe -Parent
        if ([string]::IsNullOrEmpty($parent) -or $parent -eq $probe) { break }
        $probe = $parent
    }
    return $true
}

function Test-InstallerPathOverlap {
    param([string] $A, [string] $B)
    $left = $A.TrimEnd('\', '/') + '\'; $right = $B.TrimEnd('\', '/') + '\'
    return $left.StartsWith($right, [StringComparison]::OrdinalIgnoreCase) -or $right.StartsWith($left, [StringComparison]::OrdinalIgnoreCase)
}

function Test-InstallerSourceTree {
    param([string] $Source)
    if (-not (Test-Path -LiteralPath $Source -PathType Container)) { return $false }
    if (Test-InstallerReparse (Get-Item -LiteralPath $Source -Force)) { return $false }
    $prefix = (Get-Item -LiteralPath $Source -Force).FullName.TrimEnd('\', '/')
    foreach ($item in @(Get-ChildItem -LiteralPath $Source -Recurse -Force)) {
        if (Test-InstallerReparse $item) { return $false }
        if ($item.PSIsContainer) { continue }
        if ($item.Extension -cnotin @('.md', '.yaml', '.yml')) { return $false }
        if (-not (Test-InstallerRelative $item.FullName.Substring($prefix.Length).TrimStart('\', '/').Replace('\', '/'))) { return $false }
    }
    return $true
}

function Assert-InstallerSources {
    param([string] $Root)
    foreach ($name in 'work', 'tooling') {
        $entry = Join-Path $Root "skills/$name/SKILL.md"
        if (-not (Test-InstallerSourceTree (Join-Path $Root "skills/$name")) -or -not (Test-Path -LiteralPath $entry -PathType Leaf) -or
            -not (Select-String -LiteralPath $entry -Pattern "^name: $name\s*$" -Quiet)) { throw "$name Skill source is missing or unsafe" }
    }
    $shared = Join-Path $Root 'skills/shared'
    if (-not (Test-InstallerSourceTree $shared) -or -not (Test-Path -LiteralPath (Join-Path $shared 'bootstrap.md') -PathType Leaf) -or
        (Test-Path -LiteralPath (Join-Path $shared 'SKILL.md'))) { throw 'Shared source is missing or unsafe' }
}

function Get-InstallerTargetInspection {
    param([string] $InstallDir, [string] $HostSkillsDir)
    $statePath = Join-Path $InstallDir 'install-state.json'
    if (Test-InstallerExists $statePath) {
        $state = Read-InstallerState -Path $statePath
        if ($null -eq $state) { return @{ Kind = 'unsafe'; Reason = 'install-state.json is invalid'; State = $null } }
        if (-not (Test-InstallerStateTarget $state)) {
            return @{ Kind = 'unsafe'; Reason = 'install state belongs to another Host or installation directory'; State = $null }
        }
        if (-not (Test-InstallerManifestMatches -InstallDir $InstallDir -Entries @(ConvertTo-InstallerManifestLines -Files $state.files))) {
            return @{ Kind = 'unsafe'; Reason = 'installed content differs from the recorded installation'; State = $null }
        }
        return @{ Kind = 'managed'; Reason = ''; State = $state }
    }
    if (Test-Path -LiteralPath $InstallDir -PathType Container) {
        if (@(Get-ChildItem -LiteralPath $InstallDir -Force).Count -gt 0) {
            return @{ Kind = 'unsafe'; Reason = "existing content without a valid install state: $InstallDir"; State = $null }
        }
    }
    foreach ($name in 'work', 'tooling') {
        $entry = Join-Path $HostSkillsDir $name
        if (Test-InstallerExists $entry) {
            return @{ Kind = 'unsafe'; Reason = "Host discovery entry is occupied: $entry"; State = $null }
        }
    }
    return @{ Kind = 'new'; Reason = ''; State = $null }
}

function Test-InstallerBinaryInUse {
    param([string] $Binary)
    if (-not (Test-Path -LiteralPath $Binary -PathType Leaf)) { return $false }
    $full = [IO.Path]::GetFullPath($Binary)
    foreach ($process in @(Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($Binary)) -ErrorAction SilentlyContinue)) {
        try { if ([string]::Equals($process.Path, $full, [StringComparison]::OrdinalIgnoreCase)) { return $true } } catch { }
    }
    try {
        $stream = [IO.File]::Open($full, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None)
        $stream.Dispose()
        return $false
    } catch [IO.IOException] { return $true }
}
