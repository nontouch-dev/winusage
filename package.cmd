@echo off
rem Double-click to build dist\WinUsage-<version>.zip (runs scripts\package.ps1).
rem -ExecutionPolicy Bypass applies to this one run only; it changes no Windows setting.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\package.ps1"
echo.
pause
