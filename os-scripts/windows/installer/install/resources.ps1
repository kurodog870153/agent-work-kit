Set-StrictMode -Version Latest

function Get-InstallerReleaseField {
    param([string] $Path, [string] $Name)
    try { $info = ConvertFrom-Json -InputObject ([IO.File]::ReadAllText($Path)) -ErrorAction Stop } catch { throw 'release-info.json is missing or invalid' }
    $value = $info.PSObject.Properties[$Name]
    if ($null -eq $value -or $value.Value -isnot [string] -or [string]::IsNullOrEmpty($value.Value)) { throw 'release-info.json is missing or invalid' }
    return $value.Value
}

# Generate the physical entry from the existing source template.
function Write-InstallerSkillEntry {
    param([string] $Root, [string] $Name, [string] $Destination)
    $paths = @{
        SHARED_BOOTSTRAP = (Join-Path $script:InstallerSkillsDir 'shared/bootstrap.md')
        SKILL_ROOT = (Join-Path $script:InstallerSkillsDir "$Name/instructions/instructions.md")
        SKILL_CLI = (Join-Path $script:InstallerInstallDir ($script:InstallerContract.Resources['skill-cli'].Path + '.exe'))
        SKILL_INSTALL = $script:InstallerSkillsDir
        INSTALL_STATE = (Join-Path $script:InstallerInstallDir $script:InstallerContract.State['state-file'])
    }
    if ($Name -ceq 'work') { $paths.WORK_CLI = Join-Path $script:InstallerInstallDir ($script:InstallerContract.Resources['work-cli'].Path + '.exe') }
    $template = [IO.File]::ReadAllText((Join-Path $Root $script:InstallerContract.Resources["host-$Name"].Source))
    $matches = [regex]::Matches($template, '\{\{([A-Z_]+)\}\}')
    if ($matches.Count -ne $paths.Count) { throw "invalid Skill entry template: $Name" }
    foreach ($key in $paths.Keys) {
        if (@($matches | Where-Object { $_.Groups[1].Value -ceq $key }).Count -ne 1) { throw "missing or duplicate Skill path: $key" }
        if (-not (Test-InstallerAbsolutePath $paths[$key])) { throw "Skill path is not absolute: $key" }
    }
    $entry = [regex]::Replace($template, '\{\{([A-Z_]+)\}\}', [Text.RegularExpressions.MatchEvaluator] {
        param($match)
        ConvertTo-Json -InputObject ([string] $paths[$match.Groups[1].Value]) -Compress
    })
    [IO.File]::WriteAllText($Destination, $entry, [Text.UTF8Encoding]::new($false))
}

function New-InstallerGlobalBytes {
    param([string] $Path, [string] $ResponseLanguage)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf) -or (Test-InstallerReparse (Get-Item -LiteralPath $Path -Force))) {
        throw 'Global Instructions source is missing or a link'
    }
    $encoding = [Text.UTF8Encoding]::new($false, $true)
    $template = $encoding.GetString([IO.File]::ReadAllBytes($Path))
    $marker = [regex] '(?m)^\{\{RESPONSE_LANGUAGE\}\}(?=\r?$)'
    $match = $marker.Match($template)
    if (-not $match.Success -or [regex]::Matches($template, '\{\{RESPONSE_LANGUAGE\}\}').Count -ne 1) {
        throw 'invalid Global Instructions template'
    }
    # CommonMark accepts a backslash escape before each ASCII punctuation character.
    $line = [regex]::Replace($ResponseLanguage, '[!-/:-@\x5b-\x60\x7b-\x7e]', '\$0')
    return ,$encoding.GetBytes($template.Substring(0, $match.Index) + $line + $template.Substring($match.Index + $match.Length))
}

