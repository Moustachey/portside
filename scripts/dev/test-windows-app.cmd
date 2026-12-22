@echo off
rem Double-click to build and start the Portside debug app only (skips the checks).
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0test-windows.ps1" -AppOnly %*
echo.
pause
