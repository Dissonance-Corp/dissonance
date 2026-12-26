@echo off
REM Registers dissonance:// deep links. Run once (double-click or via installer).
REM Make sure DIISSONANCE_PATH points at the installed dissonance.exe.

set DISSONANCE_PATH=C:\Program Files\Dissonance\dissonance.exe
set KEY=HKCU\Software\Classes\dissonance

reg add "%KEY%" /ve /d "URL:Dissonance Protocol" /f >nul
reg add "%KEY%" /v "URL Protocol" /d "" /f >nul
reg add "%KEY%\DefaultIcon" /ve /d "%DISSONANCE_PATH%,0" /f >nul
reg add "%KEY%\shell\open\command" /ve /d "\"%DISSONANCE_PATH%\" \"%%1\"" /f >nul

echo Dissonance scheme registered for the current user.