# Copies the verified sources into the transaction. Shared is copied once and used by both Skills.
function Copy-InstallerPayload {
    param([string] $Root, [string] $WorkBinary, [string] $SkillBinary, [byte[]] $GlobalBytes, [string] $GlobalAction)
    $staged = Join-Path $script:InstallerTx 'staged'
    $payload = Join-Path $staged 'root'
    foreach ($directory in 'root/skills', 'root/bin', 'host-work', 'host-tooling') {
        [IO.Directory]::CreateDirectory((Join-Path $staged $directory)) | Out-Null
    }
    foreach ($resource in $script:InstallerContract.Resources.Values) {
        if ($resource.Kind -cne 'skill_tree') { continue }
        Copy-Item -LiteralPath (Join-Path $Root $resource.Source) -Destination (Join-Path $payload $resource.Path) -Recurse -ErrorAction Stop
    }
    foreach ($name in 'work', 'tooling') {
        Write-InstallerSkillEntry -Root $Root -Name $name -Destination (Join-Path $staged "host-$name/SKILL.md")
        Remove-Item -LiteralPath (Join-Path $payload "skills/$name/SKILL.md") -ErrorAction Stop
    }
    Copy-Item -LiteralPath $WorkBinary -Destination (Join-Path $payload ($script:InstallerContract.Resources['work-cli'].Path + '.exe')) -ErrorAction Stop
    Copy-Item -LiteralPath $SkillBinary -Destination (Join-Path $payload ($script:InstallerContract.Resources['skill-cli'].Path + '.exe')) -ErrorAction Stop
    if ((Get-InstallerFileSha256 $WorkBinary) -cne (Get-InstallerFileSha256 (Join-Path $payload ($script:InstallerContract.Resources['work-cli'].Path + '.exe'))) -or
        (Get-InstallerFileSha256 $SkillBinary) -cne (Get-InstallerFileSha256 (Join-Path $payload ($script:InstallerContract.Resources['skill-cli'].Path + '.exe')))) {
        throw 'prepared CLI binaries differ from their source'
    }
    if ($GlobalAction -in @('install', 'replace')) { [IO.File]::WriteAllBytes((Join-Path $staged 'global'), $GlobalBytes) }
}

# Expected entries of the new installation: managed files plus the Global Instructions copy it owns.
function Get-InstallerNewManifest {
    param([string] $GlobalDir, [string] $GlobalTarget, [string] $GlobalSourceSha)
    $staged = Join-Path $script:InstallerTx 'staged'
    $stagedGlobal = Join-Path $staged 'global'
    if ((Test-InstallerExists $stagedGlobal) -and (Get-InstallerFileSha256 $stagedGlobal) -cne $GlobalSourceSha) {
        throw 'prepared Global Instructions differ from the expected content'
    }
    $entries = @(Get-InstallerActualManifest -InstallDir (Join-Path $staged 'root') -StagedHostEntries $staged)
    if ($entries.Count -eq 0 -or $null -eq $entries[0]) { throw 'no installation resources were prepared' }
    if (-not [string]::IsNullOrEmpty($GlobalDir)) { $entries += "$GlobalSourceSha  $($script:InstallerContract.Resources.global.Path)/$([IO.Path]::GetFileName($GlobalTarget))" }
    return $entries
}

# Checks the installed result: exact managed content, runnable binaries and the Global Instructions copy.
function Test-InstallerInstallation {
    param([string[]] $Entries, [string] $GlobalDir, [string] $GlobalTarget, [string] $GlobalSourceSha)
    if (-not (Test-InstallerManifestMatches -InstallDir $script:InstallerInstallDir -Entries $Entries)) { return $false }
    foreach ($name in 'work', 'skill') {
        & (Join-Path $script:InstallerInstallDir "bin/$name.exe") --help *> $null
        if ($LASTEXITCODE -ne 0) { return $false }
    }
    if (-not [string]::IsNullOrEmpty($GlobalDir)) {
        if (-not (Test-Path -LiteralPath $GlobalTarget -PathType Leaf) -or (Test-InstallerReparse (Get-Item -LiteralPath $GlobalTarget -Force)) -or
            (Get-InstallerFileSha256 -Path $GlobalTarget) -cne $GlobalSourceSha) { return $false }
    }
    return $true
}
