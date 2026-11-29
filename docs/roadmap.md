# Roadmap

- **Gate A** Establish source provenance, decision records, safety requirements, repository checks, and passive inventory.
- **Proposed Gate B** Reconcile physical identity and firmware with source findings, build a transport-free safety model, review any active status operation for side effects, and prepare the owner-approved bench procedure. Further split active status and hardware-write work into separately authorized steps.
- **Later gates** Implement a verified hub and cooling service, then add non-cooling RGB and mouse management by exact device and mode. Prove offline installation and runtime before release. Add Linux or macOS transports after the Windows contracts stabilize.

## Offline builds and delivery

Gate A uses PowerShell 5.1, the .NET Framework compiler invoked by Add-Type, and built-in SetupAPI. It restores no packages. For the future service, pin Rust/MSVC toolchain and Windows SDK versions and commit Cargo.lock. Vendor reviewed crates with checksums and source notices, configure source replacement, and test `cargo build --frozen --offline` in a clean isolated machine with an approved toolchain bundle. Create a dependency inventory and review build scripts, linked native libraries, code generation, installer tooling, and redistributable terms before packaging.

A frontend, if adopted, must pin its runtime and lockfile, bundle assets and use a verified offline package cache. A WebView decision also needs a documented offline installation path, redistributable review, and an observed no-network application runtime. Publish source and exact build inputs alongside releases as required. Keep update checks opt-in and separate from normal device management.
