$ErrorActionPreference = 'Stop'
# Installer core scenarios on a temporary target with native Work and Skill binaries from the preceding build.
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '../../../../../..')).Path
$core = Join-Path $repoRoot 'os-scripts/windows/installer/install/install-core.ps1'
$scratch = Join-Path $repoRoot ('.installer-test-core.' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratch | Out-Null
$resolved = (Resolve-Path -LiteralPath $scratch).Path
if (-not $resolved.StartsWith($repoRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase) -or
    -not ([IO.Path]::GetFileName($resolved) -match '^\.installer-test-core\.[0-9a-f]{32}$')) { throw 'unsafe cleanup path' }
$originalProfile = $env:USERPROFILE

function Fail([string] $Message) { throw "[FAIL] $Message" }
function Get-TestRenderedGlobalSha256([string] $Template, [string] $Language = 'auto') {
    $expected = [IO.File]::ReadAllText($Template).Replace('{{RESPONSE_LANGUAGE}}', $Language)
    $sha = [Security.Cryptography.SHA256]::Create()
    try { return [BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($expected))).Replace('-', '').ToLowerInvariant() }
    finally { $sha.Dispose() }
}
function Pass([string] $Message) { Write-Output "[PASS] $Message" }
function Run([string[]] $Arguments, [hashtable] $Environment = @{}) {
    foreach ($key in $Environment.Keys) { Set-Item -Path "env:$key" -Value $Environment[$key] }
    # Expected failures write to stderr; with 'Stop' the merged stderr would throw instead of returning the exit code.
    $ErrorActionPreference = 'Continue'
    try {
        $output = & powershell.exe -NoProfile -File $core -Mode package -Root $root @Arguments --non-interactive --base-dir $baseDir 2>&1
        return [pscustomobject]@{ Code = $LASTEXITCODE; Output = ($output | Out-String) }
    } finally { foreach ($key in $Environment.Keys) { Remove-Item -Path "env:$key" -ErrorAction SilentlyContinue } }
}
function Test-ExpectedRejection($Result, [string] $Expected) {
    return ($Result.Code -eq 1 -and $Result.Output.Contains($Expected))
}
function Assert-Rejected($Result, [string] $Case, [string] $Expected) {
    if (-not (Test-ExpectedRejection $Result $Expected)) {
        Fail ("{0}: expected rejection ({1}); actual exit code {2}; output: {3}" -f $Case, $Expected, $Result.Code, $Result.Output)
    }
}
function Remove-TestHostEntries {
    if ([string]::IsNullOrWhiteSpace($hostEntries)) { return }
    foreach ($name in 'work', 'tooling') {
        $link = Join-Path $hostEntries $name
        $item = Get-Item -LiteralPath $link -Force -ErrorAction SilentlyContinue
        if ($null -ne $item) {
            if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { [IO.Directory]::Delete($link) }
            else { Remove-Item -LiteralPath $link -Recurse -Force }
        }
    }
}
# The test changes USERPROFILE; do not depend on PowerShell module discovery.
# Hash independently of the installer implementation under test.
function Get-TestFileSha256([string] $Path) {
    $algorithm = [System.Security.Cryptography.SHA256]::Create()
    try {
        $stream = [System.IO.File]::OpenRead($Path)
        try {
            return [System.BitConverter]::ToString($algorithm.ComputeHash($stream)).Replace('-', '').ToLowerInvariant()
        } finally { $stream.Dispose() }
    } finally { $algorithm.Dispose() }
}
function Get-Snapshot {
    # Build each path independently: PowerShell's comma binds more tightly than +.
    $bases = @(
        (Join-Path $scratch 't')
        $globalDir
    )
    $lines = foreach ($base in $bases) {
        if (Test-Path -LiteralPath $base -ErrorAction Stop) {
            $rootItem = Get-Item -LiteralPath $base -Force -ErrorAction Stop
            if (-not $rootItem.PSIsContainer -or ($rootItem.Attributes -band [IO.FileAttributes]::ReparsePoint)) { Fail "unsafe snapshot root: $base" }
            "directory $($rootItem.FullName.Substring($scratch.Length))"
            foreach ($item in @(Get-ChildItem -LiteralPath $base -Recurse -Force -ErrorAction Stop)) {
                if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { Fail "unsafe snapshot entry: $($item.FullName)" }
                $relative = $item.FullName.Substring($scratch.Length)
                if ($item.PSIsContainer) { "directory $relative" }
                else { "$relative  $((Get-TestFileSha256 $item.FullName))" }
            }
        }
    }
    return (@($lines) | Sort-Object) -join "`n"
}

