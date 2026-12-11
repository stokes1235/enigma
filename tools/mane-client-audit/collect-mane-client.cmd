@echo off
setlocal
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0collect-mane-client.ps1" -GameDir "%~1"
if errorlevel 1 echo Export failed. Please copy the error shown above.
pause
