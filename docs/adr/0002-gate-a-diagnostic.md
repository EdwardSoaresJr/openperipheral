# ADR 0002 — Keep the Gate A inventory utility until native parity

**Status** Accepted for Gate A. The production direction remains the independent Rust service in [ADR 0001](0001-architecture.md).

Gate A needed a Windows inventory utility that reads USB and HID metadata without opening hardware handles. Windows PowerShell 5.1 can compile a small original C# helper with the inbox .NET Framework compiler and call SetupAPI directly. That made the utility runnable on the target Windows system without a package restore, extra SDK or separate runtime install. The delivered diagnostic has always been PowerShell with a C# interop helper. References to Rust describe the intended production hardware core.

No Rust workspace was initialized because Gate A delivered passive inventory and architecture research. It did not implement a production service or device protocol. Adding an empty workspace would not validate the diagnostic or the proposed hardware abstraction.

Keep the utility as a supported Windows bootstrap and troubleshooting tool while the production service is developed. Its current cost is maintaining a small Windows-specific implementation and its tests using inbox components. The duplication would become material if both implementations acquired independent support matrices, export schemas or active protocol logic. Keep the PowerShell/C# utility limited to passive enumeration and leave device commands and cooling ownership to the service.

When production Rust work is authorized, define a passive inventory interface distinct from the active transport and inject it into the service. Implement a Windows SetupAPI adapter with a typed metadata and redaction boundary. Reuse the JSON contract and parser fixtures to test compatibility, including missing metadata, interface/collection numbers, and export sanitization. Compare both tools on hosted Windows and authorized physical hardware without opening device handles. Once the Rust service or CLI supports inventory without taking device ownership and has a practical offline installation path, choose one implementation to maintain. Retire the C# utility unless it still serves a distinct bootstrap or support need.
