# Lets other devices on your home network reach Saraswati. Needs an ELEVATED PowerShell
# (right-click PowerShell, "Run as administrator"), because only an administrator may change
# Windows Firewall. Saraswati never runs this itself.
#
#   .\scripts\admin-lan.ps1            add the rule
#   .\scripts\admin-lan.ps1 -Remove    remove it again
#   .\scripts\admin-lan.ps1 -Port 7777 use another port (must match Saraswati's)
#
# What the one rule does, line by line:
#   -Direction Inbound -Action Allow   let connections in, instead of Windows dropping them
#   -Protocol TCP -LocalPort <port>    only Saraswati's port (7777 by default), nothing else
#   -RemoteAddress LocalSubnet         only from devices on the same local network as this PC;
#                                      nothing from the internet can use this rule
#   -Profile Any                       applies whether Windows calls your Wi-Fi "Private" or
#                                      "Public" (this PC's Wi-Fi is currently marked Public; the
#                                      LocalSubnet limit above is what keeps the rule narrow)
#
# The rule opens the port; it does not turn the feature on. Saraswati only listens on the
# network when you switch "local network access" on (Settings, or `saraswati config lan on`),
# and every request still needs the access token.

param(
    [int]$Port = 7777,
    [switch]$Remove
)

$ErrorActionPreference = 'Stop'
$name = 'Saraswati (local network)'

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$isAdmin = (New-Object Security.Principal.WindowsPrincipal $identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host 'This needs an elevated PowerShell: right-click PowerShell, choose "Run as administrator", then run it again.' -ForegroundColor Yellow
    exit 1
}

Get-NetFirewallRule -DisplayName $name -ErrorAction SilentlyContinue | Remove-NetFirewallRule

# If Windows once asked "allow this app?" and the answer was Cancel, it left a rule that BLOCKS
# Saraswati, and a block rule wins over any allow rule. Remove those (only rules for Saraswati's
# own programs are touched).
$blocks = Get-NetFirewallRule -Direction Inbound -Action Block -ErrorAction SilentlyContinue | Where-Object {
    $program = ($_ | Get-NetFirewallApplicationFilter -ErrorAction SilentlyContinue).Program
    $program -and ((Split-Path $program -Leaf) -match '^(saraswati|saraswati-app)\.exe$')
}
foreach ($rule in $blocks) {
    Write-Host "Removing a blocking rule Windows created earlier: $($rule.DisplayName)"
    $rule | Remove-NetFirewallRule
}

if ($Remove) {
    Write-Host "Removed the firewall rule '$name'."
    exit 0
}

New-NetFirewallRule -DisplayName $name `
    -Description 'Allows devices on the local network to open the Saraswati web UI. Created by scripts\admin-lan.ps1.' `
    -Direction Inbound -Action Allow -Protocol TCP -LocalPort $Port `
    -RemoteAddress LocalSubnet -Profile Any | Out-Null

Write-Host "Added the firewall rule '$name' for TCP port $Port, local network only."
Write-Host 'Now switch the feature on (Settings, or: saraswati config lan on), restart Saraswati, and scan the QR code with your phone.'
