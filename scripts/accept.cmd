@echo off
rem Double-click to run the acceptance checks (the definition of done). Runs accept.ps1.
rem "-ExecutionPolicy Bypass" applies to this one run only and changes no setting on this PC.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0accept.ps1" %*
echo.
pause
