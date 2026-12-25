@echo off
setlocal
set "original=%~dp0game\target\main-original"
if not exist "%original%\openthunder.exe" (
    echo The local snapshot of main dc9a677 is missing. See docs for rebuild instructions.
    pause
    exit /b 1
)
cd /d "%original%" || exit /b 1
start "" "openthunder.exe"
exit /b 0
