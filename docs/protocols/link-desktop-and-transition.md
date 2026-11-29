# LINK desktop and controller transition

The companion decodes built-in LINK topology, RPM and temperature reports in Simulation mode. Devices shows downstream channel and port, Cooling shows fan RPM, pump RPM and coolant temperature, and Lighting shows LED counts and a solid color preview. Passive mode enumerates Windows metadata and does not attach LINK measurements or open a LINK endpoint.

The GPL v3 model mappings adapt [OpenLinkHubWindows](https://github.com/CodeCat04/OpenLinkHubWindows/blob/ff8c391b6d206d3f91fa8c0dc66a69e0be7e8d55/data/lsh.json) by CodeCat04 and contributors, derived from Nikola Jurkovic and contributors' [OpenLinkHub model data](https://github.com/jurkovic-nikola/OpenLinkHub/blob/5cf1722f23dfb2d38b04d8e7bd5301e60bc51526/database/external/lsh.json). The port split follows [Windows discovery](https://github.com/CodeCat04/OpenLinkHubWindows/blob/ff8c391b6d206d3f91fa8c0dc66a69e0be7e8d55/src/hub/mod.rs#L1129). The [existing codecs](gate-b-codecs.md) document report offsets, sensor availability and continuation. This adaptation maps RX RGB, RX RGB MAX and TITAN models and retains unknown identities by type and model number. It labels temperature as coolant only for mapped TITAN pump channels in the offline layout.

## Coexistence and rollback

OpenLinkHubWindows asks operators to exit iCUE and competing RGB software before attaching to the hub. The pinned implementation enters software mode during startup, discovers devices and starts workers. On orderly stop it attempts hardware mode if the hub was not marked failed. A failed mode write or crash leaves fallback unknown. [Pinned README](https://github.com/CodeCat04/OpenLinkHubWindows/blob/ff8c391b6d206d3f91fa8c0dc66a69e0be7e8d55/README.md) · [Pinned hub implementation](https://github.com/CodeCat04/OpenLinkHubWindows/blob/ff8c391b6d206d3f91fa8c0dc66a69e0be7e8d55/src/hub/mod.rs)

1. With iCUE active, record the profile, hub firmware, downstream labels and an idle baseline for each fan, the pump, and coolant. Confirm which independent measurement remains available when iCUE exits. Agree on stop thresholds and an observation window.
2. Separately authorize a fallback-only rehearsal. While idle and supervised, stop only the approved iCUE controller components without starting a second controller. Verify fan and pump operation and coolant trend independently. If readings cannot be verified, immediately restore iCUE. Confirm that it reclaims the hub and restores the baseline profile.
3. After fallback and restoration succeed, separately authorize one exclusive LINK diagnostic transaction. Confirm the collection, firmware, current telemetry and release procedure. Compare the response with the iCUE baseline. Endpoint selection changes shared state. Keep startup, mode changes, RGB and duty writes out of the discovery trial.
4. Abort on lost readings, contention, unexpected framing, a threshold crossing, or failed handback. Cancel and drain owned I/O, release the collection, restore iCUE, and recheck cooling. If safe cooling cannot be confirmed, end the rehearsal and use the owner's system shutdown plan.

Fallback and restoration have not been physically verified on this machine. Leave iCUE in control until an independently monitored rehearsal is separately approved.

## Mouse handle investigation

The elevated no-share open failed with sharing violation 32. The primary-PC launcher searches the PnP physical device object name and exact VID/PID/interface fragment using Microsoft Sysinternals Handle. A matching handle identifies a process with that object open. An empty list cannot establish availability because the handle may be unnamed or exposed under a different kernel name. Keep the inspection read-only. No vendor-documented mouse-only handle release has been established.
