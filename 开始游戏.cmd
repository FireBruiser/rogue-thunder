@echo off
rem Flight Roguelike - current local release
cd /d "%~dp0game\target\release"
start "" "openthunder.exe"
exit /b 0
