// SPDX-License-Identifier: GPL-3.0-only
//! Candidate response codecs. There is no hardware backend or request encoder.
use openperipheral_core::{Firmware, HidIdentity, UsbId};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Link,
    DarkCoreWired,
}

#[derive(Debug)]
pub struct DeviceDefinition {
    pub name: &'static str,
    pub identity: HidIdentity,
    pub family: Family,
    pub candidates: &'static [Capability],
}

#[derive(Debug)]
pub enum Capability {
    Firmware,
    Topology,
    Rpm,
    Temperature,
}

pub const DEVICES: &[DeviceDefinition] = &[
    DeviceDefinition {
        name: "iCUE LINK System Hub",
        identity: HidIdentity {
            usb: UsbId {
                vendor: 0x1b1c,
                product: 0x0c3f,
            },
            interface: 0,
            usage_page: 0xff42,
            usage_id: 1,
        },
        family: Family::Link,
        candidates: &[
            Capability::Firmware,
            Capability::Topology,
            Capability::Rpm,
            Capability::Temperature,
        ],
    },
    DeviceDefinition {
        name: "DARK CORE RGB PRO wired",
        identity: HidIdentity {
            usb: UsbId {
                vendor: 0x1b1c,
                product: 0x1b80,
            },
            interface: 1,
            usage_page: 0xff42,
            usage_id: 1,
        },
        family: Family::DarkCoreWired,
        candidates: &[Capability::Firmware],
    },
];

