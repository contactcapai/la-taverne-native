@echo off
setlocal
rem Profil de test isole : ne modifie pas les reglages du client habituel.
set "TAVERNE_NATIVE_DATA=%LOCALAPPDATA%\LaTaverneNative-AddonPrototype"
start "" "%~dp0la-taverne-native.exe"
