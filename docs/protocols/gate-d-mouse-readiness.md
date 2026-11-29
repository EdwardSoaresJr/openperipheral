# DARK CORE first-response qualification

The first experiment remains disabled. The new authorization object is consumed by value, limited to one firmware operation, and bound to the exact HID identity, selected collection path, firmware record, admitted framing, test-session ID and monotonic expiry. The current build has no issuer, deserializer or override. A same-process session reservation prevents additional operations while a worker is opening, active, cancelling, draining or quarantined. Normal terminal return after resource release closes the reservation. A worker panic stays quarantined, and a caller timeout alone never clears it.

## Practical evidence path

| Evidence | How to obtain it |
| --- | --- |
| Installed firmware | View the existing vendor application's device settings for the wired mouse and record the displayed version. PnP revision has a separate meaning. |
| VID/PID, interface, collection and usage | Run passive OS inventory. Confirm one wired match at `1B1C:1B80`, interface 1, usage `FF42:0001`, with no additional collection suffix in the observed identity. Keep the selected Windows path private. |
| Exact lengths and report ID convention | Review the pinned upstream conventions and Microsoft HIDP caps API. If the lengths or ID slot cannot be established from an approved existing capture, separately authorize one isolated descriptor-only handle check on the bench. Read caps and, if needed, report-ID capabilities and close without output or feature reports. |
| Header and response identity | Prefer a previously collected, approved capture of the vendor firmware lookup for the exact firmware. Header and correlation behavior may remain unknown until a reply exists. Do not require an established response predicate as a circular prerequisite to a raw evidence-only experiment. |
| Ownership | Use an isolated Windows machine, alternate input, one connected wired candidate and no other mouse controller. Review known processes as advisory and require a no-share handle for the exact collection. Keep the primary system's cooling active. |

## Proposed bounded experiment

Separately approve the descriptor-only step where needed, then approve one raw wired DARK CORE query under [the Gate C bench procedure](gate-c-dark-core-bench.md), with the firmware, exact collection and request framing recorded first. The one permitted output is the pinned firmware-query shape from that procedure. Obtain a baseline on the isolated bench, require an unambiguous match and confirmed input/output sizing, then send at most one fixed request and accept at most one length- and report-ID-valid **candidate** response within the shared two-second deadline. Keep unrelated controllers and traffic off the bench. Do not promote a capability, retry or modify any device setting. Save only owner-approved evidence and note ordering, framing, any unexpected input and comparison against the vendor-visible version. A plausible version alone is insufficient to establish response identity.

On timeout, cancellation, mismatch, contention, or unexpected mouse behavior, stop and use the alternate input. Treat the session as quarantined until terminal completion and resource release. An already submitted request can still finish during cancellation. Do not reset the device or repeat the query. Reassess reply semantics and side effects before any later operation. This procedure is preparation for separate authorization, not an activation path in the desktop or service.