#[derive(Clone, Copy, Debug)]
pub enum Layout {
    /// Explicitly unqualified firmware or a report of unknown provenance.
    Unqualified,
    /// Offline fixture layout only. Never selected from an observed firmware or PnP revision.
    SyntheticUpstream,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    UnknownFirmware,
    Truncated,
    BadLength,
    UnexpectedType,
    Status(u8),
    ChannelMapping,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for Error {}

fn qualified(layout: Layout) -> Result<(), Error> {
    match layout {
        Layout::Unqualified => Err(Error::UnknownFirmware),
        Layout::SyntheticUpstream => Ok(()),
    }
}

pub fn firmware(layout: Layout, family: Family, bytes: &[u8]) -> Result<Firmware, Error> {
    qualified(layout)?;
    let (length, offset) = match family {
        Family::Link => (512, 4),
        Family::DarkCoreWired => (64, 3),
    };
    if bytes.len() < length {
        return Err(Error::Truncated);
    }
    if bytes.len() != length {
        return Err(Error::BadLength);
    }
    // LINK status is interpreted separately. The equivalent mouse header semantics are unresolved.
    if family == Family::Link && bytes[3] != 0 {
        return Err(Error::Status(bytes[3]));
    }
    Ok(Firmware {
        major: bytes[offset],
        minor: bytes[offset + 1],
        build: u16::from_le_bytes([bytes[offset + 2], bytes[offset + 3]]),
    })
}

fn link_payload(layout: Layout, bytes: &[u8], expected: [u8; 2]) -> Result<(u8, &[u8]), Error> {
    qualified(layout)?;
    // One upstream buffer, or one bounded continuation with its four-byte header removed.
    match bytes.len() {
        512 | 1020 => {}
        0..512 => return Err(Error::Truncated),
        _ => return Err(Error::BadLength),
    }
    if bytes[3] != 0 {
        return Err(Error::Status(bytes[3]));
    }
    if bytes[4..6] != expected {
        return Err(Error::UnexpectedType);
    }
    Ok((bytes[6], &bytes[7..]))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel {
    pub index: u8,
    pub device_type: u8,
    pub model: u8,
}

pub fn topology(layout: Layout, bytes: &[u8]) -> Result<Vec<Channel>, Error> {
    let (slots, mut data) = link_payload(layout, bytes, [0x21, 0])?;
    let mut channels = Vec::new();
    for index in 1..=slots {
        let header = data.get(..8).ok_or(Error::Truncated)?;
        let id_length = usize::from(header[7]);
        if id_length != 0 {
            channels.push(Channel {
                index,
                device_type: header[2],
                model: header[3],
            });
        }
        data = data.get(8 + id_length..).ok_or(Error::Truncated)?;
    }
    Ok(channels)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    Rpm(u16),
    CelsiusTenths(i16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sensor {
    Speed,
    Temperature,
}

pub fn telemetry(
    layout: Layout,
    sensor: Sensor,
    bytes: &[u8],
    channels: &[Channel],
) -> Result<Vec<(Channel, Reading)>, Error> {
    let typ = match sensor {
        Sensor::Speed => [0x25, 0],
        Sensor::Temperature => [0x10, 0],
    };
    let (count, payload) = link_payload(layout, bytes, typ)?;
    let data = payload
        .get(..usize::from(count) * 3)
        .ok_or(Error::Truncated)?;
    if count == 0 || (sensor == Sensor::Speed && data[0] != 1) {
        return Err(Error::ChannelMapping);
    }
    let mut mapping = [None; 256];
    for &channel in channels {
        let slot = &mut mapping[usize::from(channel.index)];
        if channel.index == 0 || channel.index >= count || slot.replace(channel).is_some() {
            return Err(Error::ChannelMapping);
        }
    }
    let mut readings = Vec::new();
    for (index, row) in data.as_chunks::<3>().0.iter().enumerate() {
        if row[0] > 1 {
            return Err(Error::Status(row[0]));
        }
        if index == 0 || row[0] == 1 {
            continue;
        }
        let channel = mapping[index].ok_or(Error::ChannelMapping)?;
        let value = i16::from_le_bytes([row[1], row[2]]);
        let reading = match sensor {
            Sensor::Speed => Reading::Rpm(u16::try_from(value).map_err(|_| Error::ChannelMapping)?),
            Sensor::Temperature => Reading::CelsiusTenths(value),
        };
        readings.push((channel, reading));
    }
    Ok(readings)
}

#[cfg(test)]
mod tests {
    use super::*;
    const LAYOUT: Layout = Layout::SyntheticUpstream;
    #[test]
    fn synthetic_firmware_and_unknown_layout() {
        for (family, size, offset) in [(Family::Link, 512, 4), (Family::DarkCoreWired, 64, 3)] {
            let mut bytes = vec![0; size];
            bytes[offset..offset + 4].copy_from_slice(&[2, 3, 0xab, 0x01]);
            assert_eq!(
                firmware(LAYOUT, family, &bytes).unwrap().to_string(),
                "2.3.427"
            );
            assert_eq!(
                firmware(Layout::Unqualified, family, &bytes),
                Err(Error::UnknownFirmware)
            );
            assert_eq!(
                firmware(LAYOUT, family, &bytes[..size - 1]),
                Err(Error::Truncated)
            );
        }
    }
    #[test]
    fn synthetic_topology_ignores_private_ids_and_checks_bounds() {
        let mut bytes = [0; 512];
        bytes[4] = 0x21;
        bytes[6] = 1;
        bytes[9] = 3;
        bytes[10] = 4;
        bytes[14] = 1;
        bytes[15] = b'X';
        assert_eq!(
            topology(LAYOUT, &bytes).unwrap(),
            vec![Channel {
                index: 1,
                device_type: 3,
                model: 4
            }]
        );
        bytes[6] = 255;
        assert_eq!(topology(LAYOUT, &bytes), Err(Error::Truncated));
    }
    #[test]
    fn synthetic_telemetry_requires_typed_response_and_unique_channels() {
        let mut bytes = [0; 512];
        bytes[4] = 0x25;
        bytes[6] = 2;
        bytes[7] = 1;
        bytes[11..13].copy_from_slice(&1400_i16.to_le_bytes());
        let fan = Channel {
            index: 1,
            device_type: 3,
            model: 4,
        };
        assert_eq!(
            telemetry(LAYOUT, Sensor::Speed, &bytes, &[fan]).unwrap(),
            vec![(fan, Reading::Rpm(1400))]
        );
        assert_eq!(
            telemetry(LAYOUT, Sensor::Speed, &bytes, &[fan, fan]),
            Err(Error::ChannelMapping)
        );
        assert_eq!(
            telemetry(LAYOUT, Sensor::Speed, &bytes, &[]),
            Err(Error::ChannelMapping)
        );
        assert_eq!(
            telemetry(LAYOUT, Sensor::Temperature, &bytes, &[fan]),
            Err(Error::UnexpectedType)
        );
        bytes[4] = 0x10;
        bytes[11..13].copy_from_slice(&285_i16.to_le_bytes());
        assert_eq!(
            telemetry(LAYOUT, Sensor::Temperature, &bytes, &[fan]).unwrap(),
            vec![(fan, Reading::CelsiusTenths(285))]
        );
        bytes[10] = 8;
        assert_eq!(
            telemetry(LAYOUT, Sensor::Temperature, &bytes, &[fan]),
            Err(Error::Status(8))
        );
    }
}
