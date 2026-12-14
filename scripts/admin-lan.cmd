@echo off
rem Double-click this file to add the firewall rule that lets your phone reach Saraswati.
rem It asks Windows for administrator rights (one "Do you want to allow..." prompt), then runs
rem admin-lan.ps1, which is where the rule itself is explained line by line.
rem
rem Why this wrapper exists: Windows refuses to run .ps1 files by default ("running scripts is
rem disabled on this system"). "-ExecutionPolicy Bypass" lifts that for this one run only;
rem it does not change the setting on this PC.
rem
rem   admin-lan.cmd            add the rule
rem   admin-lan.cmd -Remove    remove it again

net session >nul 2>&1
if %errorlevel% neq 0 (
    echo Asking Windows for administrator rights...
    if "%~1"=="" (
        powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
    ) else (
        powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -ArgumentList '%*' -Verb RunAs"
    )
    exit /b
)

powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0admin-lan.ps1" %*
echo.
pause
