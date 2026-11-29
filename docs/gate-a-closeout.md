# Gate A closeout

The authoritative repository is [EdwardSoaresJr/openperipheral](https://github.com/EdwardSoaresJr/openperipheral), public, with default branch `main`. GitHub identifies the initialization license as GPL-3.0. The product uses GPL-3.0-only.

## Integration

The integration branch preserves GitHub's initialization commit `d5c4841` and the local Gate A commits `8cf9ce4` and `d45818b` through merge `813e644`. The merge keeps GitHub's GPL-3.0 text and integrates the local foundation README with the GitHub project description. The historical [Gate A report](../GATE-A.md) describes the initial local-only checkout. Current integration and CI results are recorded in the GitHub checks and owner handoff.

## Deliverables and evidence

- [Engineering instructions](../AGENTS.md) specify offline runtime, a Rust service and local IPC, provenance, single ownership, cooling safety and explicit authorization boundaries.
- [Dependency license inventory](dependency-licenses.md) documents the included source, platform prerequisites and pinned CI action. No upstream code is incorporated.
- [Windows CI](../.github/workflows/ci.yml) compiles the C# inventory helper and tests OS enumeration, parser fixtures, sanitization and JSON export. Hosted runs require no physical device and send no hardware commands. Rust checks are inapplicable until a Rust crate is added.
- [Hardware compatibility](compatibility.md) records prior passive physical enumeration of LINK System Hub and wired DARK CORE RGB PRO. Hosted CI provides separate OS and software evidence.
- [Gate B plan](protocols/gate-b-discovery.md) records candidate report framing, possible state changes and staged verification for firmware, topology, RPM, coolant temperature and mouse configuration.

Firmware, exact downstream models, concurrency, cooling fallback and transport deadlines remain unresolved. No hardware commands were transmitted during closeout. Existing cooling management stayed active. Gate B execution requires separate owner authorization.
