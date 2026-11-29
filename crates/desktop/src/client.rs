// SPDX-License-Identifier: GPL-3.0-only
use serde::{Deserialize, Serialize};
use std::{
    fs::OpenOptions,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

const MAX_FRAME: usize = 256 * 1024;

#[derive(Debug, Deserialize)]
pub struct Snapshot {
    pub mode: String,
    pub inventory_available: bool,
    pub inventory_count: usize,
    pub capabilities: Vec<Capability>,
    pub events: Vec<Event>,
    pub hardware_session: String,
    pub transmission: String,
    pub inventory: Option<Inventory>,
    pub simulated_components: Vec<Component>,
    #[serde(default)]
    pub link_devices: Vec<LinkDevice>,
    #[serde(default)]
    pub independent_cpu_celsius: Option<f32>,
    #[serde(default)]
    pub physical_link: Option<PhysicalLink>,
}

#[derive(Debug, Deserialize)]
pub struct PhysicalLink {
    pub collected_unix_s: u64,
    pub firmware: String,
    pub devices: Vec<LinkDevice>,
}

#[derive(Debug, Deserialize)]
pub struct LinkDevice {
    pub channel: u8,
    pub port: u8,
    pub device_type: u8,
    pub model_id: u8,
    pub name: String,
    pub led_count: Option<u8>,
    pub fan_rpm: Option<u16>,
    pub pump_rpm: Option<u16>,
    pub coolant_tenths_c: Option<i16>,
}
#[derive(Debug, Deserialize)]
pub struct Capability {
    pub family: String,
    pub candidate_hid_present: bool,
    pub evidence: String,
    pub qualification: String,
}
#[derive(Debug, Deserialize)]
pub struct Event {
    pub code: String,
    pub mode: String,
}

#[derive(Debug, Deserialize)]
pub struct Component {
    pub model: String,
    pub details: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Inventory {
    schema_version: u8,
    platform: String,
    vendor_filter: Option<String>,
    pub devices: Vec<Row>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub kind: String,
    pub vendor_id: Option<String>,
    pub product_id: Option<String>,
    pub interface_number: Option<u8>,
    pub collection_number: Option<u8>,
    pub usage_page: Option<String>,
    pub usage_id: Option<String>,
    pub pnp_revision: Option<String>,
}

#[derive(Debug)]
pub enum Error {
    Startup,
    Disconnected,
    Timeout,
    Version,
    Invalid,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Startup => "Could not start the companion service",
            Self::Disconnected => "Companion service disconnected",
            Self::Timeout => "Companion service response timed out",
            Self::Version => "The companion service uses an unsupported IPC version",
            Self::Invalid => "The companion service returned an invalid status",
        })
    }
}
impl std::error::Error for Error {}

fn hex(value: &Option<String>) -> bool {
    value
        .as_ref()
        .is_none_or(|v| v.len() == 4 && v.bytes().all(|c| c.is_ascii_hexdigit()))
}

fn decode(bytes: &[u8], simulation: bool) -> Result<Snapshot, Error> {
    let response: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
    match response["version"].as_u64() {
        Some(1) => {}
        Some(_) => return Err(Error::Version),
        None => return Err(Error::Invalid),
    }
    if response["result"] != "status" {
        return Err(Error::Invalid);
    }
    let value: Snapshot =
        serde_json::from_value(response["status"].clone()).map_err(|_| Error::Invalid)?;
    if value.mode
        != if simulation {
            "simulation"
        } else {
            "passive_inventory"
        }
        || value.inventory_available != value.inventory.is_some()
        || (!simulation
            && (!value.simulated_components.is_empty() || !value.link_devices.is_empty()))
        || (simulation
            && (value.independent_cpu_celsius.is_some() || value.physical_link.is_some()))
        || value
            .independent_cpu_celsius
            .is_some_and(|value| !(0.0..=110.0).contains(&value))
    {
        return Err(Error::Invalid);
    }
    if let Some(inventory) = &value.inventory
        && (inventory.schema_version != 1
            || inventory.platform != "windows"
            || inventory.vendor_filter.is_some()
            || inventory.devices.len() != value.inventory_count
            || inventory.devices.iter().any(|r| {
                !matches!(r.kind.as_str(), "usb" | "hid")
                    || !hex(&r.vendor_id)
                    || !hex(&r.product_id)
                    || !hex(&r.usage_page)
                    || !hex(&r.usage_id)
                    || !hex(&r.pnp_revision)
            }))
    {
        return Err(Error::Invalid);
    }
    Ok(value)
}

pub fn export(snapshot: &Snapshot, path: &Path) -> io::Result<()> {
    let inventory = snapshot
        .inventory
        .as_ref()
        .ok_or_else(|| io::Error::other("Inventory unavailable"))?;
    let payload = serde_json::json!({
        "schema_version": 1,
        "data_origin": if snapshot.mode == "simulation" { "simulation" } else { "passive_inventory" },
        "inventory": inventory,
    });
    let data = serde_json::to_vec_pretty(&payload).map_err(io::Error::other)?;
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(&data)?;
    file.write_all(b"\n")
}

pub struct Managed {
    child: Child,
    input: Option<ChildStdin>,
    replies: Receiver<Result<Vec<u8>, Error>>,
    pub simulation: bool,
}

pub fn service_path() -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name("openperipheral-service.exe"))
}

impl Managed {
    pub fn start(path: &Path, simulation: bool) -> Result<Self, Error> {
        let mut command = Command::new(path);
        if simulation {
            command.arg("--simulate");
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Error::Startup)?;
        let input = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let (send, replies) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut frame = Vec::new();
                match (&mut reader)
                    .take((MAX_FRAME + 1) as u64)
                    .read_until(b'\n', &mut frame)
                {
                    Ok(0) | Err(_) => {
                        let _ = send.send(Err(Error::Disconnected));
                        break;
                    }
                    Ok(n) if n > MAX_FRAME || frame.last() != Some(&b'\n') => {
                        let _ = send.send(Err(Error::Invalid));
                        break;
                    }
                    Ok(_) => {
                        if send.send(Ok(frame)).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        Ok(Self {
            child,
            input: Some(input),
            replies,
            simulation,
        })
    }

    pub fn snapshot(&mut self) -> Result<Snapshot, Error> {
        let input = self.input.as_mut().ok_or(Error::Disconnected)?;
        input
            .write_all(b"{\"version\":1,\"operation\":\"status\"}\n")
            .and_then(|()| input.flush())
            .map_err(|_| Error::Disconnected)?;
        let bytes = self
            .replies
            .recv_timeout(Duration::from_secs(3))
            .map_err(|e| match e {
                mpsc::RecvTimeoutError::Timeout => Error::Timeout,
                mpsc::RecvTimeoutError::Disconnected => Error::Disconnected,
            })??;
        decode(&bytes, self.simulation)
    }

    pub fn exited(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    pub fn terminate_for_smoke_test(&mut self) -> io::Result<()> {
        self.child.kill()?;
        self.child.wait().map(|_| ())
    }
}

impl Drop for Managed {
    fn drop(&mut self) {
        self.input.take();
        let end = Instant::now() + Duration::from_millis(250);
        while Instant::now() < end {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(_) => break,
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_version_malformed_and_wrong_mode() {
        assert!(matches!(
            decode(br#"{"version":2}"#, false),
            Err(Error::Version)
        ));
        assert!(matches!(decode(b"bad", false), Err(Error::Invalid)));
        assert!(matches!(
            decode(br#"{"version":1,"result":"status","status":{}}"#, true),
            Err(Error::Invalid)
        ));
    }
}
