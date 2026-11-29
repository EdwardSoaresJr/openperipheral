# DARK CORE physical checkpoint

Later owner-observed descriptor results and the separately gated experiment procedure are recorded in [native descriptor qualification](dark-core-native-qualification.md).

The owner reported firmware **5.0.41** and has only the primary Windows computer available. Passive Windows inventory returned ten rows for the wired `1B1C:1B80` device and one candidate collection at interface 1, `FF42:0001`, with no separate collection suffix. Process detection saw no known controller in the available process view. This is advisory and does not establish ownership. iCUE and cooling were left in place.

The owner separately approved one shared, zero-desired-access descriptor-only attempt with alternate input ready. The attempt returned `Contended` before capability results. That build mapped several ownership errors to the same result. A later OS mutex creation check succeeded without a hardware open. The original error cannot yet be attributed to the mutex or the selected collection open. No descriptor lengths or report IDs were obtained. There was no retry and no output or feature report was sent. The updated adapter reports mutex creation failures separately from descriptor open failures and retains the Windows error code.

## Separate diagnostic operations

- `openperipheral.exe bench guide` is passive and prints the exact detected candidate count. It needs no descriptor approval.
- `openperipheral.exe bench descriptor-primary` is a separately approved shared descriptor-only option. It requests zero access and shares read, write and delete access for compatibility with other openers. The exact prompt is `OPEN SHARED DARK CORE DESCRIPTOR ONLY`. Keep cooling management running. Stop on ownership failure; do not stop iCUE, repeatedly open the collection, or improvise another access mode.
- On an isolated Windows bench, `openperipheral.exe bench descriptor` uses the unambiguous no-share descriptor route after its separate prompt. It reports input, output and feature maxima, known input/output report IDs, and collection release.
- `openperipheral.exe bench prepare` performs the separately confirmed isolated descriptor check, then can prepare a sealed in-memory review grant from that collection and parsed vendor firmware. Exact 65-byte input/output maxima and explicit [0] ID evidence are required. Missing or mixed IDs fail closed. The grant is tied to the process session, expires after 30 seconds, and allows one operation in its claim. The build provides no way to unwrap it or transmit.
- `openperipheral.exe bench firmware` remains disabled.

## Durable interruption recovery

The active worker owns the global mutex, checks the machine-wide 64-bit registry ledger under `HKLM\SOFTWARE\OpenPeripheral\Bench`, and rechecks the exact collection and framing. Immediately before its fixed output operation, it writes an unresolved DWORD marker and flushes the hive. A missing ledger, inaccessible key, unknown marker, unresolved attempt or failed flush blocks output. The marker stays set even after a reply so a second attempt requires manual review. The durable marker identifies the fixed operation and deliberately omits collection paths and device serials.

`openperipheral.exe bench recover` is a separate elevated, interactive recovery action. Before confirming, establish terminal completion or process termination, confirm release and normal mouse operation with alternate input, and obtain owner clearance. The same global mutex prevents clearance while another diagnostic owns it. Confirm `CLEAR DARK CORE INTERRUPTED OPERATION` to initialize or clear the ledger when no prior operation is in flight. This action changes only the registry ledger. A timed-out caller is not proof that the underlying session released.

## Exact proposed first experiment

The proposed target is the single wired DARK CORE RGB PRO `1B1C:1B80`, interface 1, HID usage `FF42:0001`, on a separately approved isolated Windows bench with alternate input and the actual vendor firmware baseline. Use a no-share handle and the global reservation. Confirm the report sizes and ID convention first. The candidate request is one 65-byte Windows output buffer beginning `00 08 02 13` followed by zeros. Expect at most one 65-byte candidate input with ID slot 0 within two monotonic seconds. Compare the normalized 64-byte response version offsets 3/4 and little-endian 5–6 with the recorded baseline. Header interpretation and response correlation remain unknown. A match alone does not promote device support. [Pinned upstream firmware request and parser](https://github.com/jurkovic-nikola/OpenLinkHub/blob/5cf1722f23dfb2d38b04d8e7bd5301e60bc51526/src/devices/darkcorergbproWU/darkcorergbproWU.go#L1102)

Abort on uncertain framing, missing approval, ambiguity, contention, timeout, cancellation, unexpected reply, or pointer behavior. Preserve quarantine until terminal completion and release. Use alternate input, do not retry or reset, and handle the ledger through explicit recovery after reviewing the event. There are no LINK commands or software-mode changes. Transmission needs a later, separate owner approval and activation review. At this checkpoint the request framing is unverified because actual descriptor values are unavailable.
