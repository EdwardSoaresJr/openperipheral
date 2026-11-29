# OpenPeripheral v0.1.0-alpha.1 — developer preview draft

**Prepared for owner review. Publication pending approval.**

OpenPeripheral provides passive Windows USB/HID inventory, sanitized diagnostic exports, a desktop companion and clearly labeled simulation. This preview is for development and bench planning. **Cooling, lighting, profiles, and peripheral control are unavailable. Keep existing cooling and iCUE in place.**

| Capability | Status |
| --- | --- |
| Windows x64 passive inventory and diagnostic export | Available |
| Windows desktop and companion, simulated LINK hub, RX RGB, TITAN 240 RX and DARK CORE | Available, clearly marked |
| DARK CORE descriptor examination | Requires separately approved operator access. Physical descriptor results are not included. |
| DARK CORE firmware experiment | Gated. No physical result and no grant issuer in this build. |
| LINK firmware, topology, fan/pump RPM and coolant temperature | Physical qualification pending |
| Hardware control, automatic service installation, firmware flashing | Unavailable |

The portable package contains the desktop, companion and CLI programs, GPL-3.0 text, third-party notices, setup guide, and SHA-256 manifest. Stage the x64 VC++ runtime where needed. Transfer the folder intact for offline installation, verify the hashes, then launch the desktop. Close the app and remove the extracted folder to uninstall. Appearance preferences are stored under the user's local OpenPeripheral settings directory.

The release staging set includes corresponding Git source and a separate vendored source archive with Cargo checksums and original crate licenses. A prepared Rust/MSVC/Windows SDK environment is required to rebuild offline. [Desktop guide](desktop-windows.md) · [Bench procedure](protocols/gate-e-qualification.md)
