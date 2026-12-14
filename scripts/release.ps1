# Release Saraswati to "prod" on this PC: build the latest version, install it where a double-click
# finds it, refresh the shortcuts, and push the commits.
#
#   .\scripts\release.ps1            build everything, install, push
#   .\scripts\release.ps1 -Launch    ...and start the app afterwards
#   .\scripts\release.ps1 -NoBuild   install what is already built
#   .\scripts\release.ps1 -NoPush    skip git push
#
# What it does, in order:
#   1. builds the web UI (web\dist), the Rust workspace (target\release) and the Tauri shell
#      with its installer (app\src-tauri\target\release\bundle\nsis);
#   2. copies the app to %LOCALAPPDATA%\Programs\Saraswati (no admin rights, no registry changes).
#      The app is Saraswati.exe; the command-line tool is bin\saraswati.exe. They cannot share a
#      folder: Windows file names ignore case, so one would overwrite the other;
#   3. writes %USERPROFILE%\.saraswati\install.json so the installed app finds tools\ and the project;
#   4. creates or refreshes "Saraswati" shortcuts on the Desktop and in the Start menu;
#   5. runs `git push` if this repo has a remote. It never commits for you: uncommitted changes
#      are reported, and the build still uses what is on disk.
#
# Your conversations, settings and models are in %USERPROFILE%\.saraswati and %USERPROFILE%\.ollama.
# This script never touches them.

param(
    [switch]$NoBuild,
    [switch]$NoPush,
    [switch]$Launch
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$installDir = Join-Path $env:LOCALAPPDATA 'Programs\Saraswati'
$installedExe = Join-Path $installDir 'Saraswati.exe'
$env:Path = "$env:USERPROFILE\.cargo\bin;$root\tools\node;$env:Path"

function Step($text) { Write-Host "`n== $text" -ForegroundColor Cyan }

function Invoke-Checked {
    param([string]$What, [scriptblock]$Command)
    # cargo and npm write progress to stderr. When this script's output is redirected, Windows
    # PowerShell turns those lines into errors, so success is judged by the exit code alone.
    $ErrorActionPreference = 'Continue'
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "$What failed (exit code $LASTEXITCODE)." }
}

