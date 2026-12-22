@echo off
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0collect-client-data.ps1" -GameDir "%~1"
pause
