@echo off
setlocal
set "WGPU_BACKEND=dx12"
cd /d "%~dp0"
start "" "FlightRoguelike.exe"
exit /b 0
