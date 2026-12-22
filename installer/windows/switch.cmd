@echo off
set "FOLDER=%LOCALAPPDATA%\Myanglish"
if /i "%~1"=="off" (
    if not exist "%FOLDER%" mkdir "%FOLDER%"
    type nul > "%FOLDER%\disabled"
    echo Myanglish is off. It types plain letters until you turn it on again.
) else (
    if exist "%FOLDER%\disabled" del "%FOLDER%\disabled"
    echo Myanglish is on.
)
echo Restart the apps you are using.
pause
