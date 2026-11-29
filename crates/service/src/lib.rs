// SPDX-License-Identifier: GPL-3.0-only
use openperipheral_core::{
    UsbId,
    inventory::{Entry, Inventory, Kind, Report},
};
use openperipheral_corsair::{DEVICES, link};
use serde::{Deserialize, Serialize};
use std::io;

pub const IPC_VERSION: u16 = 1;
pub const MAX_REQUEST_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    PassiveInventory,
    Simulation,
    AuthorizedDiagnosticSession,
    Monitoring,
    Control,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EventCode {
    GateClosed,
    InventoryUnavailable,
    UnsupportedVersion,
    InvalidRequest,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct DiagnosticEvent {
    pub code: EventCode,
    pub mode: Mode,
}

struct Sessions {
    mode: Mode,
}
impl Sessions {
    fn select(mode: Mode) -> Result<Self, DiagnosticEvent> {
        match mode {
            Mode::PassiveInventory | Mode::Simulation => Ok(Self { mode }),
            Mode::AuthorizedDiagnosticSession | Mode::Monitoring | Mode::Control => {
                Err(DiagnosticEvent {
                    code: EventCode::GateClosed,
                    mode,
                })
            }
        }
    }
}

#[derive(Debug, Serialize)]
struct CapabilityStatus {
    family: &'static str,
    candidate_hid_present: bool,
    evidence: &'static str,
    qualification: &'static str,
}

#[derive(Debug, Serialize)]
pub struct Status {
    mode: Mode,
    inventory_available: bool,
    inventory_count: usize,
    capabilities: Vec<CapabilityStatus>,
    events: Vec<DiagnosticEvent>,
    hardware_session: &'static str,
    transmission: &'static str,
    inventory: Option<serde_json::Value>,
    simulated_components: &'static [SimulatedComponent],
    link_devices: Vec<LinkDevice>,
    independent_cpu_celsius: Option<f32>,
    physical_link: Option<Box<PhysicalLink>>,
}

#[derive(Debug, Deserialize, Serialize)]
struct LinkDevice {
    channel: u8,
    port: u8,
    device_type: u8,
    model_id: u8,
    name: String,
    led_count: Option<u8>,
    fan_rpm: Option<u16>,
    pump_rpm: Option<u16>,
    coolant_tenths_c: Option<i16>,
}

impl From<link::Device> for LinkDevice {
    fn from(device: link::Device) -> Self {
        Self {
            channel: device.channel,
            port: device.port,
            device_type: device.type_id,
            model_id: device.model_id,
            name: device.name.into(),
            led_count: device.led_count,
            fan_rpm: device.fan_rpm,
            pump_rpm: device.pump_rpm,
            coolant_tenths_c: device.coolant_tenths_c,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
struct PhysicalLink {
    source: String,
    device: String,
    collected_unix_s: u64,
    firmware: String,
    devices: Vec<LinkDevice>,
}

fn physical_link_snapshot() -> Option<PhysicalLink> {
    use std::{
        fs,
        io::Read,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };
    let path = PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        .join("OpenPeripheral")
        .join("Diagnostics")
        .join("link-snapshot.json");
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(65_537)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 65_536 {
        return None;
    }
    let report: PhysicalLink = serde_json::from_slice(&bytes).ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    if report.source != "native_link_candidate"
        || report.device != "1B1C:0C3F"
        || report.collected_unix_s > now
        || report.devices.len() > 255
        || report.firmware.len() > 16
        || !report
            .firmware
            .bytes()
            .all(|c| c.is_ascii_digit() || c == b'.')
        || report
            .devices
            .iter()
            .any(|device| device.name.len() > 80 || device.name.chars().any(char::is_control))
    {
        return None;
    }
    Some(report)
}

#[derive(Debug, Serialize)]
struct SimulatedComponent {
    model: &'static str,
    details: &'static str,
}

const DEMO_COMPONENTS: &[SimulatedComponent] = &[
    SimulatedComponent {
        model: "iCUE LINK RX RGB fans",
        details: "Two downstream fans · demo RPM 820 and 850",
    },
    SimulatedComponent {
        model: "iCUE LINK TITAN 240 RX",
        details: "Downstream cooler · demo coolant temperature 29.1 °C",
    },
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    version: u16,
    operation: Operation,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Operation {
    Status,
}

#[derive(Debug, Serialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Response {
    Status {
        version: u16,
        status: Status,
    },
    Rejected {
        version: u16,
        event: DiagnosticEvent,
    },
}

pub struct Service<I> {
    inventory: I,
    sessions: Sessions,
}

impl<I: Inventory> Service<I> {
    pub fn new(inventory: I, mode: Mode) -> Result<Self, DiagnosticEvent> {
        Ok(Self {
            inventory,
            sessions: Sessions::select(mode)?,
        })
    }

    fn status(&self) -> Status {
        let mode = self.sessions.mode;
        let mut events = Vec::new();
        let result = self.inventory.enumerate();
        let entries = result.as_deref().unwrap_or_default();
        if result.is_err() {
            events.push(DiagnosticEvent {
                code: EventCode::InventoryUnavailable,
                mode,
            });
        }
        let evidence = if mode == Mode::Simulation {
            "synthetic"
        } else {
            "upstream_candidate"
        };
        let capabilities = DEVICES
            .iter()
            .map(|device| {
                let id = device.identity;
                let detected = entries.iter().any(|entry| entry.id == Some(id.usb));
                let candidate = entries.iter().any(|entry| {
                    entry.kind == Kind::Hid
                        && entry.id == Some(id.usb)
                        && entry.interface == Some(id.interface)
                        && entry.usage == Some((id.usage_page, id.usage_id))
                });
                CapabilityStatus {
                    family: device.name,
                    candidate_hid_present: entries.iter().any(|entry| {
                        entry.kind == Kind::Hid
                            && entry.id == Some(id.usb)
                            && entry.interface == Some(id.interface)
                            && entry.usage == Some((id.usage_page, id.usage_id))
                    }),
                    evidence,
                    qualification: if mode == Mode::Simulation {
                        "simulated"
                    } else if candidate {
                        "candidate"
                    } else if detected {
                        "detected"
                    } else {
                        "not_detected"
                    },
                }
            })
            .collect();
        Status {
            mode,
            inventory_available: result.is_ok(),
            inventory_count: entries.len(),
            capabilities,
            events,
            hardware_session: openperipheral_windows::mouse::session_phase().label(),
            transmission: openperipheral_windows::mouse::transmission().label(),
            inventory: result.as_ref().ok().map(|entries| {
                serde_json::to_value(Report::new(entries, None))
                    .expect("inventory serializes to JSON")
            }),
            simulated_components: if mode == Mode::Simulation {
                DEMO_COMPONENTS
            } else {
                &[]
            },
            link_devices: if mode == Mode::Simulation {
                link::demo()
                    .expect("valid built-in LINK simulation reports")
                    .into_iter()
                    .map(LinkDevice::from)
                    .collect()
            } else {
                Vec::new()
            },
            independent_cpu_celsius: independent_cpu(mode),
            physical_link: (mode == Mode::PassiveInventory)
                .then(physical_link_snapshot)
                .flatten()
                .map(Box::new),
        }
    }

    pub fn dispatch(&self, frame: &[u8]) -> Response {
        let reject = |code| Response::Rejected {
            version: IPC_VERSION,
            event: DiagnosticEvent {
                code,
                mode: self.sessions.mode,
            },
        };
        if frame.len() > MAX_REQUEST_BYTES {
            return reject(EventCode::InvalidRequest);
        }
        match serde_json::from_slice::<Request>(frame) {
            Ok(Request {
                version: IPC_VERSION,
                operation: Operation::Status,
            }) => Response::Status {
                version: IPC_VERSION,
                status: self.status(),
            },
            Ok(_) => reject(EventCode::UnsupportedVersion),
            Err(_) => reject(EventCode::InvalidRequest),
        }
    }
}

pub struct MockInventory;

fn independent_cpu(mode: Mode) -> Option<f32> {
    #[cfg(windows)]
    if mode == Mode::PassiveInventory {
        return openperipheral_windows::sensors::cpu_temperature()
            .ok()
            .map(|sample| sample.celsius);
    }
    let _ = mode;
    None
}
impl Inventory for MockInventory {
    fn enumerate(&self) -> io::Result<Vec<Entry>> {
        Ok(DEVICES
            .iter()
            .map(|device| {
                let id = device.identity;
                Entry {
                    kind: Kind::Hid,
                    id: Some(UsbId {
                        vendor: id.usb.vendor,
                        product: id.usb.product,
                    }),
                    interface: Some(id.interface),
                    collection: None,
                    usage: Some((id.usage_page, id.usage_id)),
                    revision: None,
                    description: None,
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn physical_modes_stay_closed() {
        for mode in [
            Mode::AuthorizedDiagnosticSession,
            Mode::Monitoring,
            Mode::Control,
        ] {
            assert!(matches!(
                Service::new(MockInventory, mode),
                Err(DiagnosticEvent {
                    code: EventCode::GateClosed,
                    ..
                })
            ));
        }
    }
    #[test]
    fn ipc_is_versioned_bounded_and_read_only() {
        let service = Service::new(MockInventory, Mode::Simulation).ok().unwrap();
        let status = service.dispatch(br#"{"version":1,"operation":"status"}"#);
        let value = serde_json::to_value(status).unwrap();
        assert_eq!(value["status"]["capabilities"][1]["evidence"], "synthetic");
        assert_eq!(
            value["status"]["capabilities"][1]["candidate_hid_present"],
            true
        );
        for (frame, code) in [
            (
                br#"{"version":2,"operation":"status"}"#.as_slice(),
                EventCode::UnsupportedVersion,
            ),
            (
                br#"{"version":1,"operation":"control"}"#,
                EventCode::InvalidRequest,
            ),
            (&[0; MAX_REQUEST_BYTES + 1], EventCode::InvalidRequest),
        ] {
            assert!(
                matches!(service.dispatch(frame), Response::Rejected { event, .. } if event.code == code)
            );
        }
    }
    #[test]
    fn inventory_failure_remains_explicit() {
        struct Unavailable;
        impl Inventory for Unavailable {
            fn enumerate(&self) -> io::Result<Vec<Entry>> {
                Err(io::Error::other("test"))
            }
        }
        let service = Service::new(Unavailable, Mode::PassiveInventory)
            .ok()
            .unwrap();
        let status = service.status();
        assert!(!status.inventory_available);
        assert_eq!(status.events[0].code, EventCode::InventoryUnavailable);
    }
}
