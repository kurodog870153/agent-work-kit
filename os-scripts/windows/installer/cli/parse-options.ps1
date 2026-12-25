Set-StrictMode -Version Latest

function New-InstallerCliError {
    param([string] $Message)
    $errorObject = [System.ArgumentException]::new("$Message. Use --help for usage.")
    $errorObject.Data['ExitCode'] = 2
    return $errorObject
}

function Get-InstallerCliUsage {
    @'
Usage: install-agent-work-kit-from-{source,package}.bat [options]
  --host codex|claude
  --base-dir <directory>  Base for .agents/agent-work-kit or .claude/agent-work-kit (default: user home)
  --instructions-dir <directory>
  --global-instructions yes|no
  --response-language <language>
  --non-interactive
  --dry-run
  --verbose
  --help, -h
'@
}

function Parse-InstallerCli {
    param(
        [string[]] $Tokens = @()
    )
    $result = [ordered]@{
        Action = 'install'
        InstallerHost = $null
        GlobalInstructions = $null
        BaseDir = $null
        ResponseLanguage = $null
        InstructionsDir = $null
        NonInteractive = $false
        DryRun = $false
        Verbose = $false
    }
    $seen = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::Ordinal)
    for ($index = 0; $index -lt $Tokens.Count; $index++) {
        $flag = $Tokens[$index]
        if (-not $script:InstallerContract.Options.ContainsKey($flag)) {
            throw (New-InstallerCliError "Unknown option $flag")
        }
        $option = $script:InstallerContract.Options[$flag]
        $flag = $option.canonical
        if (-not $seen.Add($flag)) { throw (New-InstallerCliError "Duplicate option $flag") }
        switch -CaseSensitive ($flag) {
            '--help' { $result.Action = 'help' }
            '--non-interactive' { $result.NonInteractive = $true }
            '--dry-run' { $result.DryRun = $true }
            '--verbose' { $result.Verbose = $true }
            { $option.arity -eq 1 } {
                $index++
                if ($index -ge $Tokens.Count -or [string]::IsNullOrEmpty($Tokens[$index]) -or $Tokens[$index].StartsWith('--')) {
                    throw (New-InstallerCliError "Missing value for $flag")
                }
                $value = $Tokens[$index]
                if ($option.value_kind -cne 'language' -and $value.Length -ge 2 -and $value.StartsWith('"') -and $value.EndsWith('"')) {
                    $value = $value.Substring(1, $value.Length - 2)
                }
                switch -CaseSensitive ($flag) {
                    '--host' {
                        if (-not $script:InstallerContract.Hosts.ContainsKey($value)) { throw (New-InstallerCliError 'Invalid Host') }
                        $result.InstallerHost = $value
                    }
                    '--global-instructions' {
                        if ($value -cnotin @('yes', 'no')) { throw (New-InstallerCliError 'Invalid Global Instructions choice') }
                        $result.GlobalInstructions = $value -ceq 'yes'
                    }
                    '--response-language' { $result.ResponseLanguage = $value }
                    '--base-dir' { $result.BaseDir = $value }
                    '--instructions-dir' { $result.InstructionsDir = $value }
                }
            }
        }
    }
    if ($result.GlobalInstructions -eq $false -and $null -ne $result.InstructionsDir) {
        throw (New-InstallerCliError 'Conflicting Global Instructions options')
    }
    if ($result.Action -eq 'install' -and $result.NonInteractive -and $null -eq $result.InstallerHost) {
        throw (New-InstallerCliError 'Missing --host')
    }
    if ($result.Action -ne 'install' -and $result.DryRun) {
        throw (New-InstallerCliError 'Conflicting actions')
    }
    return [pscustomobject] $result
}
