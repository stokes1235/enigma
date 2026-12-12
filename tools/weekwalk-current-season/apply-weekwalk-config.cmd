@echo off
setlocal
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0apply-weekwalk-config.ps1"
if errorlevel 1 echo Configuration update failed. Please copy the error shown above.
pause
