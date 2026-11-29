# Verification

## Gate A

CI runs the Windows PowerShell tests on pushes and pull requests. It compiles the C# helper in-process with Windows PowerShell and exercises parser fixtures, real SetupAPI enumeration on the runner, export schema, filtering and overwrite rejection. A hosted runner provides OS integration evidence. Hardware identity and cooling claims require separate bench evidence.

## Service and protocol work

Use synthetic fixtures for response parsing, malformed lengths, unknown models, sequence mismatches, delayed replies, disconnects, and sensor errors. Use a fake monotonic clock for freshness and a mock transport to assert that fault transitions suppress unauthorized writes. Treat fixture data as synthetic and credit or restrict distribution of captured material. Test Windows service lifecycle and IPC ACLs across users, sessions and service restarts. Run CI without physical controller access.

## Hardware-in-the-loop

Use manually dispatched, owner-attended bench sessions with a per-run approved device/firmware/operation list. Record topology, firmware, model, baseline under the existing controller, independent temperature/RPM measurements, timestamps, abort thresholds, recovery action, and pass/fail per transition. Keep a known-good controller and cooling recovery available. Start with identity and baseline. Require bounded testing and documented restoration for any control operation. Use independent measurements during disconnect, forced termination, OS sleep, and shutdown. Do not arm an automatic release test against a physical device. See [safety](safety.md) for the promotion criteria.
