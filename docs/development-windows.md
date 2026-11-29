# Windows development

Install [Microsoft Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) and select **Desktop development with C++**, including the MSVC x64/x86 compiler and a Windows SDK. Complete the installer and applicable license prompts. Install [rustup](https://rust-lang.org/tools/install) with the Windows MSVC host. Cargo comes with Rust. The repository pins Rust and requests rustfmt and Clippy through its [toolchain file](../rust-toolchain.toml).

Open a new PowerShell terminal in the checkout. Verify the installation and do a build before relying on the tools.

```powershell
rustup show active-toolchain
rustc -V
cargo -V
cargo fmt --version
cargo clippy --version
cargo build --workspace --locked
cargo run --locked -p openperipheral-cli -- --version
```

Optionally verify the compiler with a standalone source file containing `fn main() { println!("OpenPeripheral toolchain OK"); }`. Use `rustc smoke.rs -o smoke.exe` and run `.\smoke.exe` in a scratch directory.

## Offline development and delivery

On a connected machine, install the pinned toolchain and run `cargo fetch --locked`. For isolated builds, prepare an approved offline Windows compiler/SDK install layout and copy the exact Rust toolchain plus Cargo cache, or run `cargo vendor --locked vendor` and retain the emitted Cargo source replacement configuration. Keep the lockfile and checksum metadata. Retain vendored license notices if distributing the source bundle. CI fetches the locked graph once and uses `--offline` for build, Clippy, tests and release. There is no runtime dependency on Cargo, rustup, an active service, or an Internet connection.

Build the Windows executable with `cargo build --release --locked --offline -p openperipheral-cli`. Verify its SHA-256 with `Get-FileHash .\target\release\openperipheral.exe -Algorithm SHA256`. Alternatively download the Windows MSVC artifact from the Gate B Actions run, extract it and compare its checksum. From PowerShell on a Windows x64 system, run the extracted executable directly.

```powershell
.\openperipheral.exe --version
.\openperipheral.exe devices list --vendor 1B1C
.\openperipheral.exe devices list --vendor 1B1C --json
.\openperipheral.exe devices export .\inventory.json --vendor 1B1C
.\openperipheral.exe doctor
.\openperipheral.exe protocols list
.\openperipheral.exe simulate
```

Run parity while the devices are stable and the existing cooling controller is running. The script compares the sanitized schema and tuple multisets, including duplicates. Product descriptions are local-only and can be spot checked in the human-readable views. PnP revision is metadata and does not determine firmware.

```powershell
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File .\tools\Test-NativeParity.ps1 -Executable .\target\release\openperipheral.exe
```
