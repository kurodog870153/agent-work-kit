$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '../../../../../..')).Path
. (Join-Path $repoRoot 'os-scripts/windows/installer/contract.ps1')
Import-InstallerContract (Join-Path $repoRoot 'os-scripts/common/installer')
. (Join-Path $repoRoot 'os-scripts/windows/installer/cli/parse-options.ps1')

function Assert-True([bool] $Condition, [string] $Message) {
    if (-not $Condition) { throw "[FAIL] $Message" }
}

function Assert-InvalidContract([string] $Directory, [string] $Case) {
    try { Import-InstallerContract $Directory }
    catch { return }
    throw "[FAIL] accepted $Case"
}

$scratch = Join-Path $repoRoot ('.installer-test-contract.' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratch | Out-Null
try {
    foreach ($table in 'options','identity','resources','state','transaction','global-policy') {
        $name = "$table.tsv"
        Copy-Item -LiteralPath (Join-Path $repoRoot "os-scripts/common/installer/$name") -Destination $scratch
    }
    foreach ($file in Get-ChildItem -LiteralPath $scratch) {
        $path = $file.FullName
        $original = [IO.File]::ReadAllBytes($path)
        $text = [Text.Encoding]::ASCII.GetString($original)
        [IO.File]::Delete($path)
        Assert-InvalidContract $scratch "missing $path"
        $last = $text.TrimEnd("`n").Split("`n")[-1]
        [IO.File]::WriteAllBytes($path, [Text.Encoding]::ASCII.GetBytes($text + $last + "`n"))
        Assert-InvalidContract $scratch "duplicate $path"
        [IO.File]::WriteAllBytes($path, $original)
    }
    $path = Join-Path $scratch 'options.tsv'
    $original = [IO.File]::ReadAllBytes($path)
    $text = [Text.Encoding]::ASCII.GetString($original)
    $mutation = 0
    foreach ($invalid in @($text.Replace("`n", "`r`n"), $text.TrimEnd("`n"), $text.Replace("-h`t--help", "-h`t--host"),
                           $text.Replace("1`thost", "0`thost"), $text.Replace("`t", "`t`t"), ($text + [char]0))) {
        [IO.File]::WriteAllBytes($path, [Text.Encoding]::ASCII.GetBytes($invalid))
        $mutation++
        Assert-InvalidContract $scratch "malformed options $mutation"
    }
    [IO.File]::WriteAllBytes($path, [byte[]](@(239, 187, 191) + $original))
    Assert-InvalidContract $scratch 'BOM'
} finally {
    if ((Resolve-Path -LiteralPath $scratch).Path -eq $scratch) { Remove-Item -LiteralPath $scratch -Recurse -Force }
}

function Assert-Invalid([string] $Expected, [string[]] $Tokens) {
    try {
        $null = Parse-InstallerCli -Tokens $Tokens
    } catch {
        $exception = $_.Exception
        if ($null -eq $exception.Data['ExitCode'] -and $null -ne $exception.InnerException) {
            $exception = $exception.InnerException
        }
        $errorCode = $exception.Data['ExitCode']
        Assert-True ($errorCode -eq 2 -and $exception.Message -ceq "$Expected. Use --help for usage.") "Installer CLI parser: $($Tokens -join ' '); expected rejection ($Expected), exit 2; actual exit $errorCode; output: $($exception.Message)"
        Assert-True ((Parse-InstallerCli -Tokens @('--help')).Action -eq 'help') "CLI control after $($Tokens -join ' ')"
        return
    }
    throw "[FAIL] accepted invalid arguments: $($Tokens -join ' '); expected exit 2; actual exit 0"
}

Assert-True ($script:InstallerContract.Options.Count -eq 10 -and $script:InstallerContract.Options['-h'].canonical -ceq '--help') 'option catalog'

Assert-True ((Parse-InstallerCli -Tokens @('--help')).Action -eq 'help') 'help action'
Assert-True ((Parse-InstallerCli -Tokens @('-h')).Action -eq 'help') 'short help action'
$unicodeDirectory = ([string]::Concat([char]0x76EE, [char]0x9304)) + ' ' +
    ([string]::Concat([char]0x6709, [char]0x7A7A, [char]0x767D)) + ' !&'
$parsed = Parse-InstallerCli -Tokens @('--host', 'claude', '--global-instructions', 'yes', '--base-dir', $unicodeDirectory, '--instructions-dir', $unicodeDirectory, '--non-interactive', '--dry-run', '--verbose')
Assert-True ($parsed.BaseDir -eq $unicodeDirectory -and $parsed.InstructionsDir -eq $unicodeDirectory) 'path boundary'
Assert-True ($parsed.NonInteractive -and $parsed.DryRun -and $parsed.Verbose) 'boolean options'
Assert-True ($parsed.InstallerHost -ceq 'claude' -and $parsed.GlobalInstructions) 'Host and global override'
Assert-True ((Parse-InstallerCli -Tokens @('--host', 'codex', '--global-instructions', 'no')).GlobalInstructions -eq $false) 'global off'

Assert-Invalid 'Duplicate option --help' @('--help', '-h')
Assert-Invalid 'Missing value for --instructions-dir' @('--instructions-dir', '--dry-run')
Assert-Invalid 'Missing value for --base-dir' @('--base-dir')
Assert-Invalid 'Missing value for --base-dir' @('--base-dir', '')
Assert-Invalid 'Duplicate option --base-dir' @('--base-dir', 'one', '--base-dir', 'two')
Assert-Invalid 'Duplicate option --global-instructions' @('--global-instructions', 'yes', '--global-instructions', 'no')
Assert-Invalid 'Missing value for --instructions-dir' @('--instructions-dir')
Assert-Invalid 'Invalid Host' @('--host', 'other')
Assert-Invalid 'Invalid Global Instructions choice' @('--host', 'codex', '--global-instructions', 'maybe')
Assert-Invalid 'Conflicting Global Instructions options' @('--host', 'codex', '--global-instructions', 'no', '--instructions-dir', 'C:\global')
Assert-Invalid 'Missing --host' @('--non-interactive')
Assert-Invalid 'Unknown option --unknown' @('--unknown')
Assert-Invalid 'Unknown option --yes' @('--yes')
Assert-Invalid 'Unknown option --HELP' @('--HELP')
Assert-Invalid 'Duplicate option --verbose' @('--verbose', '--verbose')

Assert-Invalid 'Conflicting actions' @('--help', '--dry-run')

$language = '"' + $unicodeDirectory + '\name"'
$parsed = Parse-InstallerCli -Tokens @('--response-language', $language)
Assert-True ($parsed.ResponseLanguage -ceq $language) 'response language token boundary'
Assert-True ((Get-InstallerCliUsage).Contains('--response-language <language>')) 'response language help'
Assert-Invalid 'Missing value for --response-language' @('--response-language', '--dry-run')
Assert-Invalid 'Missing value for --response-language' @('--response-language', '')
Assert-Invalid 'Duplicate option --response-language' @('--response-language', 'auto', '--response-language', 'English')

Write-Output '[PASS] Installer CLI parser'
