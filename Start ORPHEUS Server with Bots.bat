@echo off
setlocal
call "%~dp0scripts\PLAY_ORPHEUS.cmd" -ServerOnly %*
exit /b %ERRORLEVEL%
