# SPDX-License-Identifier: GPL-3.0-only
function ConvertTo-InventoryEntry {
    param($Device, [ValidateSet('usb', 'hid')][string]$Kind)

    $identity = $null
    $usage = $null
    $ids = @($Device.HardwareIds) + @($Device.CompatibleIds)
    foreach ($id in $ids) {
        if ($id -match '^(?:USB|HID)\\VID_([0-9a-f]{4})&PID_([0-9a-f]{4})(?=&|$)') {
            $identity = $Matches
            break
        }
    }
    $vid = $productId = $revision = $interface = $collection = $usagePage = $usageId = $null
    if ($null -ne $identity) {
        $vid = $identity[1].ToUpperInvariant()
        $productId = $identity[2].ToUpperInvariant()
        # Windows publishes multiple rankings; revision and MI may be in distinct IDs.
        foreach ($id in $ids) {
            if ($id -notmatch "^(?:USB|HID)\\VID_${vid}&PID_${productId}(?=&|$)") { continue }
            if ($null -eq $revision -and $id -match '&REV_([0-9a-f]{4})(?=&|$)') {
                $revision = $Matches[1].ToUpperInvariant()
            }
            if ($null -eq $interface -and $id -match '&MI_([0-9a-f]{2})(?=&|$)') {
                $interface = [Convert]::ToInt32($Matches[1], 16)
            }
            if ($null -eq $collection -and $id -match '&COL([0-9a-f]{2})(?=&|$)') {
                $collection = [Convert]::ToInt32($Matches[1], 16)
            }
        }
    }
    if ($Kind -eq 'hid') {
        foreach ($id in $ids) {
            if ($id -match '^HID_DEVICE_UP:([0-9a-f]{4})_U:([0-9a-f]{4})$') {
                $usage = $Matches
                break
            }
        }
        if ($null -ne $usage) {
            $usagePage = $usage[1].ToUpperInvariant()
            $usageId = $usage[2].ToUpperInvariant()
        }
    }
    [pscustomobject][ordered]@{
        kind = $Kind
        vendor_id = $vid
        product_id = $productId
        interface_number = $interface
        collection_number = $collection
        usage_page = $usagePage
        usage_id = $usageId
        pnp_revision = $revision
    }
}
