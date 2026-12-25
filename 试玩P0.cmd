@echo off
rem Flight Roguelike - P0 human playtest launcher (canonical build in game\target\release)
cd /d "%~dp0game\target\release"
start "" "openthunder.exe" --p0-probe --p0-exit-after 0
exit /b 0
