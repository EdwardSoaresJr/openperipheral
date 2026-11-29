# Device family protocol record

- Identity and supported firmware boundaries. Record VID/PID, interface, usage, device mode, hardware revision, firmware, and downstream model identifiers where applicable.
- Provenance. Record repository, commit, source path, effective license, capture ownership, and observed versus inferred behavior for each finding.
- Transport and framing. Record lengths, response expectations, timeouts, units, encoding and ordering only after evidence exists.
- Lifecycle. Describe open behavior, mode changes, handoff, reconnect, de-duplication, read side effects and controller conflicts.
- Safety. Record valid operating ranges, fallback/protection behavior, watchdog evidence, independent measurements and maximum safe interruption.
- Verification. Record fixture provenance, physical setup, permitted operations, results and unsupported combinations.
