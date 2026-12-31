@echo off
setlocal
rem Started from PowerShell 7, Windows PowerShell would load its modules and fail.
set PSModulePath=
set MODE=
if "%~1"=="" goto run
set MODE=-Remove
if /i "%~1"=="/remove" goto run
echo Usage: %~n0 [/remove]
echo Adds this portable copy to PATH and to Open With for source files, for the current user; /remove takes both back.
exit /b 1
:run
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0rscode-register.ps1" %MODE%
exit /b %ERRORLEVEL%
