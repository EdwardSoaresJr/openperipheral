# SPDX-License-Identifier: GPL-3.0-only
param([string]$NoticesDirectory)
$ErrorActionPreference = 'Stop'
$metadata = cargo metadata --locked --offline --format-version 1 | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$inventory = Get-Content -Raw docs/dependency-licenses.md
foreach ($pkg in $metadata.packages | Where-Object source) {
    $row = '| ' + $pkg.name + ' | ' + $pkg.version + ' | ' + $pkg.license + ' |'
    if (!$pkg.license -or !$inventory.Contains($row)) {
        throw "Missing or mismatched license inventory entry for $($pkg.name) $($pkg.version)."
    }
    $packagePath = Split-Path -Parent $pkg.manifest_path
    $notices = @(Get-ChildItem -LiteralPath $packagePath -File |
        Where-Object Name -Match '^(LICENSE|COPYING|UNLICENSE|NOTICE)')
    if (!$notices.Count) { throw "No license texts for $($pkg.name) $($pkg.version)." }
    if ($NoticesDirectory) {
        $destination = Join-Path $NoticesDirectory "$($pkg.name)-$($pkg.version)"
        $null = New-Item -Path $destination -ItemType Directory -Force
        $notices | Copy-Item -Destination $destination
    }
}
Write-Host 'Locked dependency license declarations match the reviewed inventory.'
