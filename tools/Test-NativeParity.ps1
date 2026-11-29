# SPDX-License-Identifier: GPL-3.0-only
#Requires -Version 5.1
param([Parameter(Mandatory)][string]$Executable, [string]$VendorId = '1B1C')
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Executable).Path
$bootstrap = Join-Path $PSScriptRoot 'diagnostics/Get-OpenPeripheralInventory.ps1'
$temp = Join-Path ([IO.Path]::GetTempPath()) ('openperipheral-parity-' + [guid]::NewGuid() + '.json')
$fields = 'kind','vendor_id','product_id','interface_number','collection_number','usage_page','usage_id','pnp_revision'
function ConvertTo-Keys($rows) {
    foreach ($row in $rows) {
        ($fields | ForEach-Object {
            $value = $row.$_
            if ($null -eq $value) { '-' } else { [string]$value }
        }) -join '|'
    }
}
try {
    & $bootstrap -VendorId $VendorId -ExportPath $temp 6>$null
    $old = Get-Content -Raw -LiteralPath $temp | ConvertFrom-Json
    $native = & $exe devices list --vendor $VendorId --json | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Native inventory failed' }
    if ($old.schema_version -ne $native.schema_version -or
        $old.platform -ne $native.platform -or $old.vendor_filter -ne $native.vendor_filter) {
        throw 'Inventory report headers differ'
    }
    $oldKeys = @(ConvertTo-Keys $old.devices)
    $newKeys = @(ConvertTo-Keys $native.devices)
    if ($oldKeys.Count -ne $newKeys.Count -or
        (($oldKeys | Sort-Object) -join "`n") -cne (($newKeys | Sort-Object) -join "`n")) {
        throw 'Inventory entries differ. Check for topology changes and repeat under stable conditions.'
    }
    Write-Host "Passive parity passed for $($newKeys.Count) entries."
    $native.devices | Group-Object kind,vendor_id,product_id |
        Select-Object @{n='Tuple';e={$_.Name}},Count
} finally {
    if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp }
}
