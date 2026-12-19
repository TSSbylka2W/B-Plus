@echo off
cd /d "%~dp0"
if "%~1"=="" (
    echo Usage: drag a .bplus file onto this bat, or: bpc run hello.bplus
    pause
    exit /b 1
)
"zig\zig-out\bin\bpc.exe" run %*
echo.
pause
