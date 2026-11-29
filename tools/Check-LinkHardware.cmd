@echo off
setlocal
set "OP_LINK_EXE=%~dp0..\target\release\openperipheral.exe"
if not exist "%OP_LINK_EXE%" (
    echo The OpenPeripheral release executable was not found.
    exit /b 2
)
echo Inspecting LINK and the independent monitor. iCUE stays active.
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -Command "$dir=Join-Path $env:LOCALAPPDATA 'OpenPeripheral\Diagnostics'; [IO.Directory]::CreateDirectory($dir) | Out-Null; $log=Join-Path $dir ('link-native-' + [guid]::NewGuid().ToString('N') + '.txt'); Start-Transcript -LiteralPath $log | Out-Null; try { & $env:OP_LINK_EXE link descriptor; Write-Host ('Descriptor exit: ' + $LASTEXITCODE); & $env:OP_LINK_EXE link fallback check; Write-Host ('Monitor exit: ' + $LASTEXITCODE) } finally { Stop-Transcript | Out-Null }; Write-Host ('Local diagnostic: ' + $log)"
pause
