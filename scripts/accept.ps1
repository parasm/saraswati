# Runs scripts/accept.sh under Git Bash. Plain `bash` on this PC is the WSL launcher (no distro).
#   .\scripts\accept.ps1 v1
param([Parameter(ValueFromRemainingArguments = $true)][string[]]$Checks = @('v1'))

$gitBash = Join-Path $env:ProgramFiles 'Git\bin\bash.exe'
if (-not (Test-Path $gitBash)) {
    Write-Error "Git Bash not found at $gitBash. Install Git for Windows."
    exit 2
}
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    & $gitBash 'scripts/accept.sh' @Checks
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
