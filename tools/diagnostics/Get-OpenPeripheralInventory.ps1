# SPDX-License-Identifier: GPL-3.0-only
#Requires -Version 5.1
[CmdletBinding()]
param(
    [ValidatePattern('^[0-9A-Fa-f]{4}$')][string]$VendorId,
    [string]$ExportPath
)

$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT') { throw 'This inventory requires Windows.' }
. (Join-Path $PSScriptRoot 'Report.ps1')
if (-not ('OpenPeripheral.Diagnostics.SetupInventory' -as [type])) {
    Add-Type -Path (Join-Path $PSScriptRoot 'SetupInventory.cs')
}
$entries = @(
    foreach ($kind in @('usb', 'hid')) {
        foreach ($device in [OpenPeripheral.Diagnostics.SetupInventory]::Enumerate($kind -eq 'hid')) {
            $entry = ConvertTo-InventoryEntry $device $kind
            if ($VendorId -and $entry.vendor_id -ne $VendorId) { continue }
            $description = $device.BusDescription
            if (-not $description) { $description = $device.Description }
            $entry | Add-Member -NotePropertyName product_description -NotePropertyValue $description
            $entry
        }
    }
)

$entries | Format-Table kind, vendor_id, product_id, interface_number, collection_number,
    usage_page, usage_id, pnp_revision, product_description -AutoSize -Wrap | Out-Host
if ($ExportPath) {
    # Only allowlisted numeric identifiers and fixed labels leave the local console.
    $sanitized = @($entries | Select-Object kind, vendor_id, product_id, interface_number,
        collection_number, usage_page, usage_id, pnp_revision)
    $json = [ordered]@{
        schema_version = 1
        platform = 'windows'
        vendor_filter = $(if ($VendorId) { $VendorId.ToUpperInvariant() } else { $null })
        devices = $sanitized
    } | ConvertTo-Json -Depth 4
    $destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($ExportPath)
    $stream = [IO.File]::Open($destination, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
    try {
        $bytes = [Text.Encoding]::UTF8.GetBytes($json + [Environment]::NewLine)
        $stream.Write($bytes, 0, $bytes.Length)
    } finally {
        $stream.Dispose()
    }
    Write-Host "Wrote sanitized inventory to $destination"
}
