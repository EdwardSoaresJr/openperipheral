// SPDX-License-Identifier: GPL-3.0-only
use openperipheral_core::{
    UsbId,
    inventory::{Entry, Inventory, Kind},
};
use openperipheral_corsair::DEVICES;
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
}

#[derive(Debug, Serialize)]
pub struct Status {
    mode: Mode,
    inventory_available: bool,
    inventory_count: usize,
    capabilities: Vec<CapabilityStatus>,
    events: Vec<DiagnosticEvent>,
}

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
                CapabilityStatus {
                    family: device.name,
                    candidate_hid_present: entries.iter().any(|entry| {
                        entry.kind == Kind::Hid
                            && entry.id == Some(id.usb)
                            && entry.interface == Some(id.interface)
                            && entry.usage == Some((id.usage_page, id.usage_id))
                    }),
                    evidence,
                }
            })
            .collect();
        Status {
            mode,
            inventory_available: result.is_ok(),
            inventory_count: entries.len(),
            capabilities,
            events,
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
impl Inventory for MockInventory {
    fn enumerate(&self) -> io::Result<Vec<Entry>> {
        Ok(vec![Entry {
            kind: Kind::Hid,
            id: Some(UsbId {
                vendor: 0x1b1c,
                product: 0x1b80,
            }),
            interface: Some(1),
            collection: None,
            usage: Some((0xff42, 1)),
            revision: None,
            description: None,
        }])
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