Push-Location $root
try {
    if (-not $NoBuild) {
        Step 'Building the web UI'
        Push-Location (Join-Path $root 'web')
        try {
            if (-not (Test-Path 'node_modules')) { Invoke-Checked 'npm ci' { npm ci --no-audit --no-fund } }
            Invoke-Checked 'The web build' { npm run build }
        } finally { Pop-Location }

        Step 'Building the Rust workspace (release)'
        Invoke-Checked 'cargo build' { cargo build --release --workspace }

        Step 'Building the desktop shell and its installer'
        Push-Location (Join-Path $root 'app')
        try {
            if (-not (Test-Path 'node_modules')) { Invoke-Checked 'npm install' { npm install --no-audit --no-fund } }
            if (-not (Test-Path 'src-tauri\icons\icon.ico')) { Invoke-Checked 'Icon generation' { npm run icon } }
            Invoke-Checked 'The Tauri build' { npm run build }
        } finally { Pop-Location }
    }

    $shellExe = Join-Path $root 'app\src-tauri\target\release\saraswati-app.exe'
    $webDist = Join-Path $root 'web\dist'
    foreach ($needed in @($shellExe, (Join-Path $webDist 'index.html'), (Join-Path $root 'target\release\saraswati.exe'))) {
        if (-not (Test-Path $needed)) { throw "Missing build output: $needed. Run without -NoBuild." }
    }

    Step "Installing to $installDir"
    # Stop only the installed copy (matched by its full path), and remember to start it again.
    $running = @(Get-Process -Name 'Saraswati' -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $installedExe })
    $wasRunning = $running.Count -gt 0
    foreach ($process in $running) {
        Write-Host "Stopping the installed Saraswati (pid $($process.Id))"
        Stop-Process -Id $process.Id -Force
        $process.WaitForExit(5000) | Out-Null
    }
    $binDir = Join-Path $installDir 'bin'
    New-Item -ItemType Directory -Force $installDir, $binDir | Out-Null
    # Leftovers from the first version of this script, which put the tools beside the app.
    foreach ($old in @('saraswati-mcp-test.exe')) {
        $stale = Join-Path $installDir $old
        if (Test-Path $stale) { Remove-Item $stale -Force }
    }
    Copy-Item $shellExe $installedExe -Force
    foreach ($tool in @('saraswati.exe', 'saraswati-sauron-bridge.exe', 'saraswati-mcp-test.exe')) {
        $source = Join-Path $root "target\release\$tool"
        if (Test-Path $source) { Copy-Item $source (Join-Path $binDir $tool) -Force }
    }
    # The Sauron bridge is looked for beside whichever program is running, so the app gets a copy too.
    $bridge = Join-Path $root 'target\release\saraswati-sauron-bridge.exe'
    if (Test-Path $bridge) { Copy-Item $bridge (Join-Path $installDir 'saraswati-sauron-bridge.exe') -Force }
    # Guard against the two ever colliding again: the installed app must be the app.
    if ((Get-FileHash $installedExe).Hash -ne (Get-FileHash $shellExe).Hash) {
        throw "The installed $installedExe is not the desktop app. Nothing else was changed; please report this."
    }
    $webTarget = Join-Path $installDir 'web'
    if (Test-Path $webTarget) { Remove-Item $webTarget -Recurse -Force }
    Copy-Item $webDist $webTarget -Recurse -Force

    $dataDir = Join-Path $env:USERPROFILE '.saraswati'
    New-Item -ItemType Directory -Force $dataDir | Out-Null
    $record = [ordered]@{
        project_dir  = $root
        tools_dir    = (Join-Path $root 'tools')
        installed_at = (Get-Date).ToString('s')
        version      = (& (Join-Path $binDir 'saraswati.exe') --version)
    }
    # Written without a byte-order mark so any JSON reader accepts it.
    [System.IO.File]::WriteAllText((Join-Path $dataDir 'install.json'), ($record | ConvertTo-Json), (New-Object System.Text.UTF8Encoding($false)))

    Step 'Refreshing shortcuts'
    $shell = New-Object -ComObject WScript.Shell
    $targets = @(
        (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Saraswati.lnk'),
        (Join-Path ([Environment]::GetFolderPath('Programs')) 'Saraswati.lnk')
    )
    foreach ($path in $targets) {
        $shortcut = $shell.CreateShortcut($path)
        $shortcut.TargetPath = $installedExe
        $shortcut.WorkingDirectory = $installDir
        $shortcut.Description = 'Saraswati: local models on your own GPU'
        $shortcut.Save()
        Write-Host "Shortcut: $path"
    }

    Step 'Git'
    $dirty = @(git status --porcelain)
    if ($dirty.Count -gt 0) {
        Write-Host "Note: $($dirty.Count) uncommitted change(s). They are in this build but not in git; commit them when ready." -ForegroundColor Yellow
    }
    if ($NoPush) {
        Write-Host 'Skipped git push (-NoPush).'
    } elseif (@(git remote).Count -eq 0) {
        Write-Host 'No git remote is configured, so nothing was pushed. Add one with: git remote add origin <url>' -ForegroundColor Yellow
    } else {
        Invoke-Checked 'git push' { git push }
    }

    Step 'Done'
    Write-Host "Installed: $installedExe"
    Write-Host "Command-line tool: $(Join-Path $binDir 'saraswati.exe')"
    $installer = Get-ChildItem (Join-Path $root 'app\src-tauri\target\release\bundle\nsis') -Filter '*setup.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($installer) { Write-Host "Installer for other PCs: $($installer.FullName)" }
    Write-Host 'Open Saraswati from the Desktop shortcut or the Start menu.'
    if ($Launch -or $wasRunning) { Start-Process $installedExe }
} finally {
    Pop-Location
}
