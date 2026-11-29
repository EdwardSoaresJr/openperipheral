# Windows desktop development build

Extract the Windows x64 archive. Keep `openperipheral-desktop.exe` and `openperipheral-service.exe` in the same directory, with the other CLI and license files. Verify the relevant entries in `SHA256SUMS.txt` with `Get-FileHash -Algorithm SHA256`. Launch `openperipheral-desktop.exe` from Explorer. Refresh requests a new passive snapshot. The mode switch restarts the companion in simulation or passive mode. Diagnostics reports connection and hardware-session state. Settings displays appearance, About and license information.

The app uses inbox Win32 controls and does not require WebView2, installation of Rust or an auto-starting service. For offline installation, stage the complete archive and any required Microsoft VC++ runtime on the target before disconnecting. The package does not include a setup installer or redistribution of Windows system libraries. For offline rebuilding, stage MSVC, the Windows SDK and pinned Rust, then use the vendored source archive. [Build guide](development-windows.md)

Close the desktop window before removal. Its owned companion shuts down with it. Delete the extracted directory to uninstall. Any manually exported reports are outside the installation and can be retained or removed separately. Appearance is stored in `%LOCALAPPDATA%\OpenPeripheral\appearance-v1.txt`. Delete that file to reset it.

To launch a demonstration directly:

```powershell
.\openperipheral-desktop.exe --simulate --dark
```
