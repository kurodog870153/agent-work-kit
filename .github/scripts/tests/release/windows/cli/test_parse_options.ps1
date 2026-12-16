$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '../../../../../..')).Path
. (Join-Path $repoRoot 'os-scripts/windows/installer/cli/parse-options.ps1')

function Assert-True([bool] $Condition, [string] $Message) {
    if (-not $Condition) { throw "[FAIL] $Message" }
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

Assert-True (@(Get-InstallerCliCatalog | Where-Object { $_.kind -ceq 'skill' }).Count -eq 0) 'option-only catalog'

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
Assert-Invalid 'Unknown option --install-dir' @('--install-dir', 'legacy')
Assert-Invalid 'Unknown option --skills-dir' @('--skills-dir', 'legacy')
Assert-Invalid 'Unknown option --global-agent' @('--global-agent', '--no-global-agent')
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
