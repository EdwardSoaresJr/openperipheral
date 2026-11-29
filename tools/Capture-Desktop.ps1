# SPDX-License-Identifier: GPL-3.0-only
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Executable,
    [Parameter(Mandatory)][string]$Output,
    [ValidatePattern('^[0-9]+x[0-9]+$')][string]$Size = '1366x768',
    [switch]$Simulate
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
if (-not ('OpenPeripheralCapture' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class OpenPeripheralCapture
{
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
}
'@
}
$null = [OpenPeripheralCapture]::SetProcessDPIAware()
$exe = (Resolve-Path -LiteralPath $Executable).Path
$destination = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output)
if (Test-Path -LiteralPath $destination) { throw 'Capture destination already exists.' }
$argsForDesktop = @("--size=$Size")
if ($Simulate) { $argsForDesktop += '--simulate','--dark' } else { $argsForDesktop += '--light' }
$child = Start-Process -FilePath $exe -ArgumentList $argsForDesktop -PassThru
try {
    $deadline = [DateTime]::UtcNow.AddSeconds(8)
    do {
        $child.Refresh()
        if ($child.HasExited) { throw "Desktop exited early ($($child.ExitCode))." }
        $hwnd = $child.MainWindowHandle
        if ($hwnd -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 100
    } while ([DateTime]::UtcNow -lt $deadline)
    if ($hwnd -eq [IntPtr]::Zero) { throw 'Desktop window did not appear.' }
    Start-Sleep -Milliseconds 1200
    $rect = New-Object OpenPeripheralCapture+Rect
    if (![OpenPeripheralCapture]::GetWindowRect($hwnd, [ref]$rect)) { throw 'Could not read window bounds.' }
    $bitmap = New-Object Drawing.Bitmap(($rect.Right - $rect.Left), ($rect.Bottom - $rect.Top))
    try {
        $graphics = [Drawing.Graphics]::FromImage($bitmap)
        try {
            $dc = $graphics.GetHdc()
            try {
                if (![OpenPeripheralCapture]::PrintWindow($hwnd, $dc, 2)) { throw 'PrintWindow failed.' }
            } finally { $graphics.ReleaseHdc($dc) }
        } finally { $graphics.Dispose() }
        $bitmap.Save($destination, [Drawing.Imaging.ImageFormat]::Png)
        "Captured actual window $($bitmap.Width)x$($bitmap.Height)."
    } finally { $bitmap.Dispose() }
} finally {
    if (!$child.HasExited) {
        $null = $child.CloseMainWindow()
        if (!$child.WaitForExit(6500)) { $child.Kill(); $child.WaitForExit() }
    }
    $child.Dispose()
}
