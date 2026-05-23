@echo off
cd /d "%~dp0"

if not exist "target\release\jukebox.exe" (
    echo Building jukebox...
    cargo build --release
)

start "" "target\release\jukebox.exe"
timeout /t 2 /nobreak >nul
start "" "chrome" --app=http://localhost:7863

echo Jukebox running at http://localhost:7863
