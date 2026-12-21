@echo off
setlocal
title EZEE 3D - Clean up old test builds
if not "%~1"=="" if /i not "%~1"=="--preview" (
    echo Usage: CLEANUP_OLD_BUILDS.bat [--preview]
    echo Nothing was deleted.
    exit /b 1
)
pushd "%~dp0"
if errorlevel 1 exit /b 1

if not exist "%~dp0tools\cleanup_test_builds.ps1" (
    echo Cleanup helper is missing. Nothing was deleted.
    pause
    popd
    exit /b 1
)

echo EZEE 3D - Old test build cleanup
echo Keeps the current build and last verified fallback.
echo Preserves source, sample assets, source checkpoints and compiler caches.
echo.

set "EZEE_CLEANUP_MODE=-Apply"
if /i "%~1"=="--preview" set "EZEE_CLEANUP_MODE="

where pwsh.exe >nul 2>nul
if errorlevel 1 (
    powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0tools\cleanup_test_builds.ps1" %EZEE_CLEANUP_MODE%
) else (
    pwsh.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0tools\cleanup_test_builds.ps1" %EZEE_CLEANUP_MODE%
)
set "EZEE_CLEANUP_EXIT=%ERRORLEVEL%"
echo.
if "%EZEE_CLEANUP_EXIT%"=="0" (
    if /i "%~1"=="--preview" (
        echo Preview finished. Nothing was deleted.
    ) else (
        echo Finished. See the space recovered above.
    )
) else (
    echo Cleanup stopped with an error. See details above.
)
popd
if /i not "%~1"=="--preview" pause
exit /b %EZEE_CLEANUP_EXIT%
