# LINK desktop and controller transition

The companion decodes built-in LINK topology, RPM and temperature reports in Simulation mode. Devices shows downstream channel and port. Cooling supports a three-point fan curve and a fixed fan target, selectable coolant or CPU input, a load scenario and three pump profiles. Lighting previews solid, pulse and rainbow effects. Profiles saves and restores one local simulation profile. Passive mode enumerates Windows metadata and does not attach LINK measurements or open a LINK endpoint.

The GPL v3 model mappings adapt [OpenLinkHubWindows](https://github.com/CodeCat04/OpenLinkHubWindows/blob/ff8c391b6d206d3f91fa8c0dc66a69e0be7e8d55/data/lsh.json) by CodeCat04 and contributors, derived from Nikola Jurkovic and contributors' [OpenLinkHub model data](https://github.com/jurkovic-nikola/OpenLinkHub/blob/5cf1722f23dfb2d38b04d8e7bd5301e60bc51526/database/external/lsh.json). The port split follows [Windows discovery](https://github.com/CodeCat04/OpenLinkHubWindows/blob/ff8c391b6d206d3f91fa8c0dc66a69e0be7e8d55/src/hub/mod.rs#L1129). The [existing codecs](gate-b-codecs.md) document report offsets, sensor availability and continuation. This adaptation maps RX RGB, RX RGB MAX and TITAN models and retains unknown identities by type and model number. It labels temperature as coolant only for mapped TITAN pump channels in the offline layout.

## Coexistence and rollback

OpenLinkHubWindows asks operators to exit iCUE and competing RGB software before attaching to the hub. The pinned implementation enters software mode during startup, discovers devices and starts workers. On orderly stop it attempts hardware mode if the hub was not marked failed. A failed mode write or crash leaves fallback unknown. [Pinned README](https://github.com/CodeCat04/OpenLinkHubWindows/blob/ff8c391b6d206d3f91fa8c0dc66a69e0be7e8d55/README.md) · [Pinned hub implementation](https://github.com/CodeCat04/OpenLinkHubWindows/blob/ff8c391b6d206d3f91fa8c0dc66a69e0be7e8d55/src/hub/mod.rs)

Corsair documents that TITAN RX and RX RGB can save fan and pump behavior in Device Memory Mode for operation while iCUE is absent. This establishes the supported mechanism. It supplies neither the active saved settings on this system nor evidence of recovery from a controller crash. [Corsair TITAN RX setup guide](https://www.corsair.com/ww/en/explorer/diy-builder/cpu-coolers/icue-link-titan-rx-rgb/)

1. With iCUE active, record the profile, hub firmware, downstream labels and an idle baseline for each fan, the pump, and coolant. Confirm which independent measurement remains available when iCUE exits. Agree on stop thresholds and an observation window.
2. Separately authorize a fallback-only rehearsal. While idle and supervised, stop only the approved iCUE controller components without starting a second controller. Verify fan and pump operation and coolant trend independently. If readings cannot be verified, immediately restore iCUE. Confirm that it reclaims the hub and restores the baseline profile.
3. After fallback and restoration succeed, separately authorize one exclusive LINK diagnostic transaction. Confirm the collection, firmware, current telemetry and release procedure. Compare the response with the iCUE baseline. Endpoint selection changes shared state. Keep startup, mode changes, RGB and duty writes out of the discovery trial.
4. Abort on lost readings, contention, unexpected framing, a threshold crossing, or failed handback. Cancel and drain owned I/O, release the collection, restore iCUE, and recheck cooling. If safe cooling cannot be confirmed, end the rehearsal and use the owner's system shutdown plan.

The observed fallback and restoration for one supervised rehearsal are recorded below. Keep iCUE in control outside an approved diagnostic.

## Primary-PC temperature and fallback readiness

The owner recorded this iCUE baseline on November 29, 2026. Both RX fans and the TITAN pump displayed Balanced in Device Memory Mode.

| Measurement | Normal iCUE | Device Memory Mode while iCUE was open |
| --- | ---: | ---: |
| RX RGB Fan #1 | 761 RPM | 805 RPM |
| RX RGB Fan #2 | 757 RPM | 791 RPM |
| TITAN 240 RX pump | 2173 RPM | 2190 RPM |
| Coolant | 33.7 °C | 34.2 °C |

These are vendor observations with iCUE open. Persistent settings and post-exit cooling remain unverified. Compare future readings in the corresponding control mode and record channel mapping before assigning a reported LINK slot to an individual RX fan. The observations are references rather than abort limits.

An independent HWiNFO log was advancing while iCUE remained active. Example readings were 42.9–43.2 °C from CPU Tctl/Tdie and 2276–2280 RPM from the motherboard AIO Pump channel. The source does not publish an independent coolant or RX-fan signal. Verify that the motherboard tach channel represents the TITAN before using it for the fallback rehearsal. The supervisor treats a drop of 20% from the immediately sampled pump baseline, a missing tach, stale samples, or agreed CPU limits as an abort.

The ASUS ROG STRIX X570-I GAMING has a firmware monitoring view, but that view is unavailable while Windows runs. No ACPI or third-party WMI CPU temperature could be read in the Codex session. ACPI thermal zones can represent platform zones rather than CPU package sensors, so OpenPeripheral does not substitute them for package temperature. [ASUS motherboard manual](https://dlcdnets.asus.com/pub/ASUS/mb/SocketAM4/ROG_STRIX_X570-I_GAMING/E15891_ROG_STRIX_X570-I_GAMING_UM_V2_WEB.pdf)

OpenPeripheral reads the GPLv3 OpenLinkHubWindows Sensors mapping without elevation or opening a USB controller. The [pinned shared ABI](https://github.com/CodeCat04/OpenLinkHubWindows/blob/ff8c391b6d206d3f91fa8c0dc66a69e0be7e8d55/sensors/shared.rs) is attributed to CodeCat04 and contributors. The adapter validates the version, provider status, CPU vendor, stable sequence counter and freshness. It has no fixed-temperature substitute. The actual provider is separately installed; its optional PawnIO driver and service are not shipped here. LibreHardwareMonitor is an MPL-2.0 external alternative on Windows. HWiNFO is already installed locally and can provide a separate CPU-only CSV log for the rehearsal; plugin/shared-memory redistribution is unnecessary. Keep any monitor's Corsair device polling disabled to avoid contention. [OpenLinkHubWindows sensor implementation](https://github.com/CodeCat04/OpenLinkHubWindows/blob/ff8c391b6d206d3f91fa8c0dc66a69e0be7e8d55/src/sensors.rs) · [LibreHardwareMonitor source](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor)

Five local iCUE hardware-profile cache files were present. One included a LinkTitanRgb entry with Balanced fan-mode fields and a numeric pump-mode field. The same cache contained a QxRgbFan object; it did not establish an RX RGB saved profile. The files cannot establish what the physical hub has retained or whether the matching iCUE profile is active. Confirm both TITAN and RX Device Memory Mode settings in the vendor view without saving changes before arranging a rehearsal.

The [readiness launcher](../../tools/Check-LinkFallbackReadiness.cmd) only samples and logs. It uses the OpenLinkHub Sensors service if present, or a fresh HWiNFO CSV dropped on it. The supervised script has a separate approved rehearsal path. It requires a progressing independent temperature feed, confirmed saved profiles, independent observation of fans/pump/coolant and agreed CPU limits. It attempts only normal close of the identified iCUE session process. If that merely minimizes to the tray, the script stops. It neither stops services nor treats main-process exit as proof of hub release. An independent timer can relaunch the signed iCUE executable, and the operator must confirm that the original profile and cooling readings resume.

## LINK transport

### Physical results, November 29, 2026

The supervised fallback rehearsal recorded four independent samples with iCUE closed. CPU temperature was 39.0–40.5 °C and the TITAN tach was 2,209–2,242 RPM. The owner observed both RX fans running and confirmed cooling readings resumed after iCUE relaunched. Coolant temperature was unavailable independently during the gap.

The first native exchange read LINK firmware 4.1.656. Topology returned status 3 in a later run without a mode transition. The supervised software-mode probe subsequently read the following topology. A separate successful telemetry run produced this snapshot:

| Port | Channel | Device mapping | Measured telemetry |
| --- | --- | --- | --- |
| 1 | 1 | TITAN 240 RX, type 17/model 4 | Pump 2,167 RPM, coolant 33.6 °C |
| 2 | 13 | RX RGB, type 15/model 0 | Fan 723 RPM |
| 2 | 14 | RX RGB, type 15/model 0 | Fan 722 RPM |

RPM and temperature reads request a continuation only when the declared fixed-width records exceed one report. The telemetry launcher completed the hardware-mode return write and verified iCUE running one second after exit. This establishes a bounded snapshot and successful process restoration. Fan/pump writes, steady-state monitoring, and crash recovery during software mode remain unverified. OpenPeripheral displays the captured snapshot with its timestamp.

The LINK codec adapts OpenLinkHubWindows firmware, endpoint and RGB packet framing with the existing topology and telemetry decoders. The opt-in native diagnostic opens the exact LINK vendor HID collection without sharing and reuses the deadline-bound Windows overlapped I/O. The supervised telemetry path requests firmware first, then briefly enters software mode to read topology, speed and temperature. It sends no duty or lighting changes. Windows report lengths and ID 0 must match the pinned hidapi framing before output. The endpoint exchange stops on ambiguous status, a wrong type, an unexpected continuation or an expired deadline. Injected tests cover failure handling. The bounded physical run is recorded above. After a complete native diagnostic the desktop can display a timestamped hardware candidate separately from simulation, with no background polling or control implied.

Native shared Windows descriptor access succeeded on interface 0, usage FF42:0001, with 513-byte input and output reports, no feature reports, and report ID 0 in both directions. The collection was released without output. This qualifies descriptor framing. The subsequent physical diagnostics also acquired exclusive transport access during the supervised handoff. The OpenLinkHub Sensors mapping was unavailable in the native check. The readiness launcher automatically checks a running HWiNFO CSV named OpenPeripheral-HWiNFO.csv in the Windows Documents known folder. HWiNFO documents unattended command-line sensor logging as a Pro feature. [HWiNFO license comparison](https://www.hwinfo.com/licenses/)

The first packet is the fixed firmware query. A valid firmware candidate is printed before the first topology endpoint opens. If any close, open, read or continuation step fails, the diagnostic reports the failed phase and treats endpoint state as uncertain. It issues no further LINK operations, drains any outstanding Windows I/O, releases ownership, and leaves restoration to the supervised iCUE procedure. An incomplete run does not replace the prior desktop snapshot.

After a successful fallback and restoration rehearsal, the separately authorized supervised diagnostic uses the same iCUE close and watchdog path. It checks the independent CPU source between LINK transactions, releases the collection before requesting iCUE restoration, and preserves the watchdog if the foreground executable exits early. The default launcher remains read-only. The owner verifies that the original iCUE profile and readings return after any supervised run.

For automatic rollback after a successful rehearsal, restore only the iCUE components and user session recorded during the baseline. Prove the restoration command while iCUE is still active, then move the restart action into an independent watchdog with a bounded deadline. Return the hub to hardware mode on orderly release before restarting iCUE. The watchdog can relaunch known components after a crash; it cannot guarantee restoration of the selected cooling profile or that hardware mode was reached. Profile and independent cooling checks remain mandatory. The automatic controller transition has not been enabled.

Run the passive Windows baseline with [Collect-LinkBaseline.cmd](../../tools/Collect-LinkBaseline.cmd). It requires a release build, uses normal user permissions, and saves local JSON outside the checkout. Drag an existing iCUE sensor CSV onto that same launcher to attach its latest matching readings. Those are vendor observations, while Windows PnP cannot reveal LINK downstream topology. Normal-user inventory and the simulation were tested without elevation. Exclusive LINK read/write access under a standard user remains unverified. OpenLinkHubWindows documents administration for its optional host CPU-sensor driver, which is separate from LINK telemetry.

For offline LINK analysis, run `openperipheral link decode MAJOR TOPOLOGY SPEED TEMPERATURE` with the vendor-observed firmware major and one or two normalized 512-byte replies per file, attributed to the same hub and observation interval. The decoder validates framing, joins the reports, and emits candidate topology and telemetry without device IDs or raw payload. It does not start a capture or a hardware exchange.

## Mouse handle investigation

The elevated no-share open failed with sharing violation 32. The primary-PC launcher searches the PnP physical device object name and exact VID/PID/interface fragment using Microsoft Sysinternals Handle. A matching handle identifies a process with that object open. An empty list cannot establish availability because the handle may be unnamed or exposed under a different kernel name. Keep the inspection read-only. No vendor-documented mouse-only handle release has been established.
