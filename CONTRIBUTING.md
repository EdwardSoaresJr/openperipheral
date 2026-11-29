# Contributing

Keep changes small and testable. Include the affected operating systems, target identity and firmware when known, source commit and file for external findings, and verification status. Label simulated fixtures and upstream observations. Never include serial numbers, device paths, proprietary assets, or raw traces in public submissions.

Run `powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File .\tests\Test-Inventory.ps1` on Windows. See [verification](docs/testing.md) for live inventory checks and future hardware-in-the-loop procedures. Owner authorization is required for any hardware write, including changing an operating mode during testing. Use the protocol template for any new device proposal.
