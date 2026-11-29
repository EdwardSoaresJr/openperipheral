# OpenPeripheral engineering instructions

## Product and architecture

- Keep installation and operation offline-first. Runtime must work without Corsair or other third-party servers, accounts, telemetry, subscriptions, or forced updates.
- Do not include proprietary manufacturer code, SDK binaries, firmware, captures containing proprietary assets, or artwork. Record source and license before importing anything.
- Use a Rust hardware core and an independent background service. The replaceable desktop client uses versioned, authorized local IPC and does not own hardware or cooling.
- Implement Windows first. Keep transport, timing, sensors, IPC, and service lifecycle behind cross-platform boundaries.
- Pin build inputs, document offline builds and maintain the dependency license inventory. Keep tooling and CI convenience separate from runtime requirements.

## Hardware and cooling

- Treat cooling safety as a release prerequisite. A feature stays disabled until its device, firmware, recovery and safe operating bounds are qualified.
- Enforce single-owner access and serialized per-device I/O. Detect conflicting controllers and disarm on ambiguity. A cooperative lock is not proof of external exclusivity.
- Keep existing cooling management running unless the owner has explicitly approved a transition and recovery procedure. Never stop or disable an existing cooling manager as part of discovery or to make a test pass.
- Never send speculative hardware commands. Document report framing, interface selection, expected reply, side effects, ownership, deadlines and recovery before proposing an active operation. Endpoint selection, startup and cleanup can change hardware state even when the goal is a read.
- Any hardware write requires explicit owner authorization for the operation, target and test session. Treat HID output or feature reporting, mode switching, and commands that open or close device endpoints as writes for authorization purposes. Firmware flashing requires a separately approved development gate.
- Preserve safe behavior across stale or invalid sensing, timeouts, disconnect, restart and suspend. Stop active testing on contention, unexpected replies, lost telemetry or uncertainty. Follow the approved recovery procedure. Never improvise a reset, mode switch or cooling command.

## Evidence and delivery

- Record repository, commit, path, applicable license and derivation for each protocol finding. Distinguish simulator results, upstream-reported behavior, passive physical enumeration and physically verified protocol behavior. Never fabricate or promote results across those categories.
- Keep identifiers, serial numbers, personal paths and raw logs or captures out of public commits and reports. Review exports before sharing.
- Make small reviewable commits, preserve both histories during integration, and run relevant automated tests. Document acceptance criteria for each gate and report blockers instead of bypassing them.
- Keep hosted CI free of physical-device requirements and hardware-writing tests. Record physical verification separately with exact hardware/firmware and an approved procedure.
- Honor gate boundaries. Gate A permits planning and passive OS inventory. Gate B execution requires separate owner authorization. Update these instructions only with owner approval when a project requirement changes.

See [cooling safety](docs/safety.md), [verification](docs/testing.md), [dependency licenses](docs/dependency-licenses.md), and [protocol records](docs/protocols/README.md).
