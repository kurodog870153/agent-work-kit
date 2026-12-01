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
$parsed = Parse-InstallerCli -Tokens @('--host', 'claude', '--global-instructions', 'yes', '--install-dir', $unicodeDirectory, '--instructions-dir', $unicodeDirectory, '--non-interactive', '--dry-run', '--verbose')
Assert-True ($parsed.InstallDir -eq $unicodeDirectory -and $parsed.InstructionsDir -eq $unicodeDirectory) 'path boundary'
Assert-True ($parsed.NonInteractive -and $parsed.DryRun -and $parsed.Verbose) 'boolean options'
Assert-True ($parsed.InstallerHost -ceq 'claude' -and $parsed.GlobalInstructions) 'Host and global override'
Assert-True ((Parse-InstallerCli -Tokens @('--host', 'codex', '--global-instructions', 'no')).GlobalInstructions -eq $false) 'global off'

Assert-Invalid 'Duplicate option --help' @('--help', '-h')
Assert-Invalid 'Unknown option --skills' @('--skills')
Assert-Invalid 'Unknown option --skills' @('--skills', 'general')
Assert-Invalid 'Unknown option --list-skills' @('--list-skills')
Assert-Invalid 'Unknown option --work-install-dir' @('--work-install-dir')
Assert-Invalid 'Unknown option --global-agents' @('--global-agents')
Assert-Invalid 'Unknown option --no-global-agents' @('--no-global-agents')
Assert-Invalid 'Unknown option --skill-install-dir' @('--skill-install-dir', 'old/work')
Assert-Invalid 'Unknown option --global-agents-install-dir' @('--global-agents-install-dir', 'old/global')
Assert-Invalid 'Unknown option --skills-dir' @('--skills-dir')
Assert-Invalid 'Unknown option --skills-dir' @('--skills-dir', '')
Assert-Invalid 'Missing value for --instructions-dir' @('--instructions-dir', '--dry-run')
Assert-Invalid 'Missing value for --install-dir' @('--install-dir')
Assert-Invalid 'Missing value for --install-dir' @('--install-dir', '')
Assert-Invalid 'Unknown option --global-agent' @('--global-agent', '--no-global-agent')
Assert-Invalid 'Invalid Host' @('--host', 'other')
Assert-Invalid 'Invalid Global Instructions choice' @('--host', 'codex', '--global-instructions', 'maybe')
Assert-Invalid 'Conflicting Global Instructions options' @('--host', 'codex', '--global-instructions', 'no', '--instructions-dir', 'C:\global')
Assert-Invalid 'Missing --host' @('--non-interactive')
Assert-Invalid 'Unknown option --unknown' @('--unknown')
Assert-Invalid 'Unknown option --yes' @('--yes')
Assert-Invalid 'Unknown option --HELP' @('--HELP')
Assert-Invalid 'Duplicate option --verbose' @('--verbose', '--verbose')

Assert-Invalid 'Conflicting actions' @('--help', '--dry-run')

Write-Output '[PASS] Installer CLI parser'
