# ADR 0001 — Independent service with a separate desktop client

**Status** Proposed for OpenPeripheral. Gate A implements passive inventory.

| Option | Strength | Cost and risk |
| --- | --- | --- |
| Fork an existing app | Working upstream device knowledge and configuration examples | A Linux web-server fork carries deployment and Windows port costs. The Windows Rust rewrite is closer and already uses a local webview, but ties hub behavior to the application lifecycle and has a narrower device scope. LinkMystic has a child engine and Windows HID support, with Electron and a user-session app supervising it. |
| Adopt compatible communication modules | Reduces transport maintenance and preserves tested OS abstractions | GPL-3.0-compatible modules can be candidates after file-level review. Device modules entwined with UI, profiles and safety logic carry operational assumptions. HIDAPI under its BSD option is a good transport candidate where native OS support is needed. |
| Independent implementation from documented evidence | Own lifecycle, validation, service boundaries and device capabilities across platforms | Requires protocol documentation and bench verification per firmware and mode. Manufacturer SDK documentation covers an iCUE integration API. Community evidence remains necessary for hub/device wire behavior. |

**Decision** Build an independent implementation, using reviewed general-purpose transport code where it adds value. Use Rust for protocol parsers, typed domain models, configuration and service policies. Keep Windows device access behind a narrow interface with injectable transport, clock and sensors. Retain protocol and safety logic across future Linux/macOS service adapters. Gate A uses inbox PowerShell and SetupAPI to avoid introducing dependencies before device and service requirements are known.

On Windows, run a least-privilege SCM-managed service under a dedicated identity if device ACLs permit. Keep device writes behind service-owned, per-device serialized workers and explicit capability checks. Use a versioned, local named-pipe API with bounded frames, explicit ACLs, peer authorization, typed configuration operations and status events. Reject remote clients and raw report forwarding. Use a service-owned, ACL-protected, schema-versioned local configuration with atomic replacement and last-known-good recovery. Validate profile changes on both load and update. Use discrete local socket/service adapters on Linux and macOS.

Evaluate Tauri 2 with bundled React/TypeScript only after validating offline install and runtime behavior. It uses an embedded OS webview, which differs by platform and needs a WebView2 provisioning plan on Windows. Evaluate a native view if the deployment target requires independence from a webview runtime. Keep the client replaceable and service control independent of the UI. No HTTP listener, browser launch, vendor SDK, Corsair servers or account, cloud definitions, app telemetry, or forced updates are needed for the design. Check dependencies for incidental networking as part of release verification.

GPL-3.0-only is the initial repository license. Review the transitive graph, installer and asset licenses before adopting any dependency. See [license assessment](../upstream.md#license-assessment) and the [safety design](../safety.md).
