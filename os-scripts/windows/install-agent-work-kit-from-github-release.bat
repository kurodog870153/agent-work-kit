@echo off
chcp 65001 <nul >nul
setlocal DisableDelayedExpansion
set "installer_entry_help="
if "%~1"=="--help" if "%~2"=="" set "installer_entry_help=1"
if "%~1"=="-h" if "%~2"=="" set "installer_entry_help=1"
set "installer_entry_non_interactive="
:installer_entry_scan
if "%~1"=="" goto installer_entry_main
if "%~1"=="--non-interactive" set "installer_entry_non_interactive=1"
shift /1
goto installer_entry_scan
:installer_entry_main
if defined installer_entry_help (
    echo Usage: install-agent-work-kit-from-github-release.bat [installer options]
    echo Downloads the fixed Windows x64 Release, verifies SHA-256, then runs its Package installer.
    echo Use --response-language ^<language^> to set the response language.
    set "result=0"
    goto installer_entry_finish
)
set "scratch=%TEMP%\agent-work-kit-release-%RANDOM%%RANDOM%%RANDOM%"
if exist "%scratch%" (
    echo Error: Downloader temporary directory is occupied.
    set "result=1"
    goto installer_entry_finish
)
mkdir "%scratch%" || (
    echo Error: could not create Downloader temporary directory.
    set "result=1"
    goto installer_entry_finish
)
set "marker_line="
for /f "tokens=1 delims=:" %%N in ('findstr /n /b /c:"# POWERSHELL_PAYLOAD" "%~f0"') do set "marker_line=%%N"
if not defined marker_line (
    rmdir "%scratch%"
    echo Error: Downloader payload marker is missing.
    set "result=1"
    goto installer_entry_finish
)
more +%marker_line% "%~f0" > "%scratch%\download.ps1"
powershell.exe -NoProfile -File "%scratch%\download.ps1" -Scratch "%scratch%" %*
set "result=%errorlevel%"
if exist "%scratch%\download.ps1" del /f /q "%scratch%\download.ps1" >nul 2>nul
if exist "%scratch%" rmdir /s /q "%scratch%" >nul 2>nul
:installer_entry_finish
if "%installer_entry_non_interactive%"=="1" exit /b %result%
if "%AGENT_WORK_KIT_INSTALLER_NESTED%"=="1" exit /b %result%
if defined CI exit /b %result%
if defined GITHUB_ACTIONS exit /b %result%
powershell.exe -NoProfile -Command "if (-not [Console]::IsInputRedirected) { [Console]::WriteLine('Installer exited (code %result%).'); [Console]::Write('Press Enter to exit...'); [void][Console]::ReadLine() }"
exit /b %result%
# POWERSHELL_PAYLOAD
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($args.Count -lt 2 -or $args[0] -cne '-Scratch') { exit 2 }
$scratch = [string] $args[1]
$cli = @()
if ($args.Count -gt 2) { $cli = [string[]] $args[2..($args.Count - 1)] }
$releaseTag = '__AGENT_WORK_KIT_RELEASE_TAG__'
$installerHosts = '__INSTALLER_HOSTS__'.Split(' ')
$installerOptions = @{}
foreach ($row in '__INSTALLER_OPTIONS__'.Split(' ')) {
    $name, $canonical, $arity, $kind = $row.Split(':')
    $installerOptions[$name] = @{ Canonical = $canonical; Arity = $arity; Kind = $kind }
}
$selectedHost = $null
$nonInteractive = $false
$verbose = $false
for ($index = 0; $index -lt $cli.Count; $index++) {
    $flag = $cli[$index]
    if ($flag -ceq '--non-interactive') { $nonInteractive = $true }
    if ($flag -ceq '--verbose') { $verbose = $true }
    if (-not $installerOptions.ContainsKey($flag)) { continue }
    $option = $installerOptions[$flag]
    if ($option.Arity -ceq '1' -and $option.Kind -cne 'host') {
        if ($index + 1 -lt $cli.Count -and -not $cli[$index + 1].StartsWith('--')) { $index++ }
        continue
    }
    if ($flag -cne '--host') { continue }
    if ($null -ne $selectedHost -or $index + 1 -ge $cli.Count -or $cli[$index + 1] -cnotin $installerHosts) {
        [Console]::Error.WriteLine('Error: invalid --host.')
        exit 2
    }
    $selectedHost = $cli[$index + 1]
    $index++
}
if ($null -eq $selectedHost) {
    if ($nonInteractive -or $env:CI -or $env:GITHUB_ACTIONS -or [Console]::IsInputRedirected) {
        [Console]::Error.WriteLine('Error: --host is required in non-interactive mode.')
        exit 2
    }
    $choice = Read-Host 'Select Host: 1) Codex, 2) Claude Code'
    $selectedHost = switch ($choice) { '1' { $installerHosts[0] } '2' { $installerHosts[1] } default { $null } }
    if ($null -eq $selectedHost) { [Console]::Error.WriteLine('Error: Host selection is required.'); exit 2 }
    $cli += @('--host', $selectedHost)
}
$archiveName = "agent-work-kit-$releaseTag-$selectedHost-windows-x64-msvc.zip"
$base = "https://github.com/kurodog870153/agent-work-kit/releases/download/$releaseTag"
function Clear-ReleaseStaleScratch {
    $parent = Split-Path -Path $scratch -Parent
    foreach ($folder in @(Get-ChildItem -LiteralPath $parent -Directory -Force -ErrorAction SilentlyContinue)) {
        if ($folder.FullName -ceq $scratch -or $folder.Name -cnotmatch '^agent-work-kit-release-[0-9]+$' -or
            ($folder.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { continue }
        $marker = Join-Path $folder.FullName '.agent-work-kit-release-owner'
        if (-not (Test-Path -LiteralPath $marker -PathType Leaf)) { continue }
        $markerItem = Get-Item -LiteralPath $marker -Force
        if (($markerItem.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { continue }
        $record = [IO.File]::ReadAllText($marker).Trim()
        if ($record -cnotmatch '^agent-work-kit-release-v1\|([0-9]+)$') { continue }
        if (Get-Process -Id ([int]$Matches[1]) -ErrorAction SilentlyContinue) { continue }
        try { $lock = [IO.File]::Open($marker, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None) }
        catch { continue }
        try {
            $allowed = @('.agent-work-kit-release-owner', 'download.ps1', 'SHA256SUMS.txt', $archiveName, 'package')
            $safe = $true
            $stack = [System.Collections.Generic.Stack[object]]::new()
            foreach ($item in @(Get-ChildItem -LiteralPath $folder.FullName -Force)) {
                if ($item.Name -notin $allowed) { $safe = $false; break }
                $stack.Push($item)
            }
            while ($safe -and $stack.Count -gt 0) {
                $item = $stack.Pop()
                if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { $safe = $false; break }
                if ($item.PSIsContainer) {
                    foreach ($child in @(Get-ChildItem -LiteralPath $item.FullName -Force)) { $stack.Push($child) }
                } elseif ($item.FullName -cne $marker) {
                    try {
                        $probe = [IO.File]::Open($item.FullName, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None)
                        $probe.Dispose()
                    } catch { $safe = $false }
                }
            }
        } finally { $lock.Dispose() }
        if (-not $safe) { Write-Warning "Downloader temporary directory retained: $($folder.FullName)"; continue }
        try {
            foreach ($name in @('package', $archiveName, 'SHA256SUMS.txt', 'download.ps1', '.agent-work-kit-release-owner')) {
                $itemPath = Join-Path $folder.FullName $name
                if (Test-Path -LiteralPath $itemPath) {
                    Remove-Item -LiteralPath $itemPath -Recurse -Force -ErrorAction Stop
                }
            }
            Remove-Item -LiteralPath $folder.FullName -Force -ErrorAction Stop
            if ($verbose) { Write-Output 'Downloader: removed unused temporary directory' }
        } catch { Write-Warning "Downloader temporary directory awaits cleanup: $($folder.FullName). $_" }
    }
}
$showProgress = -not ($nonInteractive -or $env:CI -or $env:GITHUB_ACTIONS -or
    [Console]::IsInputRedirected -or [Console]::IsOutputRedirected -or [Console]::IsErrorRedirected)
function Write-ReleaseProgress([long] $Received, [long] $Total) {
    if ($Total -gt 0) {
        $percent = [int] [Math]::Floor(100.0 * $Received / $Total)
        $filled = [int] [Math]::Floor($percent / 5)
        $line = '[{0}{1}] {2,3}% received' -f ('#' * $filled), (' ' * (20 - $filled)), $percent
    } else {
        $line = "$Received bytes received"
    }
    [Console]::Error.Write("`r$line")
}
function Get-ReleaseAsset {
    param([string] $Name)
    $path = Join-Path $scratch $Name
    $assetProgress = $showProgress -and $Name -ceq $archiveName
    $progressWritten = $false
    $clock = [Diagnostics.Stopwatch]::StartNew()
    [Console]::Error.WriteLine("Downloading $Name...")
    try {
        $uri = [Uri] "$base/$Name"
        $scheme = $uri.Scheme
        for ($redirects = 0; ; $redirects++) {
            $remaining = 120000 - [int] $clock.ElapsedMilliseconds
            if ($remaining -le 0) { throw 'transfer timed out' }
            $request = [Net.HttpWebRequest] [Net.WebRequest]::Create($uri)
            $request.AllowAutoRedirect = $false
            $request.Timeout = $remaining
            $request.ReadWriteTimeout = $remaining
            $response = $request.GetResponse()
            try {
                $code = [int] $response.StatusCode
                if ($code -in @(301, 302, 303, 307, 308)) {
                    $location = $response.Headers['Location']
                    if ($redirects -ge 3 -or -not $location) { throw 'invalid or excessive redirects' }
                    $uri = [Uri]::new($uri, $location)
                    if ($uri.Scheme -cne $scheme) { throw 'redirect changed the download protocol' }
                    continue
                }
                if ($code -ne 200) { throw "unexpected HTTP status $code" }
                $total = $response.ContentLength
                $inputStream = $response.GetResponseStream()
                $outputStream = [IO.File]::Create($path)
                try {
                    $buffer = New-Object byte[] 65536
                    $received = 0L
                    $nextUpdate = 0L
                    while ($true) {
                        $remaining = 120000 - [int] $clock.ElapsedMilliseconds
                        if ($remaining -le 0) { throw 'transfer timed out' }
                        if ($inputStream.CanTimeout) { $inputStream.ReadTimeout = $remaining }
                        $count = $inputStream.Read($buffer, 0, $buffer.Length)
                        if ($count -eq 0) { break }
                        $outputStream.Write($buffer, 0, $count)
                        $received += $count
                        if ($assetProgress -and $clock.ElapsedMilliseconds -ge $nextUpdate) {
                            Write-ReleaseProgress $received $total
                            $progressWritten = $true
                            $nextUpdate = $clock.ElapsedMilliseconds + 200
                        }
                    }
                    if ($total -ge 0 -and $received -ne $total) { throw 'incomplete transfer' }
                } finally { $outputStream.Dispose() }
                if ($assetProgress) {
                    Write-ReleaseProgress $received $total
                    $progressWritten = $true
                }
                return $path
            } finally { $response.Close() }
        }
    } catch {
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
        throw "download failed: $Name. $_"
    } finally {
        if ($progressWritten) { [Console]::Error.WriteLine() }
    }
}
try {
    if ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64') { throw 'this downloader requires Windows x64' }
    Clear-ReleaseStaleScratch
    $ownerPath = Join-Path $scratch '.agent-work-kit-release-owner'
    [IO.File]::WriteAllText($ownerPath, "agent-work-kit-release-v1|$PID")
    $ownerHandle = [IO.File]::Open($ownerPath, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
    $checksumPath = Get-ReleaseAsset -Name 'SHA256SUMS.txt'
    $archivePath = Get-ReleaseAsset -Name $archiveName
    [Console]::Error.WriteLine("Verifying $archiveName...")
    $expected = $null
    foreach ($line in [IO.File]::ReadAllLines($checksumPath, [Text.Encoding]::ASCII)) {
        if ($line -cnotmatch '^([0-9a-f]{64})  ([A-Za-z0-9._-]+)$') { throw 'invalid outer checksum file' }
        if ($Matches[2] -ceq $archiveName) {
            if ($null -ne $expected) { throw 'duplicate ZIP checksum' }
            $expected = $Matches[1]
        }
    }
    if ($null -eq $expected) { throw 'ZIP checksum is missing' }
    $stream = [IO.File]::OpenRead($archivePath)
    try {
        $sha = [Security.Cryptography.SHA256]::Create()
        try { $actual = [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '').ToLowerInvariant() }
        finally { $sha.Dispose() }
    } finally { $stream.Dispose() }
    if ($actual -cne $expected) { throw 'ZIP SHA-256 mismatch' }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($archivePath)
    try {
        if ($archive.Entries.Count -eq 0) { throw 'empty ZIP' }
        $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
        foreach ($entry in $archive.Entries) {
            $name = $entry.FullName
            if ($name -cnotmatch '^[A-Za-z0-9._/-]+$' -or $name.StartsWith('/') -or $name.EndsWith('/') -or
                $name.Contains('//') -or $name -match '(^|/)(\.|\.\.)(/|$)' -or -not $seen.Add($name)) {
                throw "unsafe ZIP member: $name"
            }
            $mode = ($entry.ExternalAttributes -shr 16) -band 0xFFFF
            if (($mode -band 0xF000) -ne 0x8000) { throw "non-regular ZIP member: $name" }
        }
    } finally { $archive.Dispose() }
    $package = Join-Path $scratch 'package'
    [IO.Compression.ZipFile]::ExtractToDirectory($archivePath, $package)
    $entryPath = Join-Path $package 'install-agent-work-kit-from-package.bat'
    if (-not (Test-Path -LiteralPath $entryPath -PathType Leaf)) { throw 'Package entry is missing' }
    $infoPath = Join-Path $package 'release-info.json'
    if (-not (Test-Path -LiteralPath $infoPath -PathType Leaf)) { throw 'Package release metadata is missing' }
    $packageInfo = Get-Content -LiteralPath $infoPath -Raw | ConvertFrom-Json -ErrorAction Stop
    if ($packageInfo.tag -cne $releaseTag -or $packageInfo.host -cne $selectedHost -or
        $packageInfo.target -cne 'x86_64-pc-windows-msvc') {
        throw 'Package Release identity does not match Downloader'
    }
    [Console]::Error.WriteLine('Starting Package installer...')
    $env:AGENT_WORK_KIT_INSTALLER_NESTED = '1'
    & $entryPath @cli
    exit $LASTEXITCODE
} catch {
    [Console]::Error.WriteLine("Error: $($_.Exception.Message)")
    exit 1
}
