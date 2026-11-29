# Hardware compatibility

The diagnostic covers Windows-present USB nodes and HID collections with metadata published by Windows. Device-specific protocol support requires a separate implementation and qualification.

| Device | Locally observed in read-only inventory | Upstream evidence | Still unverified |
| --- | --- | --- | --- |
| iCUE LINK System Hub | `1B1C:0C3F`, PnP revision `0100`. HID interface 0 `FF42:0001`, interface 1 `FF42:0002`. | LINK telemetry, fan/pump control, RGB and downstream discovery in OpenLinkHub and Windows peers. OpenRGB uses interface 0 for its controller. | Board revision, application firmware, endpoint behavior, attached topology, fallback and safe duty bounds. |
| iCUE LINK RX RGB fans | No independent USB identity assigned from local evidence. | Reported as downstream LINK devices with tachometer, speed and RGB support. | Exact units, port placement, model/firmware and each capability. |
| iCUE LINK TITAN 240 RX | No independent pump identity assigned from local evidence. No `1B1C:0C4E` LCD node observed in this run. | OpenLinkHub lists TITAN H100i-class downstream models. The Windows rewrite lists TITAN 240; LinkMystic’s reported bench is a TITAN 360 RX LCD. | Exact pump revision/firmware, safe RPM and duty envelope, temperature data, hardware fallback and optional LCD. |
| DARK CORE RGB PRO | Wired `1B1C:1B80`, PnP revision `0500`. HID interface 1 `FF42:0001`, interface 2 `FF42:0002`. Owner-confirmed native descriptor for interface 1: input 65, output 65, feature 0 bytes, input/output IDs `[0]`. Vendor-reported firmware `5.0.41`. | OpenLinkHub and ckb-next distinguish wired `1B80` and receiver `1B81`. The fixed firmware request and candidate reply interpretation are upstream-derived. | Exclusive ownership, active response framing and correlation, side effects, board revision, wireless modes and settings support. |
| Ryzen 9 5900X and RTX 3060 | Listed in the brief. | Host sensor integrations vary by project and platform. | Exact host identity and usable sensor sources. No CPU/GPU temperature read was part of this run. |

PnP revision values are descriptor metadata. The DARK CORE firmware baseline comes from the vendor view. Hub presence alone does not establish any downstream model. See [upstream provenance](upstream.md) and the [native descriptor qualification record](protocols/dark-core-native-qualification.md).

The [Gate B protocol discovery plan](protocols/gate-b-discovery.md) maps the observed HID interfaces to upstream candidate transactions. All active firmware, topology, telemetry and configuration capabilities remain unqualified. The wired mouse uses interface 1, usage `FF42:0001`, as the upstream firmware-query candidate. Its interface 2 and the hub's interface 1 remain excluded from the plan.
