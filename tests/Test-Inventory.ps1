# SPDX-License-Identifier: GPL-3.0-only
#Requires -Version 5.1
$ErrorActionPreference = 'Stop'
$diagnostics = Join-Path (Split-Path -Parent $PSScriptRoot) 'tools/diagnostics'
. (Join-Path $diagnostics 'Report.ps1')

function Assert-Equal($actual, $expected, [string]$label) {
    if ($actual -cne $expected) { throw "${label}: expected '$expected', got '$actual'" }
}

$fixture = [pscustomobject]@{
    HardwareIds = @('HID\VID_1b1c&PID_0c3f&REV_0100', 'HID\VID_1b1c&PID_0c3f&MI_00&COL02')
    CompatibleIds = @('HID_DEVICE_UP:ff42_U:0001')
}
$entry = ConvertTo-InventoryEntry $fixture 'hid'
Assert-Equal $entry.vendor_id '1B1C' 'vendor'
Assert-Equal $entry.product_id '0C3F' 'product'
Assert-Equal $entry.interface_number 0 'zero-based interface'
Assert-Equal $entry.collection_number 2 'collection'
Assert-Equal $entry.usage_page 'FF42' 'usage page'
Assert-Equal $entry.usage_id '0001' 'usage'
Assert-Equal $entry.pnp_revision '0100' 'revision'
$missing = ConvertTo-InventoryEntry ([pscustomobject]@{
    HardwareIds = @('USB\ROOT_HUB30')
    CompatibleIds = @('HID_DEVICE_UP:FF42_U:0001')
}) 'usb'
Assert-Equal $missing.vendor_id $null 'root hub without VID'
Assert-Equal $missing.usage_page $null 'USB node has no HID usage'

$reportPath = Join-Path ([IO.Path]::GetTempPath()) ("openperipheral-test-" + [guid]::NewGuid() + ".json")
try {
    $cli = Join-Path $diagnostics 'Get-OpenPeripheralInventory.ps1'
    & $cli -ExportPath $reportPath
    $report = Get-Content -Raw -LiteralPath $reportPath | ConvertFrom-Json
    Assert-Equal $report.schema_version 1 'schema version'
    Assert-Equal $report.platform 'windows' 'platform'
    Assert-Equal $report.vendor_filter $null 'unfiltered inventory'
    if ($null -eq $report.devices) { throw 'devices must be an array' }
    foreach ($row in $report.devices) {
        $keys = ($row.PSObject.Properties.Name | Sort-Object) -join ','
        Assert-Equal $keys 'collection_number,interface_number,kind,pnp_revision,product_id,usage_id,usage_page,vendor_id' 'export allowlist'
        if ($row.kind -cnotin @('usb', 'hid')) { throw 'Unexpected inventory kind' }
        foreach ($key in @('vendor_id', 'product_id', 'usage_page', 'usage_id', 'pnp_revision')) {
            if ($null -ne $row.$key -and $row.$key -cnotmatch '^[0-9A-F]{4}$') { throw "Invalid $key" }
        }
        foreach ($key in @('interface_number', 'collection_number')) {
            if ($null -ne $row.$key -and ($row.$key -isnot [int] -or $row.$key -notin (0..255))) {
                throw "Invalid $key"
            }
        }
    }
    $before = Get-Content -Raw -LiteralPath $reportPath
    $rejected = $false
    try { & $cli -VendorId 1B1C -ExportPath $reportPath } catch [System.IO.IOException] { $rejected = $true }
    Assert-Equal $rejected $true 'existing report rejected'
    Assert-Equal (Get-Content -Raw -LiteralPath $reportPath) $before 'existing report preserved'
    Remove-Item -LiteralPath $reportPath
    & $cli -VendorId 1b1c -ExportPath $reportPath
    $filtered = Get-Content -Raw -LiteralPath $reportPath | ConvertFrom-Json
    Assert-Equal $filtered.vendor_filter '1B1C' 'normalized filter'
    foreach ($row in $filtered.devices) { Assert-Equal $row.vendor_id '1B1C' 'filtered vendor' }
    Write-Host 'Inventory tests passed.'
} finally {
    if (Test-Path -LiteralPath $reportPath) { Remove-Item -LiteralPath $reportPath }
}
