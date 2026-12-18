@echo off
setlocal
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File "%~dp0bin\dependencies.ps1" -Mode Launch
if errorlevel 1 (
  echo.
  echo Setup incomplete. Run Check dependencies.cmd for details.
  pause
  exit /b 1
)
start "" "%~dp0Allan LMB Launcher.exe"
