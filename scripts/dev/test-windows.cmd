@echo off
rem Double-click to run the full Portside test on Windows (developers only).
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0test-windows.ps1" %*
echo.
pause
