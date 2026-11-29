// SPDX-License-Identifier: GPL-3.0-only
//! Candidate response codecs. There is no hardware backend or request encoder.
use openperipheral_core::{Firmware, HidIdentity, UsbId};
use std::borrow::Cow;
use std::fmt;

pub mod link;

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
    Rgb,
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
            Capability::Rgb,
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
    /// User-supplied offline capture interpreted with unverified upstream framing.
    OfflineCaptureCandidate,
    /// Native LINK transport using the pinned upstream layout, pending physical qualification.
    NativeLinkCandidate,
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
        Layout::SyntheticUpstream
        | Layout::OfflineCaptureCandidate
        | Layout::NativeLinkCandidate => Ok(()),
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

#[derive(Clone, Copy)]
pub struct LinkReports<'a> {
    pub first: &'a [u8],
    pub continuation: Option<&'a [u8]>,
}

impl<'a> From<&'a [u8]> for LinkReports<'a> {
    fn from(first: &'a [u8]) -> Self {
        Self {
            first,
            continuation: None,
        }
    }
}

fn link_payload<'a>(
    layout: Layout,
    reports: LinkReports<'a>,
    expected: [u8; 2],
) -> Result<(u8, Cow<'a, [u8]>), Error> {
    qualified(layout)?;
    fn check_size(bytes: &[u8]) -> Result<(), Error> {
        match bytes.len() {
            512 => Ok(()),
            0..512 => Err(Error::Truncated),
            _ => Err(Error::BadLength),
        }
    }
    let bytes = reports.first;
    check_size(bytes)?;
    if bytes[3] != 0 {
        return Err(Error::Status(bytes[3]));
    }
    if bytes[4..6] != expected {
        return Err(Error::UnexpectedType);
    }
    let tail = &bytes[7..];
    let payload = if let Some(next) = reports.continuation {
        check_size(next)?;
        // Matching opaque header bytes is a conservative fixture hypothesis.
        // It provides no transaction correlation claim for an actual LINK hub.
        if next[..4] != bytes[..4] || next == bytes {
            return Err(Error::UnexpectedType);
        }
        let mut joined = Vec::with_capacity(1013);
        joined.extend_from_slice(tail);
        joined.extend_from_slice(&next[4..]);
        Cow::Owned(joined)
    } else {
        Cow::Borrowed(tail)
    };
    Ok((bytes[6], payload))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel {
    pub index: u8,
    pub device_type: u8,
    pub model: u8,
}

pub fn topology(layout: Layout, bytes: &[u8]) -> Result<Vec<Channel>, Error> {
    topology_reports(layout, bytes.into())
}

pub fn topology_reports(layout: Layout, reports: LinkReports<'_>) -> Result<Vec<Channel>, Error> {
    let (slots, payload) = link_payload(layout, reports, [0x21, 0])?;
    let mut data = payload.as_ref();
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
pub enum Sample {
    Available(Reading),
    Unavailable,
    InvalidStatus(u8),
    InvalidValue,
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
) -> Result<Vec<(Channel, Sample)>, Error> {
    telemetry_reports(layout, sensor, bytes.into(), channels)
}

pub fn telemetry_reports(
    layout: Layout,
    sensor: Sensor,
    reports: LinkReports<'_>,
    channels: &[Channel],
) -> Result<Vec<(Channel, Sample)>, Error> {
    let typ = match sensor {
        Sensor::Speed => [0x25, 0],
        Sensor::Temperature => [0x10, 0],
    };
    let (count, payload) = link_payload(layout, reports, typ)?;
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
        if index == 0 {
            continue;
        }
        let Some(channel) = mapping[index] else {
            if row[0] == 1 {
                continue;
            }
            return Err(Error::ChannelMapping);
        };
        let value = i16::from_le_bytes([row[1], row[2]]);
        let reading = match (row[0], sensor) {
            (1, _) => Sample::Unavailable,
            (0, Sensor::Speed) => match u16::try_from(value) {
                Ok(rpm) => Sample::Available(Reading::Rpm(rpm)),
                Err(_) => Sample::InvalidValue,
            },
            (0, Sensor::Temperature) => Sample::Available(Reading::CelsiusTenths(value)),
            (status, _) => Sample::InvalidStatus(status),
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
            vec![(fan, Sample::Available(Reading::Rpm(1400)))]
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
            vec![(fan, Sample::Available(Reading::CelsiusTenths(285)))]
        );
        bytes[10] = 8;
        assert_eq!(
            telemetry(LAYOUT, Sensor::Temperature, &bytes, &[fan]),
            Ok(vec![(fan, Sample::InvalidStatus(8))])
        );
        bytes[10] = 1;
        assert_eq!(
            telemetry(LAYOUT, Sensor::Temperature, &bytes, &[fan]),
            Ok(vec![(fan, Sample::Unavailable)])
        );
    }

    #[test]
    fn multipart_validates_each_raw_report_before_assembly() {
        let mut first = [0; 512];
        first[4] = 0x21;
        first[6] = 1;
        let mut next = [0; 512];
        next[0] = 1;
        let reports = |next| LinkReports {
            first: &first,
            continuation: Some(next),
        };
        assert_eq!(
            topology_reports(LAYOUT, reports(&next)),
            Err(Error::UnexpectedType)
        );
        assert_eq!(
            topology_reports(LAYOUT, reports(&next[..511])),
            Err(Error::Truncated)
        );
        let valid_next = [0; 512];
        assert_eq!(topology_reports(LAYOUT, reports(&valid_next)), Ok(vec![]));
        assert_eq!(
            topology_reports(Layout::Unqualified, reports(&valid_next)),
            Err(Error::UnknownFirmware)
        );
        assert_eq!(topology(LAYOUT, &[0; 1020]), Err(Error::BadLength));
    }
}
