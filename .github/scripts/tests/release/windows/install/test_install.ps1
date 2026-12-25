$ErrorActionPreference = 'Stop'
$caseTimer = [Diagnostics.Stopwatch]::StartNew()
$snapshotTicks = 0L
$snapshotCount = 0
$snapshotFailures = 0
function Write-Timing([string] $Name, [string] $Outcome) {
    $seconds = $caseTimer.Elapsed.TotalSeconds.ToString('F3', [Globalization.CultureInfo]::InvariantCulture)
    [Console]::Error.WriteLine(('[Timing] platform=windows-x64-msvc scope=installer-core operation="{0}" duration_seconds={1} outcome={2}' -f $Name, $seconds, $Outcome))
    $caseTimer.Restart()
}
# Installer core scenarios on a temporary target with native Work and Skill binaries from the preceding build.
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '../../../../../..')).Path
. (Join-Path $repoRoot 'os-scripts/windows/installer/contract.ps1')
Import-InstallerContract (Join-Path $repoRoot 'os-scripts/common/installer')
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
function Pass([string] $Message, [string] $Operation) { Write-Timing $Operation completed; Write-Output "[PASS] $Message" }
function Assert-NoPending([string] $Case) {
    foreach ($path in @($tx, (Join-Path $installDir '.agent-work-kit-txn'))) {
        if (Get-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue) { Fail "$Case left transaction: $path" }
    }
}
function Assert-InterruptedRoots([string] $Stage) {
    if (-not [IO.File]::Exists((Join-Path $tx 'plan')) -or -not [IO.File]::Exists((Join-Path $tx 'staged/state')) -or
        [IO.File]::Exists((Join-Path $tx 'committed'))) { Fail "${Stage}: invalid precommit journal" }
    $progress = 'published'
    foreach ($name in 'root', 'host-work', 'host-tooling') {
        $final = if ($name -eq 'root') { $installDir } else { Join-Path $hostEntries ($name.Substring(5)) }
        if ($Stage -eq "apply-$name-moved") { $progress = 'moved' }
        $backup = [IO.Directory]::Exists((Join-Path $tx "backup/$name"))
        $staged = [IO.Directory]::Exists((Join-Path $tx "staged/$name"))
        $present = [IO.Directory]::Exists($final)
        if ($backup -ne ($progress -ne 'staged') -or $staged -ne ($progress -ne 'published') -or
            $present -ne ($progress -ne 'moved')) { Fail "${Stage}: wrong $name $progress layout" }
        if ($Stage -eq "apply-$name" -or $progress -eq 'moved') { $progress = 'staged' }
    }
}
function Assert-ChangedSourceJournal([string] $Stage) {
    if (-not [IO.File]::Exists((Join-Path $tx 'plan')) -or [IO.File]::Exists($rawState)) {
        Fail "${Stage}: missing plan or premature State publication"
    }
    if ((Get-TestFileSha256 (Join-Path $tx 'backup/root/install-state.json')) -cne $oldStateHash -or
        (Get-TestFileSha256 (Join-Path $tx 'staged/state')) -cne $newStateHash) {
        Fail "${Stage}: wrong State backup or staged bytes"
    }
    if ((Get-TestFileSha256 (Join-Path $tx 'backup/global')) -cne $oldGlobalHash -or
        (Get-TestFileSha256 (Join-Path $tx 'staged/global')) -cne $newGlobalHash -or
        (Get-TestFileSha256 $globalFile) -cne $newGlobalHash) {
        Fail "${Stage}: wrong Global backup, staged or published bytes"
    }
}
function Run([string[]] $Arguments, [hashtable] $Environment = @{}) {
    foreach ($key in $Environment.Keys) { Set-Item -Path "env:$key" -Value $Environment[$key] }
    # Expected failures write to stderr; with 'Stop' the merged stderr would throw instead of returning the exit code.
    $ErrorActionPreference = 'Continue'
    $timer = [Diagnostics.Stopwatch]::new()
    $exitCode = 'unavailable'
    $injection = if ($Environment['INSTALLER_TEST_CRASH']) { $Environment['INSTALLER_TEST_CRASH'] }
        elseif ($Environment['INSTALLER_TEST_FAILURE']) { $Environment['INSTALLER_TEST_FAILURE'] }
        else { 'none' }
    try {
        $timer.Start()
        $output = & powershell.exe -NoProfile -File $core -Mode package -Root $root @Arguments --non-interactive --base-dir $baseDir 2>&1
        $exitCode = $LASTEXITCODE
        $timer.Stop()
        return [pscustomobject]@{ Code = $exitCode; Output = ($output | Out-String) }
    } finally {
        foreach ($key in $Environment.Keys) { Remove-Item -Path "env:$key" -ErrorAction SilentlyContinue }
        $seconds = $timer.Elapsed.TotalSeconds.ToString('F3', [Globalization.CultureInfo]::InvariantCulture)
        [Console]::Error.WriteLine("[Timing] platform=windows-x64-msvc scope=installer-core operation=installer-process injection=$injection duration_seconds=$seconds exit_code=$exitCode")
    }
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
$snapshotProcess = $null
function Get-Snapshot {
    $started = [Diagnostics.Stopwatch]::GetTimestamp()
    $script:snapshotCount++
    try {
        if ($null -eq $script:snapshotProcess) {
            $snapshotScript = Join-Path $repoRoot '.github/scripts/release/installer_snapshot.py'
            $start = [Diagnostics.ProcessStartInfo]::new()
            $start.FileName = @(Get-Command python -CommandType Application)[0].Source
            $start.Arguments = "-B -X utf8 `"$snapshotScript`" windows `"$scratch`" --stream"
            $start.UseShellExecute = $false
            $start.RedirectStandardInput = $true
            $start.RedirectStandardOutput = $true
            $script:snapshotProcess = [Diagnostics.Process]::Start($start)
        }
        $snapshotProcess.StandardInput.WriteLine('snapshot')
        $response = $snapshotProcess.StandardOutput.ReadLineAsync()
        if (-not $response.Wait(30000)) { Fail 'snapshot process timed out' }
        if ($null -eq $response.Result) { Fail 'snapshot process exited without a result' }
        return [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($response.Result))
    } catch {
        $script:snapshotFailures++
        throw
    } finally {
        $script:snapshotTicks += [Diagnostics.Stopwatch]::GetTimestamp() - $started
    }
}

Write-Timing prepare-scratch completed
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
    Pass 'Expected rejection classification' expected-rejection-classification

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
    Pass 'Snapshot SHA256' windows-snapshot-sha256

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
    $tx = Join-Path (Split-Path -Parent $installDir) '.agent-work-kit-txn'
    $skills = Join-Path $installDir 'skills'
    $hostEntries = Join-Path $baseDir '.agents/skills'
    $globalDir = Join-Path $scratch 'g'
    $codex = @('--host', 'codex')
    Write-Timing prepare-package completed

    $result = Run ($codex + @('--global-instructions', 'no', '--dry-run'))
    if ($result.Code -ne 0) { Fail "dry run: $($result.Output)" }
    if (Test-Path -LiteralPath (Join-Path $scratch 't')) { Fail 'dry run changed target' }
    Pass 'Dry run' dry-run
    New-Item -ItemType Directory -Path $baseDir | Out-Null
    $firstBefore = Get-Snapshot
    $result = Run ($codex + @('--global-instructions', 'no')) @{ INSTALLER_TEST_FAILURE = 'apply-host-work' }
    Assert-Rejected $result 'First-entry rollback' 'injected failure at apply-host-work'
    if ((Get-Snapshot) -cne $firstBefore) { Fail 'first-entry rollback changed custom Base' }
    foreach ($path in @((Join-Path $env:USERPROFILE '.agents'), (Join-Path $env:USERPROFILE '.codex'),
            $installDir, (Join-Path $hostEntries 'work'), (Join-Path $hostEntries 'tooling'),
            (Join-Path (Split-Path -Parent $installDir) '.agent-work-kit-txn'),
            (Join-Path $installDir '.agent-work-kit-txn'), (Join-Path $globalDir 'AGENTS.md'))) {
        if (Get-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue) {
            Fail "first Host entry failure left a resource: $path"
        }
    }
    Pass 'First-entry rollback' first-install-rollback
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
    $sourceSkills = Join-Path $root 'skills'
    $installedSkills = Join-Path $installDir 'skills'
    $expectedSkills = @(
        foreach ($name in 'work', 'tooling', 'shared') {
            $name
            Get-ChildItem -LiteralPath (Join-Path $sourceSkills $name) -Recurse -Force | ForEach-Object {
                $relative = $_.FullName.Substring($sourceSkills.Length + 1).Replace('\', '/')
                if ($relative -cnotin 'work/SKILL.md', 'tooling/SKILL.md') { $relative }
            }
        }
    )
    $actualSkills = @(Get-ChildItem -LiteralPath $installedSkills -Recurse -Force | ForEach-Object {
        $relative = $_.FullName.Substring($installedSkills.Length + 1).Replace('\', '/')
        $source = Get-Item -LiteralPath (Join-Path $sourceSkills $relative) -Force -ErrorAction SilentlyContinue
        if ($null -eq $source -or $_.PSIsContainer -ne $source.PSIsContainer -or
            ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            (-not $_.PSIsContainer -and (Get-TestFileSha256 $_.FullName) -cne (Get-TestFileSha256 $source.FullName))) {
            Fail "unexpected or different Skill resource: $relative"
        }
        $relative
    })
    if (($expectedSkills | Sort-Object) -join '|' -cne (($actualSkills | Sort-Object) -join '|')) {
        Fail 'installed Skills differ from source resources'
    }
    if (((Get-ChildItem -LiteralPath $installDir -Force).Name | Sort-Object) -join '|' -cne 'bin|install-state.json|skills' -or
        ((Get-ChildItem -LiteralPath (Join-Path $installDir 'bin') -Force).Name | Sort-Object) -join '|' -cne 'skill.exe|work.exe') {
        Fail 'unexpected installation or CLI resource'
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
    Pass 'First installation and snapshot coverage' first-install
    $result = Run ($codex + @('--instructions-dir', $globalDir))
    if ($result.Code -ne 0 -or $result.Output -notmatch 'unchanged') { Fail "reinstall: $($result.Output)" }
    Pass 'Reinstallation' reinstallation

    $before = Get-Snapshot
    $openBinary = [IO.File]::OpenRead((Join-Path $installDir 'bin/work.exe'))
    try {
        Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir))) 'Binary in use' 'installed work binary is in use'
    } finally { $openBinary.Dispose() }
    if ((Get-Snapshot) -cne $before) { Fail 'binary in use changed the installation' }
    Pass 'Binary in use' binary-in-use

    $parent = [IO.DirectoryInfo]::new((Split-Path -Parent $installDir))
    $accessSection = [Security.AccessControl.AccessControlSections]::Access
    $restrictedAccess = $parent.GetAccessControl($accessSection)
    $sidType = [Security.Principal.SecurityIdentifier]
    $originalRules = @($restrictedAccess.GetAccessRules($true, $true, $sidType))
    $originalProtection = $restrictedAccess.AreAccessRulesProtected
    $user = [Security.Principal.WindowsIdentity]::GetCurrent().User
    $rule = [Security.AccessControl.FileSystemAccessRule]::new($user, 'CreateDirectories', 'Deny')
    $restrictedAccess.AddAccessRule($rule)
    try {
        $parent.SetAccessControl($restrictedAccess)
        Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir))) 'Unwritable transaction parent' 'denied'
    } finally {
        # Remove only the explicit test rule, preserving the inherited DACL.
        $currentAccess = $parent.GetAccessControl($accessSection)
        $currentAccess.RemoveAccessRuleSpecific($rule)
        $parent.SetAccessControl($currentAccess)
    }
    $restoredAccess = $parent.GetAccessControl($accessSection)
    $restoredRules = @($restoredAccess.GetAccessRules($true, $true, $sidType))
    $ruleChanges = Compare-Object -ReferenceObject $originalRules -DifferenceObject $restoredRules -Property @(
        'IdentityReference', 'AccessControlType', 'FileSystemRights', 'IsInherited', 'InheritanceFlags', 'PropagationFlags'
    )
    if ($ruleChanges -or $restoredAccess.AreAccessRulesProtected -ne $originalProtection) {
        Fail "unwritable transaction parent did not restore access rules or inheritance: $($ruleChanges | Format-List | Out-String)"
    }
    if ((Get-Snapshot) -cne $before) { Fail 'unwritable transaction parent changed the installation' }
    $result = Run ($codex + @('--instructions-dir', $globalDir))
    if ($result.Code -ne 0) { Fail "reinstall after restoring transaction parent access: $($result.Output)" }
    Pass 'Unwritable transaction parent' unwritable-transaction-parent
    $before = Get-Snapshot
    Push-Location (Join-Path $skills 'work')
    try {
        Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir))) 'Overlapping working directory' 'installation target contains the source or working directory'
    } finally { Pop-Location }
    if ((Get-Snapshot) -cne $before) { Fail 'overlapping working directory changed the installation' }
    Write-Timing overlapping-working-directory completed


    & {
        # State reader contract; the actual installer must also safely reject an invalid State schema.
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
        Pass 'Response language UTF-8 byte limits' response-language-utf8-byte-limits
        foreach ($validLanguage in @('"English (US)"', '"quote\"slash\\"')) {
            [IO.File]::WriteAllText($fixturePath, $fixture.Replace('"auto"', $validLanguage), $utf8)
            $decodedLanguage = (ConvertFrom-Json ('{"value":' + $validLanguage + '}')).value
            if ((Read-InstallerState -Path $fixturePath).response_language -cne $decodedLanguage) { Fail 'normalized response language did not round-trip' }
        }
        $invalid = [ordered]@{
            nullLanguage = $fixture.Replace('"response_language":"auto"', '"response_language":null')
            controlLanguage = $fixture.Replace('"auto"', '"\u0085English"')
            paddedLanguage = $fixture.Replace('"response_language":"auto"', '"response_language":" auto"')
            nonCanonicalAuto = $fixture.Replace('"response_language":"auto"', '"response_language":"AUTO"')
            unpairedSurrogate = $fixture.Replace('"response_language":"auto"', '"response_language":"\ud800"')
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
            $grammarRejected = $case.Key -in @('duplicateRoot', 'duplicateField', 'unknownField', 'unknownFileField', 'caseCollision', 'invalidJson', 'unpairedSurrogate')
            $grammarValid = Test-InstallerStateJson ([IO.File]::ReadAllText($fixturePath, $utf8))
            if ($grammarRejected -eq $grammarValid) { Fail "State reader validation: $($case.Key); unexpected JSON grammar result: $grammarValid" }
            if ($null -ne (Read-InstallerState -Path $fixturePath)) { Fail "State reader validation: $($case.Key); expected rejected; actual accepted" }
            [IO.File]::WriteAllText($fixturePath, $fixture, $utf8)
            if ($null -eq (Read-InstallerState -Path $fixturePath)) { Fail "State reader control after $($case.Key)" }
        }

        Pass 'State reader validation' state-reader-validation
        $parsedState = ConvertFrom-Json -InputObject $originalState
        [IO.File]::WriteAllText($statePath, (ConvertTo-Json -InputObject $parsedState -Depth 4 -Compress), $utf8)
        $result = Run ($codex + @('--instructions-dir', $globalDir))
        if ($result.Code -ne 0) { Fail "compact State reinstall: $($result.Output)" }
        if ([IO.File]::ReadAllText($statePath) -cne $originalState) { Fail 'State output is not stable' }
        $parsedState.files = @('invalid record')
        [IO.File]::WriteAllText($statePath, (ConvertTo-Json -InputObject $parsedState -Depth 4), $utf8)
        if ($null -ne (Read-InstallerState -Path $statePath)) { Fail 'invalid Manifest accepted by State reader' }
        $result = Run ($codex + @('--instructions-dir', $globalDir))
        if ($result.Code -ne 0 -or [IO.File]::ReadAllText($statePath) -cne $originalState) { Fail 'invalid State repair failed' }
        Pass 'State serialization' state-serialization

        # Unsupported journals are preserved; only current transactions can recover.
        $legacyTx = Join-Path $installDir '.agent-work-kit-txn'
        New-Item -ItemType Directory -Path $legacyTx | Out-Null
        $legacyFormat = Join-Path $legacyTx 'format'
        [IO.File]::WriteAllText($legacyFormat, 'unrecognized journal', $utf8)
        $before = Get-Snapshot
        Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir))) 'Unsupported transaction' 'unsupported legacy installation transaction; preserved for review'
        Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir, '--dry-run'))) 'Unsupported transaction dry run' 'unsupported legacy installation transaction; preserved for review'
        if ((Get-Snapshot) -cne $before) { Fail 'unsupported transaction was modified' }
        $currentTx = Join-Path (Split-Path -Parent $installDir) '.agent-work-kit-txn'
        New-Item -ItemType Directory -Path $currentTx | Out-Null
        [IO.File]::WriteAllText((Join-Path $currentTx 'format'), 'host-directory-v3', $utf8)
        $before = Get-Snapshot
        Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir))) 'Both pending locations' 'unsupported legacy installation transaction; preserved for review'
        if ((Get-Snapshot) -cne $before) { Fail 'pending transactions changed during rejection' }
        Remove-Item -LiteralPath $legacyFormat
        Remove-Item -LiteralPath $legacyTx
        $before = Get-Snapshot
        Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir, '--dry-run'))) 'Pending current dry run' 'dry run cannot resolve a pending installation transaction'
        if ((Get-Snapshot) -cne $before) { Fail 'pending current transaction changed during dry run' }
        $result = Run ($codex + @('--instructions-dir', $globalDir))
        if ($result.Code -ne 0 -or (Test-Path -LiteralPath $currentTx)) { Fail "current recovery failed: $($result.Output)" }
        Pass 'Unsupported transaction preserved and current transaction recovered' unsupported-transaction-and-recovery

    }

    $before = Get-Snapshot
    foreach ($stage in 'prepare', 'apply-root-moved', 'apply-root', 'apply-host-work-moved', 'apply-host-work', 'apply-host-tooling-moved', 'apply-host-tooling', 'verify', 'commit') {
        $result = Run ($codex + @('--instructions-dir', $globalDir)) @{ INSTALLER_TEST_FAILURE = $stage }
        Assert-Rejected $result "Rollback $stage" "injected failure at $stage"
        if ((Get-Snapshot) -cne $before) { Fail "failure at $stage did not restore" }
        Assert-NoPending "Rollback $stage"
    }
    $globalSource = Join-Path $root 'instructions/global-instructions.md'
    Pass 'Transaction rollback' transaction-rollback
    $crashBefore = $before
    foreach ($stage in 'apply-root-moved', 'apply-root', 'apply-host-work-moved', 'apply-host-work', 'apply-host-tooling-moved', 'apply-host-tooling', 'verify', 'commit') {
        $result = Run ($codex + @('--instructions-dir', $globalDir)) @{ INSTALLER_TEST_CRASH = $stage }
        if ($result.Code -ne 97) { Fail "crash injection $stage ($($result.Code)): $($result.Output)" }
        Assert-InterruptedRoots $stage
        $result = Run ($codex + @('--instructions-dir', $globalDir))
        if ($result.Code -ne 0) { Fail "recovery after ${stage}: $($result.Output)" }
        Assert-NoPending "Recovery $stage"
        if ((Get-Snapshot) -cne $crashBefore) { Fail "recovery bytes changed after $stage" }
    }

    Pass 'Precommit crash recovery' transaction-precommit-recovery
    # An unchanged Global file is still covered by committed recovery.
    $globalFile = Join-Path $globalDir 'AGENTS.md'
    $originalInstalledGlobal = [IO.File]::ReadAllBytes($globalFile)
    $result = Run ($codex + @('--instructions-dir', $globalDir)) @{ INSTALLER_TEST_CRASH = 'after-commit' }
    if ($result.Code -ne 97) { Fail 'committed Global verification probe did not reach commit' }
    [IO.File]::AppendAllText($globalFile, 'external edit')
    $tampered = Get-Snapshot
    Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir))) 'Committed Global verification' 'committed Global Instructions differ'
    if ((Get-Snapshot) -cne $tampered -or -not (Test-Path -LiteralPath (Join-Path (Split-Path -Parent $installDir) '.agent-work-kit-txn/committed'))) {
        Fail 'committed Global rejection changed content or cleared transaction'
    }
    [IO.File]::WriteAllBytes($globalFile, $originalInstalledGlobal)
    $committedRoot = Join-Path $skills 'work/instructions/instructions.md'
    $originalCommittedRoot = [IO.File]::ReadAllBytes($committedRoot)
    [IO.File]::AppendAllText($committedRoot, "`nexternal edit`n")
    $tampered = Get-Snapshot
    Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir))) 'Committed Work verification' 'committed resources differ from the transaction State'
    $stagedState = Join-Path (Split-Path -Parent $installDir) '.agent-work-kit-txn/staged/state'
    if ((Get-Snapshot) -cne $tampered -or -not (Test-Path -LiteralPath $stagedState)) {
        Fail 'committed Work rejection changed content or published State'
    }
    [IO.File]::WriteAllBytes($committedRoot, $originalCommittedRoot)
    $result = Run ($codex + @('--instructions-dir', $globalDir))
    Assert-NoPending 'Committed Global verification'
    if ($result.Code -ne 0 -or (Get-Snapshot) -cne $crashBefore) { Fail 'committed Global verification recovery did not restore the baseline' }
    Pass 'Committed Global verification' committed-resource-verification

    # Changed source proves recovery finishes the new committed state, not old bytes.
    $crashOldSource = [IO.File]::ReadAllBytes($globalSource)
    $rawState = Join-Path $installDir 'install-state.json'
    $oldStateHash = Get-TestFileSha256 $rawState
    $oldGlobalHash = Get-TestFileSha256 $globalFile
    [IO.File]::AppendAllText($globalSource, "`n# committed crash update`n")
    $crashNewSource = [IO.File]::ReadAllBytes($globalSource)
    $newLanguage = 'French'
    $update = $codex + @('--instructions-dir', $globalDir, '--response-language', $newLanguage)
    $result = Run $update @{ INSTALLER_TEST_FAILURE = 'apply-global' }
    Assert-Rejected $result 'Rollback apply-global' 'injected failure at apply-global'
    if ((Get-Snapshot) -cne $crashBefore) { Fail 'failure at apply-global did not restore' }
    Assert-NoPending 'Rollback apply-global'
    Pass 'Changed-source Global rollback' changed-source-global-rollback
    $result = Run $update
    if ($result.Code -ne 0) { Fail "publish expected new crash state: $($result.Output)" }
    $crashNew = Get-Snapshot
    $newStateHash = Get-TestFileSha256 $rawState
    $newGlobalHash = Get-TestRenderedGlobalSha256 $globalSource $newLanguage
    if ((Get-TestFileSha256 $globalFile) -cne $newGlobalHash) { Fail 'changed source was not installed before crash baseline capture' }
    $publishedState = ConvertFrom-Json ([IO.File]::ReadAllText((Join-Path $installDir 'install-state.json')))
    if ($publishedState.response_language -cne $newLanguage) { Fail 'new crash baseline has the wrong response language' }
    if ($crashNew -ceq $crashBefore) { Fail 'changed source did not change installed state' }
    [IO.File]::WriteAllBytes($globalSource, $crashOldSource)
    $result = Run ($codex + @('--instructions-dir', $globalDir, '--response-language', 'auto'))
    if ($result.Code -ne 0 -or (Get-Snapshot) -cne $crashBefore) { Fail 'restore old crash baseline' }
    [IO.File]::WriteAllBytes($globalSource, $crashNewSource)
    $result = Run $update @{ INSTALLER_TEST_CRASH = 'verify' }
    if ($result.Code -ne 97) { Fail "changed-source pre-verify interruption: expected 97, actual $($result.Code): $($result.Output)" }
    if (Test-Path -LiteralPath (Join-Path (Split-Path -Parent $installDir) '.agent-work-kit-txn/committed')) { Fail 'changed-source pre-verify interruption was already committed' }
    Assert-ChangedSourceJournal verify
    # Stop the next installation before Prepare writes anything, so a fresh
    # installation cannot conceal whether recovery restored the old or new bytes.
    $result = Run $update @{ INSTALLER_TEST_FAILURE = 'prepare' }
    Assert-Rejected $result 'Changed-source pre-verify recovery' 'injected failure at prepare'
    if ((Get-Snapshot) -cne $crashBefore -or (Test-Path -LiteralPath (Join-Path (Split-Path -Parent $installDir) '.agent-work-kit-txn'))) {
        Fail 'changed-source pre-verify recovery did not restore the exact old state'
    }
    Assert-NoPending 'Changed-source pre-verify recovery'
    Pass 'Changed-source pre-verify crash recovery' changed-source-precommit-recovery
    $result = Run $update @{ INSTALLER_TEST_CRASH = 'after-commit' }
    if ($result.Code -ne 97) { Fail 'changed-source commit interruption was not injected' }
    if (-not [IO.File]::Exists((Join-Path $tx 'committed'))) { Fail 'changed-source commit marker missing' }
    Assert-ChangedSourceJournal after-commit
    $result = Run ($codex + @('--instructions-dir', $globalDir))
    if ($result.Code -ne 0 -or (Get-Snapshot) -cne $crashNew) { Fail 'changed committed crash recovery differs from exact new state' }
    Assert-NoPending 'Changed committed crash recovery'
    [IO.File]::WriteAllBytes($globalSource, $crashOldSource)
    $result = Run ($codex + @('--instructions-dir', $globalDir, '--response-language', 'auto'))
    if ($result.Code -ne 0 -or (Get-Snapshot) -cne $crashBefore) { Fail 'restore source after committed crash' }
    Pass 'Transaction crash recovery' changed-source-postcommit-recovery

    foreach ($stage in 'apply-state-moved', 'apply-state', 'cleanup') {
        $result = Run ($codex + @('--instructions-dir', $globalDir)) @{ INSTALLER_TEST_CRASH = $stage }
        $marker = Join-Path (Split-Path -Parent $installDir) '.agent-work-kit-txn/committed'
        if ($result.Code -ne 97 -or -not (Test-Path -LiteralPath $marker)) {
            Fail "committed interruption at $stage did not leave a recoverable journal"
        }
        if (-not [IO.File]::Exists((Join-Path $tx 'plan')) -or -not [IO.Directory]::Exists((Join-Path $tx 'backup/root'))) {
            Fail "${stage}: missing plan or backup"
        }
        $staged = [IO.File]::Exists((Join-Path $tx 'staged/state'))
        $published = [IO.File]::Exists((Join-Path $installDir 'install-state.json'))
        if ($staged -ne ($stage -eq 'apply-state-moved') -or $published -eq $staged) { Fail "${stage}: wrong State publication boundary" }
        $result = Run ($codex + @('--instructions-dir', $globalDir))
        Assert-NoPending "Recovery $stage"
        if ($result.Code -ne 0 -or (Get-Snapshot) -cne $crashBefore) { Fail "complete committed interruption at $stage" }
    }
    Pass 'State publication and cleanup crash recovery' state-publication-cleanup-recovery

    # Unsafe links remain protected; missing and modified physical entries are repaired.
    $workEntry = Join-Path $hostEntries 'work'
    $entryFile = Join-Path $workEntry 'SKILL.md'
    $entryBytes = [IO.File]::ReadAllBytes($entryFile)
    $toolingFile = Join-Path $hostEntries 'tooling/SKILL.md'
    $toolingBytes = [IO.File]::ReadAllBytes($toolingFile)
    $foreign = Join-Path $scratch 'foreign'
    New-Item -ItemType Directory -Path $foreign | Out-Null
    [IO.File]::WriteAllText((Join-Path $foreign 'keep.txt'), 'keep')
    Remove-Item -LiteralPath $workEntry -Recurse -Force
    New-Item -ItemType Junction -Path $workEntry -Target $foreign | Out-Null
    Assert-Rejected (Run ($codex + @('--instructions-dir', $globalDir))) 'Unsafe discovery junction' 'unsafe installation target'
    if ((Get-Item -LiteralPath $workEntry -Force).LinkType -cne 'Junction' -or [IO.File]::ReadAllText((Join-Path $foreign 'keep.txt')) -cne 'keep') { Fail 'unsafe discovery junction or target changed' }
    [IO.Directory]::Delete($workEntry)
    $result = Run ($codex + @('--instructions-dir', $globalDir))
    if ($result.Code -ne 0 -or [Convert]::ToBase64String([IO.File]::ReadAllBytes($entryFile)) -cne [Convert]::ToBase64String($entryBytes)) { Fail 'missing entry repair' }
    [IO.File]::AppendAllText($entryFile, 'tampered')
    $result = Run ($codex + @('--instructions-dir', $globalDir, '--response-language', 'French'))
    if ($result.Code -ne 0 -or [Convert]::ToBase64String([IO.File]::ReadAllBytes($entryFile)) -cne [Convert]::ToBase64String($entryBytes)) { Fail 'modified entry repair' }
    [IO.File]::AppendAllText($entryFile, 'tampered again')
    $result = Run ($codex + @('--instructions-dir', $globalDir))
    $settings = [IO.File]::ReadAllText((Join-Path $installDir 'install-state.json')) | ConvertFrom-Json
    if ($result.Code -ne 0 -or $settings.response_language -cne 'French') { Fail 'modified entry prevented State inheritance' }
    if ([Convert]::ToBase64String([IO.File]::ReadAllBytes($entryFile)) -cne [Convert]::ToBase64String($entryBytes) -or
        (Get-TestFileSha256 $globalFile) -cne (Get-TestRenderedGlobalSha256 $globalSource 'French')) {
        Fail 'inherited entry repair or Global language'
    }
    Pass 'Host entry repair and protection' host-entry-repair

    Remove-Item -LiteralPath $rawState
    $customRoot = Join-Path $installDir 'custom'
    $customPaths = @($customRoot, (Join-Path $skills 'work/empty'), (Join-Path $hostEntries 'work/empty'), (Join-Path $hostEntries 'tooling/empty'))
    $thirdParty = Join-Path $hostEntries 'third-party'
    New-Item -ItemType Directory -Path ($customPaths + $thirdParty) | Out-Null
    [IO.File]::WriteAllText((Join-Path $customRoot 'notes.txt'), 'outside skills')
    $notes = Join-Path $skills 'work/notes.txt'
    [IO.File]::WriteAllText($notes, 'mine')
    [IO.File]::WriteAllText((Join-Path $thirdParty 'keep.txt'), 'keep')
    foreach ($name in 'work', 'tooling') {
        $extra = Join-Path $hostEntries "$name/extra.txt"
        [IO.File]::WriteAllText($extra, 'extra')
        $customPaths += $extra
    }
    $noGlobal = $codex + @('--global-instructions', 'no')
    $before = Get-Snapshot
    Assert-Rejected (Run $noGlobal @{ INSTALLER_TEST_FAILURE = 'verify' }) 'Rollback without State' 'injected failure at verify'
    if ((Get-Snapshot) -cne $before) { Fail 'rollback without State changed the installation' }
    [IO.File]::WriteAllText($rawState, 'invalid state')
    $before = Get-Snapshot
    Assert-Rejected (Run $noGlobal @{ INSTALLER_TEST_FAILURE = 'commit' }) 'Rollback invalid State' 'injected failure at commit'
    if ((Get-Snapshot) -cne $before) { Fail 'rollback with invalid State changed the installation' }
    if ((Run $noGlobal).Code -ne 0 -or @(($customPaths + $notes) | Where-Object { Test-Path -LiteralPath $_ }).Count -ne 0 -or
        [IO.File]::ReadAllText((Join-Path $thirdParty 'keep.txt')) -cne 'keep') { Fail 'wrong directory replacement scope' }
    if ([Convert]::ToBase64String([IO.File]::ReadAllBytes($entryFile)) -cne [Convert]::ToBase64String($entryBytes) -or
        [Convert]::ToBase64String([IO.File]::ReadAllBytes($toolingFile)) -cne [Convert]::ToBase64String($toolingBytes)) {
        Fail 'replacement changed Host entry bytes'
    }
    & {
        . (Join-Path $repoRoot 'os-scripts/windows/installer/state/state.ps1')
        . (Join-Path $repoRoot 'os-scripts/windows/installer/target/preflight.ps1')
        if ($null -eq (Read-InstallerState -Path $rawState)) { Fail 'repair did not write valid State' }
        if ((ConvertFrom-Json ([IO.File]::ReadAllText($rawState))).response_language -cne 'auto') { Fail 'invalid State did not reset language' }
    }
    foreach ($path in @((Join-Path (Split-Path -Parent $installDir) '.agent-work-kit-txn'),
            (Join-Path $installDir '.agent-work-kit-txn'))) {
        if (Get-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue) { Fail "repair left a transaction: $path" }
    }
    Pass 'Directory replacement and raw rollback' managed-content-replacement
    Remove-Item -LiteralPath $globalDir -Recurse -Force
    Remove-Item -LiteralPath (Join-Path $scratch 't') -Recurse -Force
    New-Item -ItemType Directory -Path $globalDir | Out-Null
    [IO.File]::WriteAllText((Join-Path $globalDir 'AGENTS.md'), "user`n")
    $result = Run ($codex + @('--instructions-dir', $globalDir))
    if ($result.Code -ne 0 -or -not $result.Output.Contains('Global Instructions differ; leaving ')) { Fail "Global Instructions were not skipped: $($result.Output)" }
    if ([IO.File]::ReadAllText((Join-Path $globalDir 'AGENTS.md')) -ne "user`n" -or
        -not (Test-Path -LiteralPath (Join-Path $skills 'work/instructions/instructions.md') -PathType Leaf)) { Fail 'Global Instructions skip changed target or omitted Work' }
    $retainedState = [IO.File]::ReadAllText((Join-Path $installDir 'install-state.json')) | ConvertFrom-Json
    if ($null -ne $retainedState.global_instructions_dir -or @($retainedState.files | Where-Object path -clike 'global/*').Count -ne 0) {
        Fail 'State claims the retained Global Instructions'
    }
    Add-Content -LiteralPath (Join-Path $hostEntries 'work\SKILL.md') -Value 'x'
    if ((Run $noGlobal).Code -ne 0 -or [IO.File]::ReadAllText((Join-Path $globalDir 'AGENTS.md')) -cne "user`n") {
        Fail 'modified installation repair or Global Instructions preservation failed'
    }
    $disabledState = ConvertFrom-Json ([IO.File]::ReadAllText($rawState))
    if ($null -ne $disabledState.global_instructions_dir -or @($disabledState.files | Where-Object path -clike 'global/*').Count -ne 0 -or
        [Convert]::ToBase64String([IO.File]::ReadAllBytes($entryFile)) -cne [Convert]::ToBase64String($entryBytes)) {
        Fail 'disabled State claims Global Instructions or modified entry survived replacement'
    }
    Pass 'Global Instructions protection' global-protection
    Remove-TestHostEntries
    Remove-Item -LiteralPath (Join-Path $scratch 't') -Recurse -Force
    Assert-Rejected (Run @('--host', 'claude')) 'Host mismatch' 'release package Host or platform does not match the selected installation'
    if (Test-Path -LiteralPath (Join-Path $scratch 't')) { Fail 'Host mismatch changed target' }
    Pass 'Host mismatch rejection' host-mismatch-rejection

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
            if (Test-Path -LiteralPath (Join-Path (Split-Path -Parent $installDir) '.agent-work-kit-txn')) { Fail 'cross-drive Recovery left a transaction' }
            if (Test-Path -LiteralPath ($crossGlobalTarget + '.agent-work-kit-tmp')) { Fail 'cross-drive Global temporary file remains' }
            [IO.File]::WriteAllBytes($globalSource, $crashOldSource)
            Pass 'Cross-volume recovery' cross-volume-recovery
        } finally {
            $env:USERPROFILE = $previousProfile
            if (Test-Path -LiteralPath $installDir) { Remove-Item -LiteralPath $installDir -Recurse -Force }
            if (Test-Path -LiteralPath $crossHome) { Remove-Item -LiteralPath $crossHome -Recurse -Force }
        }
    } else {
        Write-Timing cross-volume-recovery skipped
        Write-Output '[SKIP] Cross-volume recovery: No separate Home volume available.'
    }
    Write-Output 'Installer core tests passed.'
} catch {
    Write-Timing current-scenario failed
    throw
} finally {
    $snapshotSeconds = ($snapshotTicks / [double][Diagnostics.Stopwatch]::Frequency).ToString('F3', [Globalization.CultureInfo]::InvariantCulture)
    [Console]::Error.WriteLine("[Timing] platform=windows-x64-msvc scope=installer-core operation=snapshot-including-hash count=$snapshotCount total_seconds=$snapshotSeconds failures=$snapshotFailures")
    $caseTimer.Restart()
    try {
        if ($null -ne $snapshotProcess) {
            try {
                $snapshotProcess.StandardInput.Close()
                if (-not $snapshotProcess.WaitForExit(5000)) { $snapshotProcess.Kill() }
            } finally { $snapshotProcess.Dispose() }
        }
        Remove-TestHostEntries
        $env:USERPROFILE = $originalProfile
        if ((Resolve-Path -LiteralPath $scratch).Path -eq $resolved) { Remove-Item -LiteralPath $resolved -Recurse -Force }
        Write-Timing cleanup completed
    } catch {
        Write-Timing cleanup failed
        throw
    }
}
