# SPDX-License-Identifier: GPL-3.0-only
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Destination)

$ErrorActionPreference = 'Stop'
$absolute = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Destination)
if (Test-Path -LiteralPath $absolute) { throw 'Destination already exists.' }
$parent = Split-Path -Parent $absolute
$null = New-Item -ItemType Directory -Path $parent -Force
$archive = Join-Path $parent ('openperipheral-source-' + [Guid]::NewGuid() + '.zip')
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $commit = git rev-parse HEAD
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    git archive --format=zip "--output=$archive" $commit
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Expand-Archive -LiteralPath $archive -DestinationPath $absolute
    Push-Location $absolute
    try {
        $vendorConfig = cargo vendor --locked --offline vendor
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        $null = New-Item -ItemType Directory -Path .cargo -Force
        if (Test-Path .cargo/config.toml) { throw 'Review existing Cargo config before installing vendor source replacement.' }
        $vendorConfig | Set-Content -Encoding ascii .cargo/config.toml
        $commit | Set-Content -Encoding ascii SOURCE-COMMIT.txt
    } finally {
        Pop-Location
    }
} finally {
    Pop-Location
    if (Test-Path -LiteralPath $archive) { Remove-Item -LiteralPath $archive }
}
