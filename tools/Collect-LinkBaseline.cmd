@echo off
setlocal
set "OP_LINK_CLI=%~dp0..\target\release\openperipheral.exe"
set "OP_LINK_CSV=%~1"
if not exist "%OP_LINK_CLI%" (
    echo The OpenPeripheral release CLI was not found.
    exit /b 2
)
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -Command "$ErrorActionPreference = 'Stop'; $dir = Join-Path $env:LOCALAPPDATA 'OpenPeripheral\Diagnostics'; [IO.Directory]::CreateDirectory($dir) | Out-Null; $raw = & $env:OP_LINK_CLI devices list --vendor 1B1C --json; if ($LASTEXITCODE -ne 0) { throw 'Windows inventory failed.' }; $hub = @(($raw | ConvertFrom-Json).devices | Where-Object { $_.product_id -eq '0C3F' }); $icue = @(Get-Process | Where-Object { $_.ProcessName -match '^(iCUE|Corsair)' } | Select-Object -ExpandProperty ProcessName -Unique); $baseline = [ordered]@{ captured_at = [DateTimeOffset]::Now.ToString('o'); origin = 'Windows passive inventory and optional owner-selected iCUE CSV'; link_hub_windows_nodes = $hub; controller_process_names_advisory = $icue; downstream_topology = $null; vendor_sensor_sample = $null }; if ($env:OP_LINK_CSV -and (Test-Path -LiteralPath $env:OP_LINK_CSV -PathType Leaf) -and [IO.Path]::GetExtension($env:OP_LINK_CSV) -eq '.csv') { $row = Import-Csv -LiteralPath $env:OP_LINK_CSV | Select-Object -Last 1; if ($row) { $sample = [ordered]@{}; foreach ($field in $row.PSObject.Properties) { if ($field.Name -match '(?i)^(time|timestamp|date)$|fan|pump|coolant|liquid' -and [string]$field.Value -match '^[\d\s.,+:/-]+(?:\s*(?:rpm|c|f))?$') { $name = $field.Name -replace '[^\p{L}\p{N}\s.#()%_-]', ''; $sample[$name] = $field.Value } }; $baseline.vendor_sensor_sample = $sample } }; $path = Join-Path $dir ('link-baseline-' + [guid]::NewGuid().ToString('N') + '.json'); $baseline | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $path -Encoding UTF8; Write-Host ('Local LINK baseline: ' + $path); Write-Host 'Windows inventory completed. iCUE and cooling controls were untouched.'"
set "OP_EXIT=%errorlevel%"
pause
exit /b %OP_EXIT%
