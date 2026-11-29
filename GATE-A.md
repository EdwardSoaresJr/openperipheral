# OpenPeripheral Gate A report

**November 28, 2026.** The Windows repository foundation and passive diagnostic are operational. The evidence supports moving to an owner review of Gate B. It does not qualify any hardware for software cooling or device control.

## 1. Repository and branch

The local Git repository is in this directory on `main`. Foundation commit `8cf9ce4` contains the initial source, audit and policies. This report is committed separately. There is no remote configured. The local commits use a per-command Codex identity. Repository-wide Git identity settings were not changed.

## 2. Upstream research matrix

The [source audit](docs/upstream.md) covers all seven requested projects at pinned commits, plus liquidctl, coolerlink and Corsair’s iCUE SDK. It traces target IDs, Windows architecture, protocol domains, startup and shutdown, cooling behavior, reuse and limitations. It includes selected issue evidence. The review prioritizes the owner’s device families and relevant adjacent controllers. An exhaustive upstream device catalog, issue census and transitive license audit remain outside the verified evidence.

## 3. License compatibility

OpenPeripheral uses GPL-3.0-only. No upstream device code or proprietary redistributables were included. Candidate reuse includes HIDAPI under its BSD-style option and GPLv3-compatible files with verified provenance. GPL-2.0-only source requires independent implementation or separate permission. OpenRGB demonstrates why file-level licensing matters. See the [license assessment and sources](docs/upstream.md#license-assessment).

## 4. Recommended architecture

Build an independent Rust core and Windows service with a versioned local named-pipe interface. Use reviewed general-purpose transports where helpful and keep the desktop client replaceable. Defer the Tauri 2 and React/TypeScript adoption decision until WebView2 provisioning, release licensing, and offline behavior are verified. See the [architecture decision](docs/adr/0001-architecture.md).

## 5. Hardware safety

The service owns and serializes device access. It must disarm on conflicts and unknown firmware, reject invalid or stale sensing, use verified pump and fan bounds, and manage reconnect, sleep, resume, shutdown and crash recovery without the UI. Actual cooling during loss of software or USB is a release prerequisite. An upstream handoff command or fallback claim does not establish it. See the [safety design](docs/safety.md) and [bench verification plan](docs/testing.md).

## 6. Supported and unverified capabilities

| Evidence from the local Windows inventory | Remaining verification |
| --- | --- |
| LINK System Hub `1B1C:0C3F`, PnP revision `0100`, HID interface 0 `FF42:0001` and interface 1 `FF42:0002`. | Hub firmware, board revision, downstream topology, control, and fallback. |
| Wired DARK CORE RGB PRO `1B1C:1B80`, PnP revision `0500`, including vendor HID interfaces 1 and 2. | Product firmware, hardware revision, wireless receiver or Bluetooth mode, and feature behavior. |
| RX RGB fans and TITAN 240 RX were not individually identified by Windows inventory. | Confirm exact topology and downstream product/firmware from existing owner-visible information, then qualify capabilities separately. |

Neither PnP revision value proves a firmware or PCB version. The [compatibility matrix](docs/compatibility.md) records the corresponding upstream claims. The only supported Gate A capability is passive Windows inventory and reporting.

## 7. Repository foundation

The checkout includes a [README](README.md), [contribution guide](CONTRIBUTING.md), [security policy](SECURITY.md), [GPL license](LICENSE), [third-party notices](THIRD_PARTY.md), [protocol templates](docs/protocols/README.md), [roadmap and offline build strategy](docs/roadmap.md), [automated and bench test strategy](docs/testing.md), and a [GitHub Actions workflow](.github/workflows/ci.yml).

## 8. Diagnostic utility

The [PowerShell CLI](tools/diagnostics/Get-OpenPeripheralInventory.ps1) uses Windows SetupAPI for present USB nodes and HID collections. It reports available VID/PID, interface and collection number, usage page/ID, PnP revision and local product descriptions. Optional JSON export includes an allowlist of numeric metadata and refuses to overwrite an existing file. No device handles were opened and no hardware reports, mode changes or writes were sent.

## 9. Build and test results

The native helper compiled through Windows PowerShell on Windows build 26200. The unfiltered smoke run returned 32 USB PnP nodes and 28 HID collections. Counts are OS inventory entries, which can include multiple interfaces per physical device. The test script passed its parser, live enumeration, export allowlist, filtering and overwrite checks. The CLI restores no packages. GitHub Actions was added locally and has no hosted run. Rust and desktop builds were deferred with the framework and service implementation. No hardware-in-the-loop cooling validation was performed.

## 10. Outstanding risks and blockers

- Verify exact hub, fan and pump identities, revisions, firmware and current baseline.
- Establish safe cooling bounds and firmware fallback after failed initialization, suspension, software failure and loss of USB with independent measurements.
- Validate contention and device ACL behavior on a Windows service account. Presence of a running process is an imperfect conflict signal.
- Review authorization, timeout and cancellation semantics of the selected native transport. Review offline installation, dependency licenses and the eventual remote CI run.

## 11. Proposed Gate B scope

Reconcile the passive inventory with vendor-visible firmware and topology. Specify a versioned capability registry, implement and test a transport-free service state machine, and prepare a narrowly scoped bench plan. Any active status operation needs proof of its side effects and separate owner approval before execution. Cooling or other device writes require an explicit operation-specific approval and a verified recovery path.

## 12. Owner collection procedure

1. Open Windows PowerShell in this repository on the target desktop, with the devices connected and existing cooling software running.
2. Run the following commands. The output file is created in the repository directory.

   ```powershell
   $report = Join-Path (Get-Location) ('openperipheral-inventory-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.json')
   powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File .\tools\diagnostics\Get-OpenPeripheralInventory.ps1 -VendorId 1B1C -ExportPath $report
   Get-Content -Raw -LiteralPath $report
   ```

3. Review and attach the JSON. In plain text, add the mouse connection mode, the LINK hub’s firmware, the TITAN 240 RX firmware if displayed, the fan count and port topology, and any hardware revision shown by the existing vendor UI or a visible non-serial label. Enter “unknown” for missing values.
4. If a normally used wireless receiver is already configured, a second collection in that mode is optional. Use a fresh filename and label the mode. Keep the cooling equipment connected. There is no need to change profiles, run updates, or unplug the hub.

Gate B and active device communication remain pending owner authorization.
