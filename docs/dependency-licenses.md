# Dependency license inventory

| Included component | Scope | License and distribution |
| --- | --- | --- |
| OpenPeripheral PowerShell/C# and Rust code and tests | Repository source | GPL-3.0-only. Retain copyright and SPDX notices and provide the license and applicable corresponding source when distributing. |
| Windows PowerShell 5.1 and inbox .NET Framework compiler/runtime | Host prerequisite | Microsoft Windows/platform terms. The repository ships scripts and original C# source, and does not bundle PowerShell, compiler or runtime binaries. |
| Windows SetupAPI | Host OS API | Microsoft Windows platform terms. The diagnostic links at runtime to the system DLL, which is not redistributed. |
| actions/checkout v4.2.2, `11bd71901bbe5b1630ceea73d27597364c9af683` | Hosted CI | MIT at the pinned commit. GitHub executes it in CI, and OpenPeripheral does not redistribute the action or its bundled dependencies. Preserve upstream license notices if redistribution is proposed. [Pinned license](https://github.com/actions/checkout/blob/11bd71901bbe5b1630ceea73d27597364c9af683/LICENSE) |
| GitHub Actions Windows runner image | Hosted CI environment | `windows-2025` is a hosted image label with platform tooling under separate terms. The image and tools are not shipped. |

The Windows workflow also runs `actions/upload-artifact` at `ea165f8d65b6e75b540449e92b4886f43607fa02` under MIT. Both Actions are hosted tooling. [Pinned license](https://github.com/actions/upload-artifact/blob/ea165f8d65b6e75b540449e92b4886f43607fa02/LICENSE)

The locked Rust crate inventory below records published license declarations. Prefer the MIT option where offered and preserve all applicable notices. Unicode-3.0 applies in addition to the selected license for unicode-ident. For binary redistribution, retain these notices and provide the applicable corresponding source, including build inputs. The rustc/Cargo toolchain and Microsoft build tools are build prerequisites. The source checkout does not vendor them or bundle a proprietary manufacturer SDK.

| Crate | Version | Declared license |
| --- | --- | --- |
| itoa | 1.0.19 | MIT OR Apache-2.0 |
| memchr | 2.8.3 | Unlicense OR MIT |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |
| quote | 1.0.47 | MIT OR Apache-2.0 |
| serde | 1.0.229 | MIT OR Apache-2.0 |
| serde_core | 1.0.229 | MIT OR Apache-2.0 |
| serde_derive | 1.0.229 | MIT OR Apache-2.0 |
| serde_json | 1.0.154 | MIT OR Apache-2.0 |
| syn | 3.0.10 | MIT OR Apache-2.0 |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| windows-link | 0.2.1 | MIT OR Apache-2.0 |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 |
| zmij | 1.0.23 | MIT |

Future crates, build scripts, drivers, SDKs, installers and webview dependencies require review when introduced. Update the locked inventory and corresponding notices for each addition.

Gate C uses the host's SetupAPI, HID and Kernel32 system libraries, adds no third-party crate, and keeps the exact locked upstream crate set. The vendored source bundle retains each crate's original notices and Cargo checksums. See [offline distribution](development-windows.md#offline-distribution).

The desktop uses the two locked Microsoft bindings above and the host's built-in Win32 UI APIs. No web runtime, external font or artwork is bundled. The executable artifact includes crate license texts.

## Pinned upstream evidence and reuse

The [upstream audit](upstream.md) identifies audited snapshots and links their license evidence. Those repositories serve as protocol research sources. Gate A contains no source imports. An independently written protocol description should identify the original observation and source. Adapted expressive text or source requires a separate license analysis and provenance record.

| Pinned source | Reuse position |
| --- | --- |
| OpenLinkHub `5cf1722f`, OpenLinkHubWindows `ff8c391b`, LinkMystic `b95b1789` | All include GPL v3 license text. Verify exact source file terms, upstream ports, bundled art and dependencies before import. Preserve credits and notices, identify changes and satisfy GPLv3 distribution requirements. |
| ckb-next `e22eaf2f` | Project declares GPL v2. Treat code as research-only unless a specific file grants a later version or separate permission. GPL-2.0-only is incompatible with the project license. |
| ckb-next/corsair-protocol `d628c914` | Documentation declares CC BY-SA 4.0. Keep attribution, license link and modification notices for adaptations and review share-alike obligations. |
| OpenRGB `9c8911c6` | Root GPL v2 text. Reviewed LINK detector identifies GPL-2.0-or-later. Review every proposed file and linked dependency separately before electing GPLv3. |
| HIDAPI `71c88299` | Offers GPL v3, BSD-style or original terms. BSD-style is a candidate with copyright, conditions and disclaimer retained as required in source and binary distributions. |
| liquidctl `292dc561`, coolerlink `d157235b` | Examined liquidctl Corsair drivers declare GPL-3.0-or-later. coolerlink declares GPL-3.0-only and credits OpenLinkHub. Preserve the upstream chain of attribution if reusing. |
| Corsair iCUE SDK `890bc3e2` | Redistribution rights for vendor binaries and other components are unverified. Excluded from reuse and packaging. |
| Tauri `9379ff12` | Upstream identifies MIT/Apache-2.0 for code where applicable and separate terms for the logo. The study does not cover WebView2 redistribution or a future package graph. |

License ambiguities block importing the affected file or artifact. They do not prevent citing a commit as protocol research.
