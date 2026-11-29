# OpenPeripheral

OpenPeripheral is an open-source, offline-first desktop hardware management project for Windows first. Its initial target is an alternative to Corsair iCUE and Corsair Web Hub for the iCUE LINK System Hub, RX RGB fans, TITAN 240 RX and DARK CORE RGB PRO.

Gate A ships a read-only Windows diagnostic. See the [Gate A report](GATE-A.md), [closeout](docs/gate-a-closeout.md), [compatibility matrix](docs/compatibility.md), [architecture decision](docs/adr/0001-architecture.md), [cooling safety design](docs/safety.md), and [roadmap](docs/roadmap.md).

## Collect a Windows diagnostic

Open Windows PowerShell in this repository. Use the desktop with the devices connected in their normal operating configuration. Keep the current cooling software running. No administrator rights are required under normal Windows policy.

```powershell
$report = Join-Path (Get-Location) ('openperipheral-inventory-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.json')
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File .\tools\diagnostics\Get-OpenPeripheralInventory.ps1 -VendorId 1B1C -ExportPath $report
Get-Content -Raw -LiteralPath $report
```

The diagnostic reads present USB PnP nodes and HID collection metadata through Windows SetupAPI. It works without device handles, a network connection, or a vendor SDK. Omit the vendor filter for a full machine inventory. Descriptions appear locally. The JSON contains numeric device metadata and the requested vendor filter. It omits descriptions, paths, raw PnP IDs, serial numbers, username, hostname, and time of collection. Similar entries can represent different USB interfaces, HID collections, or physical units. A null field means Windows did not publish that field in the metadata used by the tool. PnP revision is a Windows-reported descriptor value and must not be used as an application firmware version or PCB revision.

For an owner handoff, share the JSON after reviewing it. Separately note the mouse connection mode and the visible product model, firmware, and revision for each relevant device where the existing vendor UI or a visible non-serial label provides it. Record unavailable values as unknown. Repeat for an alternate mouse mode only if it is already configured and can be used normally. Keep the cooling hub connected and record the number of fans and their hub ports if known. No physical rewiring, firmware updates, or mode changes are required. If organization policy prevents execution, run on an approved system or use an approved signed copy.

## Native Windows diagnostic

The Gate B Rust CLI and workspace are documented in the [Windows development guide](docs/development-windows.md). The [offline codec notes](docs/protocols/gate-b-codecs.md) record provenance and physical-test boundaries. The PowerShell bootstrap remains available.

Gate C adds a [foreground status service and gated Windows HID adapter](docs/adr/0003-windows-hid-service.md). The [DARK CORE bench procedure](docs/protocols/gate-c-dark-core-bench.md) requires separate approval before any physical exchange.

The [Windows desktop development build](docs/desktop-windows.md) includes passive inventory, diagnostics and a service-backed simulation. The [desktop decision](docs/adr/0004-windows-desktop.md) records the framework tradeoffs.

Use `openperipheral.exe bench guide` for the passive owner checklist. The [Gate E bench procedure](docs/protocols/gate-e-qualification.md) distinguishes separately approved descriptor access from the gated firmware experiment. See the [developer preview draft](docs/preview-v0.1.0-alpha.1.md) for current capability limits.

## License

GPL-3.0-only. See [LICENSE](LICENSE) and [third-party notices](THIRD_PARTY.md).
