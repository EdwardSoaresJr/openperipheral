// SPDX-License-Identifier: GPL-3.0-only
use crate::UsbId;
use serde::Serialize;
use std::{fs::OpenOptions, io, path::Path};

pub const DIAGNOSTIC_SCHEMA: u8 = 1;
pub const CONFIG_SCHEMA: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Usb,
    Hid,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub kind: Kind,
    pub id: Option<UsbId>,
    pub interface: Option<u8>,
    pub collection: Option<u8>,
    pub usage: Option<(u16, u16)>,
    pub revision: Option<u16>,
    pub description: Option<String>,
}

pub trait Inventory {
    fn enumerate(&self) -> io::Result<Vec<Entry>>;
}

fn hex(text: &str, digits: usize) -> Option<u16> {
    (text.len() == digits && text.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u16::from_str_radix(text, 16).ok())
        .flatten()
}

pub fn vendor_id(text: &str) -> Option<u16> {
    hex(text, 4)
}

pub fn parse(kind: Kind, ids: &[String], description: Option<String>) -> Entry {
    let mut entry = Entry {
        kind,
        id: None,
        interface: None,
        collection: None,
        usage: None,
        revision: None,
        description,
    };
    for id in ids {
        let id = id.to_ascii_uppercase();
        if kind == Kind::Hid && entry.usage.is_none() {
            entry.usage = id
                .strip_prefix("HID_DEVICE_UP:")
                .and_then(|s| s.split_once("_U:"))
                .and_then(|(p, u)| Some((hex(p, 4)?, hex(u, 4)?)));
        }
        let Some(id) = id
            .strip_prefix("USB\\")
            .or_else(|| id.strip_prefix("HID\\"))
        else {
            continue;
        };
        let mut fields = id.split('&');
        let Some(identity) = (|| {
            Some(UsbId {
                vendor: hex(fields.next()?.strip_prefix("VID_")?, 4)?,
                product: hex(fields.next()?.strip_prefix("PID_")?, 4)?,
            })
        })() else {
            continue;
        };
        if *entry.id.get_or_insert(identity) != identity {
            continue;
        }
        for field in fields {
            if entry.revision.is_none() {
                entry.revision = field.strip_prefix("REV_").and_then(|v| hex(v, 4));
            }
            if entry.interface.is_none() {
                entry.interface = field
                    .strip_prefix("MI_")
                    .and_then(|v| hex(v, 2))
                    .map(|v| v as u8);
            }
            if entry.collection.is_none() {
                entry.collection = field
                    .strip_prefix("COL")
                    .and_then(|v| hex(v, 2))
                    .map(|v| v as u8);
            }
        }
    }
    entry
}

#[derive(Serialize)]
struct Sanitized {
    kind: Kind,
    vendor_id: Option<String>,
    product_id: Option<String>,
    interface_number: Option<u8>,
    collection_number: Option<u8>,
    usage_page: Option<String>,
    usage_id: Option<String>,
    pnp_revision: Option<String>,
}

fn hex_field(value: Option<u16>) -> Option<String> {
    value.map(|v| format!("{v:04X}"))
}

#[derive(Serialize)]
pub struct Report {
    schema_version: u8,
    platform: &'static str,
    vendor_filter: Option<String>,
    devices: Vec<Sanitized>,
}

impl Report {
    pub fn new(entries: &[Entry], vendor: Option<u16>) -> Self {
        Self {
            schema_version: DIAGNOSTIC_SCHEMA,
            platform: "windows",
            vendor_filter: hex_field(vendor),
            devices: entries
                .iter()
                .filter(|e| matches_vendor(e, vendor))
                .map(|e| Sanitized {
                    kind: e.kind,
                    vendor_id: hex_field(e.id.map(|i| i.vendor)),
                    product_id: hex_field(e.id.map(|i| i.product)),
                    interface_number: e.interface,
                    collection_number: e.collection,
                    usage_page: hex_field(e.usage.map(|(p, _)| p)),
                    usage_id: hex_field(e.usage.map(|(_, u)| u)),
                    pnp_revision: hex_field(e.revision),
                })
                .collect(),
        }
    }

    pub fn export(&self, path: &Path) -> io::Result<()> {
        use io::Write;
        let data = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(&data)?;
        file.write_all(b"\n")
    }
}

pub fn matches_vendor(entry: &Entry, vendor: Option<u16>) -> bool {
    vendor.is_none_or(|v| entry.id.is_some_and(|id| id.vendor == v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Entry {
        parse(
            Kind::Hid,
            &[
                "HID\\VID_1b1c&PID_0c3f&REV_0100".into(),
                "HID\\VID_1B1C&PID_0C3F&MI_00&COL02".into(),
                "HID_DEVICE_UP:ff42_U:0001".into(),
            ],
            Some("private-serial-description".into()),
        )
    }

    #[test]
    fn matches_bootstrap_and_omits_strings() {
        let entry = sample();
        assert_eq!(entry.interface, Some(0));
        assert_eq!(entry.collection, Some(2));
        let report = serde_json::to_value(Report::new(&[entry], Some(0x1b1c))).unwrap();
        let row = &report["devices"][0];
        assert_eq!(row["pnp_revision"], "0100");
        assert_eq!(row["usage_page"], "FF42");
        assert_eq!(row.as_object().unwrap().len(), 8);
        assert!(!report.to_string().contains("private"));
        assert_eq!(
            serde_json::to_value(Report::new(&[sample()], Some(1))).unwrap()["devices"],
            serde_json::json!([])
        );
    }

    #[test]
    fn export_preserves_existing_file() {
        let path = std::env::temp_dir().join(format!(
            "openperipheral-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let report = Report::new(&[sample()], None);
        report.export(&path).unwrap();
        let original = std::fs::read(&path).unwrap();
        assert_eq!(
            report.export(&path).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(std::fs::read(&path).unwrap(), original);
        std::fs::remove_file(path).unwrap();
    }
}