try {
    # Exercise the same rejection predicate used by the actual negative cases.
    $probe = [pscustomobject]@{ Code = 1; Output = 'Error: expected test rejection' }
    if (-not (Test-ExpectedRejection $probe 'expected test rejection')) { Fail 'rejection regression: expected rejection not recognized' }
    foreach ($code in 0, 2, 77, 97, 126, 127) {
        $probe.Code = $code
        if (Test-ExpectedRejection $probe 'expected test rejection') { Fail "rejection regression: accepted unrelated exit code $code" }
    }
    $probe.Code = 1
    $probe.Output = 'Error: unrelated environment failure'
    if (Test-ExpectedRejection $probe 'expected test rejection') { Fail 'rejection regression: accepted unrelated error' }
    Pass 'Expected rejection classification'

    # Known SHA256 vectors prove the independent helper reads the actual bytes.
    $hashProbe = Join-Path $scratch 'sha256.fixture'
    [IO.File]::WriteAllBytes($hashProbe, [byte[]](97, 98, 99))
    if ((Get-TestFileSha256 $hashProbe) -cne 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad') {
        Fail 'SHA256 snapshot helper returned an incorrect digest'
    }
    [IO.File]::WriteAllBytes($hashProbe, [byte[]]@())
    if ((Get-TestFileSha256 $hashProbe) -cne 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855') {
        Fail 'SHA256 snapshot helper did not detect changed bytes'
    }
    Remove-Item -LiteralPath $hashProbe -Force
    Pass 'Snapshot SHA256'

    $root = Join-Path $scratch 'package'
    New-Item -ItemType Directory -Path (Join-Path $root 'bin'), (Join-Path $root 'instructions'), (Join-Path $scratch 'home') | Out-Null
    Copy-Item -LiteralPath (Join-Path $repoRoot 'skills') -Destination (Join-Path $root 'skills') -Recurse
    Copy-Item -LiteralPath (Join-Path $repoRoot 'instructions/global-instructions.md') -Destination (Join-Path $root 'instructions')
    foreach ($name in 'work', 'skill') {
        $binary = Join-Path $repoRoot "cli/target/release/$name.exe"
        if (-not (Test-Path -LiteralPath $binary -PathType Leaf) -or ((Get-Item -LiteralPath $binary -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { Fail "Native binary required: $binary" }
        Copy-Item -LiteralPath $binary -Destination (Join-Path $root "bin/$name.exe")
    }
    $info = '{"host":"codex","version":"2.5.0","rust_workspace_version":"3.0.0","target":"x86_64-pc-windows-msvc"}'
    [IO.File]::WriteAllText((Join-Path $root 'release-info.json'), $info)
    $env:USERPROFILE = Join-Path $scratch 'home'
    $baseDir = Join-Path $scratch 't'
    $installDir = Join-Path $baseDir '.agents\agent-work-kit'
    $skills = Join-Path $installDir 'skills'
    $hostEntries = Join-Path $baseDir '.agents/skills'
    $globalDir = Join-Path $scratch 'g'
    $codex = @('--host', 'codex')

    $result = Run ($codex + @('--global-instructions', 'no', '--dry-run'))
    if ($result.Code -ne 0) { Fail "dry run: $($result.Output)" }
    if (Test-Path -LiteralPath (Join-Path $scratch 't')) { Fail 'dry run changed target' }
    Pass 'Dry run'
    $result = Run ($codex + @('--global-instructions', 'no')) @{ INSTALLER_TEST_FAILURE = 'apply-host-work' }
    Assert-Rejected $result 'First-entry rollback' 'injected failure at apply-host-work'
    if ((Test-Path -LiteralPath $installDir) -or (Test-Path -LiteralPath (Join-Path $hostEntries 'work'))) {
        Fail 'first Host entry failure was not rolled back'
    }
    $result = Run ($codex + @('--instructions-dir', $globalDir))
    if ($result.Code -ne 0) { Fail "first install: $($result.Output)" }
    if (Test-Path -LiteralPath (Join-Path $env:USERPROFILE '.agents/skills')) { Fail 'custom install created Home Skill entries' }
    foreach ($path in @('t\.agents\skills\work\SKILL.md', 't\.agents\skills\tooling\SKILL.md', 't\.agents\agent-work-kit\skills\work\instructions\instructions.md', 't\.agents\agent-work-kit\skills\tooling\instructions\instructions.md', 't\.agents\agent-work-kit\skills\shared\bootstrap.md', 't\.agents\agent-work-kit\install-state.json',
            't\.agents\agent-work-kit\bin\work.exe', 't\.agents\agent-work-kit\bin\skill.exe', 'g\AGENTS.md')) {
        if (-not (Test-Path -LiteralPath (Join-Path $scratch $path) -PathType Leaf)) { Fail "missing $path" }
    }
    foreach ($name in 'work', 'tooling') {
        $entryDir = Join-Path $hostEntries $name
        $entry = Get-Item -LiteralPath (Join-Path $entryDir 'SKILL.md') -Force
        if (($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0 -or
            ((Get-Item -LiteralPath $entryDir -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0 -or
            @(Get-ChildItem -LiteralPath $entryDir -Force).Count -ne 1) { Fail 'invalid physical Host entry' }
    }
    foreach ($path in @('t\.agents\agent-work-kit\skills\work\SKILL.md', 't\.agents\agent-work-kit\skills\tooling\SKILL.md', 't\.agents\agent-work-kit\skills\contract', 't\.agents\agent-work-kit\skills\shared\SKILL.md', 't\.agents\agent-work-kit\skills\work\scripts', 't\.agents\agent-work-kit\.agent-work-kit-txn')) {
        if (Test-Path -LiteralPath (Join-Path $scratch $path)) { Fail "unexpected $path" }
    }
    # Prove the snapshot actually covers all three installed roots before using it
    # as evidence for rollback, tamper protection, or crash recovery.
    $snapshotLines = (Get-Snapshot) -split "`n"
    foreach ($path in @(
        (Join-Path $installDir 'install-state.json')
        (Join-Path $globalDir 'AGENTS.md')
        (Join-Path $hostEntries 'work/SKILL.md')
        (Join-Path $hostEntries 'tooling/SKILL.md')
    )) {
        $item = Get-Item -LiteralPath $path -Force -ErrorAction Stop
        $relative = $item.FullName.Substring($scratch.Length)
        $expected = "$relative  $((Get-TestFileSha256 $path))"
        if ($snapshotLines -cnotcontains $expected) { Fail "snapshot omitted installed file or SHA256: $path" }
    }
    Pass 'First installation and snapshot coverage'
    $result = Run ($codex + @('--instructions-dir', $globalDir))
    if ($result.Code -ne 0 -or $result.Output -notmatch 'unchanged') { Fail "reinstall: $($result.Output)" }
    Pass 'Reinstallation'


    & {
        # State reader contract; the actual installer must also safely reject the old schema.
        . (Join-Path $repoRoot 'os-scripts/windows/installer/state/state.ps1')
        . (Join-Path $repoRoot 'os-scripts/windows/installer/target/preflight.ps1')
        $statePath = Join-Path $installDir 'install-state.json'
        $originalState = [IO.File]::ReadAllText($statePath)
        $fixturePath = Join-Path $scratch 'state.fixture'
        $utf8 = [Text.UTF8Encoding]::new($false)
        $hash = '0' * 64
        $fixture = '{"files":[{"sha256":"' + $hash + '","path":"host-skills/tooling/SKILL.md"},{"path":"host-skills/work/SKILL.md","sha256":"' + $hash + '"}],"status":"installed","global_instructions_dir":null,"response_language":"auto","base_dir":"C:\\state","rust_workspace_version":"1.2.3","version":"1.2.3","host":"codex"}'
        [IO.File]::WriteAllText($fixturePath, $fixture, $utf8)
        if ($null -eq (Read-InstallerState -Path $fixturePath)) { Fail 'reordered compact State rejected' }
        [IO.File]::WriteAllText($fixturePath, $fixture.Replace('"host":', '"\u0068ost":'), $utf8)
        if ($null -eq (Read-InstallerState -Path $fixturePath)) { Fail 'valid escaped JSON key rejected' }
        $languageLimits = @(
            ('a' * 256)
            (('\u8a9e' * 85) + 'a')
            ('\ud83d\ude00' * 64)
        )
        foreach ($limit in $languageLimits) {
            $language = (ConvertFrom-Json ('{"value":"' + $limit + '"}')).value
            if ((ConvertTo-InstallerResponseLanguage $language) -cne $language) { Fail 'change a 256-byte response language' }
            [IO.File]::WriteAllText($fixturePath, $fixture.Replace('"auto"', ('"' + $limit + '"')), $utf8)
            if ((Read-InstallerState -Path $fixturePath).response_language -cne $language) { Fail 'reject a 256-byte State response language' }
            $reason = $null
            try { $null = ConvertTo-InstallerResponseLanguage ($language + 'a') } catch { $reason = $_.Exception.Message }
            if ($reason -cne 'response language exceeds 256 UTF-8 bytes') { Fail 'expected byte-limit rejection for a 257-byte response language' }
            [IO.File]::WriteAllText($fixturePath, $fixture.Replace('"auto"', ('"' + $limit + 'a"')), $utf8)
            if ($null -ne (Read-InstallerState -Path $fixturePath)) { Fail 'accept a 257-byte State response language' }
        }
        Pass 'Response language UTF-8 byte limits'
        foreach ($validLanguage in @('"English (US)"', '"quote\"slash\\"')) {
            [IO.File]::WriteAllText($fixturePath, $fixture.Replace('"auto"', $validLanguage), $utf8)
            $decodedLanguage = (ConvertFrom-Json ('{"value":' + $validLanguage + '}')).value
            if ((Read-InstallerState -Path $fixturePath).response_language -cne $decodedLanguage) { Fail 'normalized response language did not round-trip' }
        }
        $invalid = [ordered]@{
            legacySeven = $fixture.Replace(',"response_language":"auto"', '')
            nullLanguage = $fixture.Replace('"response_language":"auto"', '"response_language":null')
            controlLanguage = $fixture.Replace('"auto"', '"\u0085English"')
            paddedLanguage = $fixture.Replace('"response_language":"auto"', '"response_language":" auto"')
            nonCanonicalAuto = $fixture.Replace('"response_language":"auto"', '"response_language":"AUTO"')
            unpairedSurrogate = $fixture.Replace('"response_language":"auto"', '"response_language":"\ud800"')
            legacyBase = $fixture.Replace('"base_dir"', '"install_dir"')
            bothBases = $fixture.Replace('"base_dir":', '"install_dir":"C:\\state","base_dir":')
            relativeBase = $fixture.Replace('"C:\\state"', '"state"')
            illegalBase = $fixture.Replace('"C:\\state"', '"C:\\bad?name"')
            deviceBase = $fixture.Replace('"C:\\state"', '"C:\\NUL"')
            nonNormalizedBase = $fixture.Replace('"C:\\state"', '"C:\\state\\..\\other"')
            duplicateRoot = $fixture.Replace('"host":"codex"', '"host":"codex","\u0068ost":"codex"')
            duplicateField = $fixture.Replace('"path":"host-skills/work/SKILL.md"', '"path":"host-skills/work/SKILL.md","\u0070ath":"host-skills/work/SKILL.md"')
            unknownField = $fixture.Replace('"status":"installed"', '"extra":"x","status":"installed"')
            unknownFileField = $fixture.Replace('"path":"host-skills/work/SKILL.md"', '"extra":"x","path":"host-skills/work/SKILL.md"')
            caseCollision = $fixture.Replace('"host":"codex"', '"HOST":"codex","host":"codex"')
            wrongType = $fixture.Replace('"version":"1.2.3"', '"version":null')
            emptyFiles = [regex]::Replace($fixture, '\[\{.*\}\]', '[]')
            wrongFilesType = [regex]::Replace($fixture, '\[\{.*\}\]', 'null')
            duplicatePath = $fixture.Replace('host-skills/tooling/SKILL.md', 'host-skills/work/SKILL.md')
            invalidPath = $fixture.Replace('host-skills/tooling/SKILL.md', 'skills/../tooling/SKILL.md')
            missingEntry = $fixture.Replace('host-skills/tooling/SKILL.md', 'bin/work.exe')
            wrongHash = $fixture.Replace($hash, 'abc')
            wrongHost = $fixture.Replace('"host":"codex"', '"host":"other"')
            wrongGlobal = $fixture.Replace('"global_instructions_dir":null', '"global_instructions_dir":"C:\\global"')
            invalidJson = $fixture + ','
            missingField = $fixture.Replace(',"host":"codex"', '')
        }
        foreach ($case in $invalid.GetEnumerator()) {
            [IO.File]::WriteAllText($fixturePath, $case.Value, $utf8)
            $grammarRejected = $case.Key -in @('legacyBase', 'bothBases', 'duplicateRoot', 'duplicateField', 'unknownField', 'unknownFileField', 'caseCollision', 'invalidJson', 'unpairedSurrogate')
            $grammarValid = Test-InstallerStateJson ([IO.File]::ReadAllText($fixturePath, $utf8))
            if ($grammarRejected -eq $grammarValid) { Fail "State reader validation: $($case.Key); unexpected JSON grammar result: $grammarValid" }
            if ($null -ne (Read-InstallerState -Path $fixturePath)) { Fail "State reader validation: $($case.Key); expected rejected; actual accepted" }
            [IO.File]::WriteAllText($fixturePath, $fixture, $utf8)
            if ($null -eq (Read-InstallerState -Path $fixturePath)) { Fail "State reader control after $($case.Key)" }
        }

        Pass 'State reader validation'
        $parsedState = ConvertFrom-Json -InputObject $originalState
        [IO.File]::WriteAllText($statePath, (ConvertTo-Json -InputObject $parsedState -Depth 4 -Compress), $utf8)
        $result = Run ($codex + @('--instructions-dir', $globalDir))
        if ($result.Code -ne 0) { Fail "compact State reinstall: $($result.Output)" }
        if ([IO.File]::ReadAllText($statePath) -cne $originalState) { Fail 'State output is not stable' }
        $parsedState.files = @(foreach ($entry in $parsedState.files) { "$($entry.sha256)  $($entry.path)" })
        [IO.File]::WriteAllText($statePath, (ConvertTo-Json -InputObject $parsedState -Depth 4), $utf8)
        $before = Get-Snapshot
        Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir))) 'Legacy State' 'install-state.json is invalid'
        if ((Get-Snapshot) -cne $before) { Fail 'legacy State was modified' }
        [IO.File]::WriteAllText($statePath, $originalState, $utf8)
        Pass 'State serialization'

        # An older transaction is rejected even when it stopped before recording a plan.
        $legacyTx = Join-Path $installDir '.agent-work-kit-txn'
        New-Item -ItemType Directory -Path $legacyTx | Out-Null
        $legacyFormat = Join-Path $legacyTx 'format'
        [IO.File]::WriteAllText($legacyFormat, 'base-directory-v1', $utf8)
        $before = Get-Snapshot
        Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir))) 'Legacy transaction' 'unsafe or unsupported installation transaction'
        if ((Get-Snapshot) -cne $before) { Fail 'legacy transaction was modified' }
        Remove-Item -LiteralPath $legacyFormat
        Remove-Item -LiteralPath $legacyTx
    }

    $before = Get-Snapshot
    foreach ($stage in 'prepare', 'apply-work-moved', 'apply-work', 'apply-shared', 'apply-bin', 'apply-host-work-moved', 'apply-host-work', 'apply-host-tooling', 'verify', 'commit') {
        $result = Run ($codex + @('--instructions-dir', $globalDir)) @{ INSTALLER_TEST_FAILURE = $stage }
        Assert-Rejected $result "Rollback $stage" "injected failure at $stage"
        if ((Get-Snapshot) -ne $before -or (Test-Path -LiteralPath (Join-Path $installDir '.agent-work-kit-txn'))) { Fail "failure at $stage did not restore" }
    }
    # apply-global is only reached when Global Instructions change: our own previous copy is replaceable.
    $globalSource = Join-Path $root 'instructions/global-instructions.md'
    $originalGlobal = [IO.File]::ReadAllBytes($globalSource)
    Add-Content -LiteralPath $globalSource -Value 'updated'
    $beforeGlobal = Get-Snapshot
    $result = Run ($codex + @('--instructions-dir', $globalDir)) @{ INSTALLER_TEST_FAILURE = 'apply-global' }
    Assert-Rejected $result 'Rollback apply-global' 'injected failure at apply-global'
    if ((Get-Snapshot) -ne $beforeGlobal -or (Test-Path -LiteralPath (Join-Path $installDir '.agent-work-kit-txn'))) { Fail 'failure at apply-global did not restore' }
    $result = Run ($codex + @('--instructions-dir', $globalDir))
    if ($result.Code -ne 0) { Fail "replace own Global Instructions: $($result.Output)" }
    if ((Get-TestRenderedGlobalSha256 $globalSource) -ne (Get-TestFileSha256 (Join-Path $globalDir 'AGENTS.md'))) { Fail 'Global Instructions not replaced' }
    [IO.File]::WriteAllBytes($globalSource, $originalGlobal)
    $result = Run ($codex + @('--instructions-dir', $globalDir))
    if ($result.Code -ne 0) { Fail "restore Global Instructions: $($result.Output)" }
    Pass 'Transaction rollback'
    $crashBefore = Get-Snapshot
    foreach ($stage in 'apply-work', 'apply-bin', 'apply-host-work', 'apply-host-tooling', 'verify', 'commit', 'after-commit') {
        $result = Run ($codex + @('--instructions-dir', $globalDir)) @{ INSTALLER_TEST_CRASH = $stage }
        if ($result.Code -ne 97) { Fail "crash injection $stage ($($result.Code))" }
        $result = Run ($codex + @('--instructions-dir', $globalDir))
        if ($result.Code -ne 0) { Fail "recovery after ${stage}: $($result.Output)" }
        if (Test-Path -LiteralPath (Join-Path $installDir '.agent-work-kit-txn')) { Fail "transaction left after $stage" }
        if ((Get-Snapshot) -cne $crashBefore) { Fail "recovery bytes changed after $stage" }
    }

    # An unchanged Global file is still covered by committed recovery.
    $globalFile = Join-Path $globalDir 'AGENTS.md'
    $originalInstalledGlobal = [IO.File]::ReadAllBytes($globalFile)
    $result = Run ($codex + @('--instructions-dir', $globalDir)) @{ INSTALLER_TEST_CRASH = 'after-commit' }
    if ($result.Code -ne 97) { Fail 'committed Global verification probe did not reach commit' }
    [IO.File]::AppendAllText($globalFile, 'external edit')
    $tampered = Get-Snapshot
    Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir))) 'Committed Global verification' 'committed Global Instructions differ'
    if ((Get-Snapshot) -cne $tampered -or -not (Test-Path -LiteralPath (Join-Path $installDir '.agent-work-kit-txn/committed'))) {
        Fail 'committed Global rejection changed content or cleared transaction'
    }
    [IO.File]::WriteAllBytes($globalFile, $originalInstalledGlobal)
    $result = Run ($codex + @('--instructions-dir', $globalDir))
    if ($result.Code -ne 0 -or (Get-Snapshot) -cne $crashBefore) { Fail 'committed Global verification recovery did not restore the baseline' }
    Pass 'Committed Global verification'

    # Changed source proves recovery finishes the new committed state, not old bytes.
    $crashOldSource = [IO.File]::ReadAllBytes($globalSource)
    [IO.File]::AppendAllText($globalSource, "`n# committed crash update`n")
    $crashNewSource = [IO.File]::ReadAllBytes($globalSource)
    $newLanguage = 'French'
    $update = $codex + @('--instructions-dir', $globalDir, '--response-language', $newLanguage)
    $result = Run $update
    if ($result.Code -ne 0) { Fail "publish expected new crash state: $($result.Output)" }
    $crashNew = Get-Snapshot
    if ((Get-TestFileSha256 (Join-Path $globalDir 'AGENTS.md')) -cne
        (Get-TestRenderedGlobalSha256 $globalSource $newLanguage)) { Fail 'changed source was not installed before crash baseline capture' }
    $publishedState = ConvertFrom-Json ([IO.File]::ReadAllText((Join-Path $installDir 'install-state.json')))
    if ($publishedState.response_language -cne $newLanguage) { Fail 'new crash baseline has the wrong response language' }
    if ($crashNew -ceq $crashBefore) { Fail 'changed source did not change installed state' }
    [IO.File]::WriteAllBytes($globalSource, $crashOldSource)
    $result = Run ($codex + @('--instructions-dir', $globalDir, '--response-language', 'auto'))
    if ($result.Code -ne 0 -or (Get-Snapshot) -cne $crashBefore) { Fail 'restore old crash baseline' }
    [IO.File]::WriteAllBytes($globalSource, $crashNewSource)
    $result = Run $update @{ INSTALLER_TEST_CRASH = 'verify' }
    if ($result.Code -ne 97) { Fail "changed-source pre-verify interruption: expected 97, actual $($result.Code): $($result.Output)" }
    if (Test-Path -LiteralPath (Join-Path $installDir '.agent-work-kit-txn/committed')) { Fail 'changed-source pre-verify interruption was already committed' }
    if ((Get-TestFileSha256 (Join-Path $globalDir 'AGENTS.md')) -cne
        (Get-TestRenderedGlobalSha256 $globalSource $newLanguage)) { Fail 'changed-source pre-verify interruption did not apply new bytes' }
    # Stop the next installation before Prepare writes anything, so a fresh
    # installation cannot conceal whether recovery restored the old or new bytes.
    $result = Run $update @{ INSTALLER_TEST_FAILURE = 'prepare' }
    Assert-Rejected $result 'Changed-source pre-verify recovery' 'injected failure at prepare'
    if ((Get-Snapshot) -cne $crashBefore -or (Test-Path -LiteralPath (Join-Path $installDir '.agent-work-kit-txn'))) {
        Fail 'changed-source pre-verify recovery did not restore the exact old state'
    }
    Pass 'Changed-source pre-verify crash recovery'
    $result = Run $update @{ INSTALLER_TEST_CRASH = 'after-commit' }
    if ($result.Code -ne 97) { Fail 'changed-source commit interruption was not injected' }
    $result = Run ($codex + @('--instructions-dir', $globalDir))
    if ($result.Code -ne 0 -or (Get-Snapshot) -cne $crashNew) { Fail 'changed committed crash recovery differs from exact new state' }
    [IO.File]::WriteAllBytes($globalSource, $crashOldSource)
    $result = Run ($codex + @('--instructions-dir', $globalDir, '--response-language', 'auto'))
    if ($result.Code -ne 0 -or (Get-Snapshot) -cne $crashBefore) { Fail 'restore source after committed crash' }
    Pass 'Transaction crash recovery'

    # Reject legacy links and missing or modified physical entries, preserving foreign content.
    $workEntry = Join-Path $hostEntries 'work'
    $entryFile = Join-Path $workEntry 'SKILL.md'
    $entryBytes = [IO.File]::ReadAllBytes($entryFile)
    $foreign = Join-Path $scratch 'foreign'
    New-Item -ItemType Directory -Path $foreign | Out-Null
    [IO.File]::WriteAllText((Join-Path $foreign 'keep.txt'), 'keep')
    Remove-Item -LiteralPath $workEntry -Recurse -Force
    New-Item -ItemType Junction -Path $workEntry -Target $foreign | Out-Null
    Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir))) 'Legacy discovery entry' 'installed content differs from the recorded installation'
    if ((Get-Item -LiteralPath $workEntry -Force).LinkType -cne 'Junction' -or [IO.File]::ReadAllText((Join-Path $foreign 'keep.txt')) -cne 'keep') { Fail 'legacy entry or target changed' }
    [IO.Directory]::Delete($workEntry)
    Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir))) 'Missing discovery entry' 'installed content differs from the recorded installation'
    New-Item -ItemType Directory -Path $workEntry | Out-Null
    [IO.File]::WriteAllBytes($entryFile, $entryBytes)
    [IO.File]::AppendAllText($entryFile, 'tampered')
    $before = Get-Snapshot
    Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir))) 'Modified discovery entry' 'installed content differs from the recorded installation'
    if ((Get-Snapshot) -ne $before) { Fail 'modified entry changed' }
    [IO.File]::WriteAllBytes($entryFile, $entryBytes)
    Pass 'Host entry protection'

    # Unknown content is never taken over.
    Remove-TestHostEntries
    Remove-Item -LiteralPath (Join-Path $scratch 't'), $globalDir -Recurse -Force
    New-Item -ItemType Directory -Path (Join-Path $skills 'work') | Out-Null
    [IO.File]::WriteAllText((Join-Path $skills 'work\notes.txt'), 'mine')
    $before = Get-Snapshot
    Assert-Rejected (Run ($codex + @('--global-instructions', 'no'))) 'Unknown Work content' 'existing content without a valid install state'
    if ((Get-Snapshot) -ne $before) { Fail 'unknown content changed' }
    Pass 'Foreign content protection'
    Remove-Item -LiteralPath (Join-Path $scratch 't') -Recurse -Force
    New-Item -ItemType Directory -Path $globalDir | Out-Null
    [IO.File]::WriteAllText((Join-Path $globalDir 'AGENTS.md'), "user`n")
    Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir))) 'Differing Global Instructions' 'Global Instructions target differs, is unsafe, or needs interactive confirmation'
    if ([IO.File]::ReadAllText((Join-Path $globalDir 'AGENTS.md')) -ne "user`n" -or (Test-Path -LiteralPath (Join-Path $skills 'work'))) { Fail 'Global Instructions run changed state' }
    if ((Run ($codex + @('--global-instructions', 'no'))).Code -ne 0) { Fail 'install without Global Instructions' }
    Add-Content -LiteralPath (Join-Path $hostEntries 'work\SKILL.md') -Value 'x'
    $before = Get-Snapshot
    Assert-Rejected (Run ($codex + @('--global-instructions', 'no'))) 'Modified installation' 'installed content differs from the recorded installation'
    if ((Get-Snapshot) -ne $before) { Fail 'modified installation changed' }
    Pass 'Global Instructions protection'
    Remove-TestHostEntries
    Remove-Item -LiteralPath (Join-Path $scratch 't') -Recurse -Force
    Assert-Rejected (Run @('--host', 'claude')) 'Host mismatch' 'release package Host or platform does not match the selected installation'
    if (Test-Path -LiteralPath (Join-Path $scratch 't')) { Fail 'Host mismatch changed target' }
    Pass 'Host mismatch rejection'

    # A custom base keeps Host entries on the install volume while Global
    # Instructions can participate in the transaction from another volume.
    if (-not [string]::IsNullOrWhiteSpace($originalProfile) -and
        [IO.Path]::GetPathRoot($originalProfile) -ine [IO.Path]::GetPathRoot($installDir)) {
        $crossHome = Join-Path $originalProfile ('.issue-134-cross-drive-' + [guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Path $crossHome -ErrorAction Stop | Out-Null
        $previousProfile = $env:USERPROFILE
        try {
            $env:USERPROFILE = $crossHome
            $crossEntries = $hostEntries
            $result = Run ($codex + @('--global-instructions', 'no'))
            if ($result.Code -ne 0) { Fail "cross-drive first install: $($result.Output)" }
            if (Test-Path -LiteralPath (Join-Path $crossHome '.agents/skills')) { Fail 'cross-drive custom install created Home Skill entries' }
            foreach ($name in 'work', 'tooling') {
                $entry = Join-Path $crossEntries "$name/SKILL.md"
                if (-not (Test-Path -LiteralPath $entry -PathType Leaf) -or
                    ((Get-Item -LiteralPath $entry -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
                    Fail "cross-drive physical Host entry missing: $entry"
                }
            }
            $entryHashes = @{}
            foreach ($name in 'work', 'tooling') { $entryHashes[$name] = (Get-TestFileSha256 (Join-Path $crossEntries "$name/SKILL.md")) }
            $result = Run ($codex + @('--global-instructions', 'no'))
            if ($result.Code -ne 0) { Fail "cross-drive reinstall: $($result.Output)" }
            $result = Run ($codex + @('--global-instructions', 'no')) @{ INSTALLER_TEST_CRASH = 'apply-host-work' }
            if ($result.Code -ne 97) { Fail 'cross-drive Host entry interruption was not injected' }
            $result = Run ($codex + @('--global-instructions', 'no'))
            if ($result.Code -ne 0) { Fail "cross-drive Host entry recovery: $($result.Output)" }
            foreach ($name in 'work', 'tooling') {
                if ((Get-TestFileSha256 (Join-Path $crossEntries "$name/SKILL.md")) -cne $entryHashes[$name]) { Fail 'cross-drive Host entry bytes changed' }
            }
            # Global Instructions live on the Host volume, while the transaction
            # (including its backup) is on the installation volume.
            $crossGlobalDir = Join-Path $crossHome '.codex'
            $crossOptions = $codex + @('--global-instructions', 'yes', '--instructions-dir', $crossGlobalDir)
            $result = Run $crossOptions
            if ($result.Code -ne 0) { Fail "cross-drive Global Instructions install: $($result.Output)" }
            $crossGlobalTarget = Join-Path $crossGlobalDir 'AGENTS.md'
            if (-not (Test-Path -LiteralPath $crossGlobalTarget -PathType Leaf)) { Fail 'cross-drive Global Instructions missing' }
            $crossGlobalHash = (Get-TestFileSha256 $crossGlobalTarget)
            [IO.File]::AppendAllText($globalSource, "`n# cross-drive test update`n")
            $result = Run $crossOptions @{ INSTALLER_TEST_CRASH = 'apply-global-moved' }
            if ($result.Code -ne 97) { Fail "cross-drive crash injection did not interrupt Global replacement: $($result.Output)" }
            if ((Get-TestFileSha256 $crossGlobalTarget) -cne $crossGlobalHash) { Fail 'cross-drive Global backup changed original target' }
            $result = Run $crossOptions
            if ($result.Code -ne 0) { Fail "cross-drive Global replacement recovery: $($result.Output)" }
            if ((Get-TestFileSha256 $crossGlobalTarget) -cne (Get-TestRenderedGlobalSha256 $globalSource)) {
                Fail 'cross-drive Global replacement did not publish the new source'
            }
            if (Test-Path -LiteralPath (Join-Path $installDir '.agent-work-kit-txn')) { Fail 'cross-drive Recovery left a transaction' }
            if (Test-Path -LiteralPath ($crossGlobalTarget + '.agent-work-kit-tmp')) { Fail 'cross-drive Global temporary file remains' }
            [IO.File]::WriteAllBytes($globalSource, $originalGlobal)
            Pass 'Cross-volume recovery'
        } finally {
            $env:USERPROFILE = $previousProfile
            if (Test-Path -LiteralPath $installDir) { Remove-Item -LiteralPath $installDir -Recurse -Force }
            if (Test-Path -LiteralPath $crossHome) { Remove-Item -LiteralPath $crossHome -Recurse -Force }
        }
    } else {
        Write-Output '[SKIP] Cross-volume recovery: No separate Home volume available.'
    }
    Write-Output 'Installer core tests passed.'
} finally {
    Remove-TestHostEntries
    $env:USERPROFILE = $originalProfile
    if ((Resolve-Path -LiteralPath $scratch).Path -eq $resolved) { Remove-Item -LiteralPath $resolved -Recurse -Force }
}
