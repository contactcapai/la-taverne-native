@echo off
cd /d "%~dp0"
if exist "la-taverne-native.exe" (
 start "" "la-taverne-native.exe"
 exit /b
)
if exist "dist\La-Taverne-Native\la-taverne-native.exe" (
 start "" "dist\La-Taverne-Native\la-taverne-native.exe"
 exit /b
)
cargo run --release --bin la-taverne-native
