# ADR 0004 — Win32 desktop with a separate service

**Status** Implemented for the first Windows desktop build. Revisit when a second platform becomes a release target.

The desktop uses Rust and native Win32 controls with the Microsoft `windows-sys` bindings. Native buttons, editable-text selection in read-only views, keyboard navigation, and the system save dialog provide standard Windows interaction and accessibility surfaces. The shell owns resizing and appearance colors, with System, Dark, and Light available for the current session. Accessibility has not undergone a full assistive-technology audit.

| Candidate | Windows and offline distribution | Maintainability and portability |
| --- | --- | --- |
| Tauri 2 | Native packaging and bundled local resources are supported. Offline Windows installation must stage or bundle WebView2. The accessibility surface comes through browser semantics and the web runtime. | Good cross-platform reach with a Rust/web split. Web assets, JS tooling, WebView2 licensing and an offline runtime strategy add work for this release. Tauri code is MIT/Apache-2.0 where applicable. [Windows installer modes](https://v2.tauri.app/distribute/windows-installer/) |
| egui/eframe | Native desktop build without a webview. Text and controls are drawn by the toolkit. Accessibility depends on integration such as AccessKit. | Good portability and rapid iteration. A graphical framework, windowing and rendering dependencies enlarge the source and license graph. [egui project](https://github.com/emilk/egui) |
| Win32 controls | Runs on Windows without WebView2 or a browser. Ships with the companion executable and standard system controls. No proprietary artwork, external fonts or downloaded assets. | Small source graph and native interaction. Win32 layout and theme handling are Windows-specific. The service IPC client and typed snapshots can be reused by a future frontend. [Windows controls](https://learn.microsoft.com/en-us/windows/win32/controls/window-controls) |

The desktop starts one sibling service with inherited pipes, validates an IPC v1 snapshot and closes the child on mode changes or app exit. Refresh can restart a failed service. A worker keeps startup and response handling off the UI thread. Responses are bounded and checked for version, mode and inventory schema. Simulation produces labeled service data including downstream components. Diagnostic exports contain validated numeric inventory data and an explicit origin. Cooling, lighting and profile controls are gated. The GUI has no dependency on the Windows HID adapter or other hardware-access library.

Ship portable MSVC binaries and notices for development review. A native installer, signing, persisted settings, additional platform shells and a dedicated shared service are outside this build. The existing CLI, bootstrap and vendored-source verification remain supported.
