@echo off
setlocal
echo Read-only LINK fallback readiness check. iCUE stays active.
"%~dp0..\target\release\openperipheral.exe" link fallback check %1
set "OP_EXIT=%errorlevel%"
pause
exit /b %OP_EXIT%
