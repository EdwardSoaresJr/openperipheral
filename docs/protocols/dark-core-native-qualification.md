# DARK CORE native descriptor qualification

The owner opened and released the wired DARK CORE RGB PRO collection from native Windows PowerShell using shared zero desired access. Target `1B1C:1B80`, interface 1, usage `FF42:0001`. Windows reported input 65 bytes, output 65 bytes, feature 0 bytes, input IDs `[0]` and output IDs `[0]`. The owner reported vendor firmware `5.0.41`. No output or feature reports were sent. Existing cooling and iCUE remained active.

The native success points toward an execution-environment restriction in the earlier Codex open. The precise cause remains unconfirmed. Access troubleshooting stops unless native execution fails again. Shared descriptor access supplies no ownership evidence.

## Proposed approved experiment

On native Windows, first identify competing access to the exact vendor collection. Use read-only handle inspection if needed. If iCUE owns it, use a documented mouse-only release only if it preserves cooling and the owner approves that action. Otherwise use an isolated Windows bench. Do not stop cooling services or close foreign handles. Keep alternate input available. A no-share open of the exact collection is mandatory, and failure ends the run.

After separate owner approval, use the opt-in build below from the repository root. The default build and release package keep firmware gated before device discovery. Hosted GitHub Actions also rejects the command before device discovery in the opt-in build. The hosted runner builds the opt-in binaries in a separate target directory from the executable archive.

```powershell
cargo build --release --locked --offline -p openperipheral-cli --features mouse-firmware-experiment
.\target\release\openperipheral.exe bench guide
```

In a separately approved elevated native PowerShell, initialize the machine-wide ledger only if absent and there is no unresolved prior operation. To inspect the existing record without modifying it, run the following command.

~~~powershell
reg.exe query 'HKLM\SOFTWARE\OpenPeripheral\Bench' /v DarkCoreInterruptedOperationV1 /reg:64
~~~

The elevated console is required by the default machine registry permissions. Following any prior attempt, use recovery only after explicit clearance and confirmed terminal release.

```powershell
.\target\release\openperipheral.exe bench recover
```

At the recovery prompt, enter CLEAR DARK CORE INTERRUPTED OPERATION only after confirming terminal release, normal mouse operation and owner clearance. If the record is absent on a fresh setup, the same confirmation initializes it.

After operation-specific approval, use the same elevated native console on the qualified bench:

```powershell
.\target\release\openperipheral.exe bench firmware
```

Enter `5.0.41`, confirm the exclusive descriptor-only open with `OPEN DARK CORE DESCRIPTOR ONLY`, and enter `PREPARE ONE DARK CORE FIRMWARE GRANT`. Review the output and confirm `AUTHORIZE ONE DARK CORE FIRMWARE QUERY` only for the explicitly approved run. The worker reacquires the global mutex, opens the same collection without sharing, rechecks framing and the path, and durably reserves the ledger before submitting output.

The candidate operation uses one 65-byte Windows output buffer beginning `00 08 02 13` with zero padding and at most one 65-byte candidate input with ID slot 0, under a two-second monotonic deadline. The buffer contents and interpretation are upstream-derived. Windows descriptor caps support the proposed buffer sizes and ID slot. They do not establish reply status, correlation or side effects. The result is an uncorrelated firmware version candidate only. There are no retries, initialization, mode or configuration changes, firmware flashing, feature reports, or LINK operations. Before the final authorization phrase, cancel by declining the prompt or closing the console. Once the phrase is accepted, a write may already be pending. On timeout or uncertainty, leave the console open for worker drain and follow the explicit recovery procedure. [Pinned upstream source](https://github.com/jurkovic-nikola/OpenLinkHub/blob/5cf1722f23dfb2d38b04d8e7bd5301e60bc51526/src/devices/darkcorergbproWU/darkcorergbproWU.go#L1102) · [Ledger and recovery](gate-f-readiness.md)

After final authorization, Ctrl+C or Ctrl+Break requests cancellation. Leave the native console open until the sanitized terminal report appears. The signed-off transaction deadline still applies to I/O, and Windows may take longer to acknowledge cancellation and release the handles and mutex. Repeated cancellation signals do not force termination while the operation drains. Closing the window or ending the process is not graceful cancellation. If termination occurs or release cannot be established, retain the ledger and follow the separate recovery procedure.

Copy only the `Sanitized experiment evidence:` JSON line for independent review. It contains Windows-reported transfer counts, the candidate input ID slot, up to three subsequent header bytes, outcome and terminal release timings, write completion state, the vendor baseline, and the candidate decode and comparison when available. A missing count means no successful Windows completion count was observed. Keep any other raw data private and outside the checkout. The CLI does not save or print the complete response. A matching candidate leaves response identity and protocol verification unresolved.

Headers-only ETW remains independent of the active work. Analyze the owner-supplied ETL once available. Header traces can support attribution and timing, while firmware fields and payload semantics require appropriate separate evidence.
