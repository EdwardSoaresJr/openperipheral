# Cooling safety design

Gate A observes Windows inventory exclusively. The following is an implementation and validation design for later owner-approved work.

## Authority and readiness

Use one service-wide single-instance lock with a system-scoped ACL and one serialized, bounded worker per physical hub. Derive an internal identity from verified topology and descriptors with an exclusive lease where the OS/driver permits it. The lease protects cooperating OpenPeripheral instances. Detect conflicting iCUE services/processes, other known writers and device-sharing failures. Treat exclusive-access uncertainty, permission failure and repeated contention as disarming conditions. A process list is advisory and cannot prove that every other controller is absent. Keep the hardware in its known-good mode until a compatible, uncontended session is established. Keep UI clients, lighting workers and plugins outside the cooling ownership path. Where RGB shares the same handle, schedule it through that worker below cooling deadlines.

Use explicit states for observation, readiness, active control, degraded sensing, handoff and fault. Activate only when the exact device/firmware/topology, operating bounds, fallback, telemetry sources, profile and owner authorization are verified. An unknown identity or malformed topology stays in observation. Treat each reconnect as a new session and discard prior measurements and pending writes.

## Sensors and bounds

Independently validate channel identity, physical range, monotonic sample time, rate plausibility and freshness. Bound timeouts against verified hardware limits and detect missing, stuck, invalid and stale readings. Avoid interpreting zero or last-known-good data as a current valid measurement. Maintain a verified per-device minimum and maximum for each pump and fan, with the pump unable to enter fan-stop duty. Derive constants, critical thresholds, tachometer limits, hysteresis and maximum allowed latency from manufacturer evidence and owner-approved testing, with a conservative operating envelope. Keep zero-RPM cooling disabled until a separate safe operating case exists.

With a responsive, verified device, stale or failed sensors trigger the validated safe pump/fan policy and a local alarm. Confirm commanded outcomes with fresh tachometer readings where possible. If the device cannot respond, enter a fault and rely on the independently verified hardware fallback for that failure. If no acceptable fallback can be demonstrated, withhold software cooling support for that combination. Coalesce repeated writes and set a deadline so slow lighting, sensor or IPC work cannot starve cooling.

## Failure and recovery

| Event | Required behavior and validation |
| --- | --- |
| UI closes or user signs out | SCM service retains ownership and enforces the current validated policy. Verify across interactive sessions. |
| Service hangs or crashes | SCM restart is supplementary. Measure firmware/hardware behavior across a forced kill and a stalled I/O worker, including the interval before restart. Restart into observation and revalidate identity, conflict, sensor freshness and baseline before rearming. |
| USB disconnect/reconnect | Invalidate handles and queued work, surface loss, and rely on fallback while absent. Re-enumerate with bounded backoff and require a new validated session. No automatic USB reset. |
| Sleep/resume | Prefer measured hardware handoff before suspend using supported notifications. Treat resume as a new session and verify behavior when notification or completion is missed. |
| Orderly shutdown or uninstall | Stop accepting changes, request the verified handoff by a bounded deadline, record acknowledgment, then release ownership. A successful reply alone does not establish ongoing cooling. |
| Power loss, other writer, unsupported firmware | Verify actual cooling and recovery behavior on the approved bench where applicable. Re-enter observation on conflict, version change or ambiguous topology. Restore known-good cooling using the bench recovery procedure if necessary. |

Before enabling cooling, physically verify safe steady-state fan and pump behavior and transition timing for every supported failure path on the exact hardware. Log reason codes, timing and state locally without storing unique identities in shareable diagnostics. [Bench verification procedure](testing.md).
