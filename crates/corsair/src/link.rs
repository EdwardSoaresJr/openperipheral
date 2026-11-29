// SPDX-License-Identifier: GPL-3.0-only
//! Offline LINK discovery, channel mapping and telemetry.
//! Model metadata and channel rules adapted from OpenLinkHubWindows (CodeCat04 and
//! contributors), itself based on OpenLinkHub (Nikola Jurkovic and contributors).

use crate::{
    Error, Layout, LinkReports, Reading, Sample, Sensor, telemetry_reports, topology_reports,
};
use std::{
    io,
    time::{Duration, Instant},
};

/// LINK read selectors and wire framing adapted from OpenLinkHubWindows
/// src/hub/transport.rs, itself ported from OpenLinkHub's lsh.go.
#[derive(Clone, Copy, Debug)]
pub enum Endpoint {
    Topology,
    Speed,
    Temperature,
}

impl Endpoint {
    fn wire(self) -> (u8, [u8; 2]) {
        match self {
            Self::Topology => (0x36, [0x21, 0]),
            Self::Speed => (0x17, [0x25, 0]),
            Self::Temperature => (0x21, [0x10, 0]),
        }
    }
}

pub struct EndpointReply {
    first: [u8; 512],
    continuation: Option<[u8; 512]>,
}

/// Pack a simulated RGB frame using the upstream 508-byte chunk format.
/// These are data packets only. Opening a color endpoint or transmitting them is outside this codec.
pub fn rgb_packets(colors: &[[u8; 3]]) -> io::Result<Vec<[u8; 513]>> {
    let bytes = colors
        .len()
        .checked_mul(3)
        .and_then(|n| n.checked_add(2))
        .and_then(|n| u16::try_from(n).ok())
        .filter(|&n| n > 2)
        .ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "invalid LINK color frame size")
        })?;
    let mut frame = Vec::with_capacity(usize::from(bytes) + 4);
    frame.extend(bytes.to_le_bytes());
    frame.extend([0, 0, 0x12, 0]);
    frame.extend(colors.iter().flatten().copied());
    Ok(frame
        .chunks(508)
        .enumerate()
        .map(|(index, chunk)| {
            let mut report = [0; 513];
            report[2] = 1;
            report[3..5].copy_from_slice(if index == 0 { &[0x06, 0] } else { &[0x07, 0] });
            report[5..5 + chunk.len()].copy_from_slice(chunk);
            report
        })
        .collect())
}

impl EndpointReply {
    pub fn reports(&self) -> LinkReports<'_> {
        LinkReports {
            first: &self.first,
            continuation: self.continuation.as_ref().map(<[u8; 512]>::as_slice),
        }
    }
}

/// Run the upstream close/open/read/read/close sequence on an injected exchange.
/// A future native caller must hold the exclusive hub handle and enforce the supplied I/O
/// deadline. A failed or ambiguous step ends the sequence without additional writes.
pub fn read_endpoint(
    endpoint: Endpoint,
    deadline: Instant,
    mut exchange: impl FnMut(&[u8; 513], Duration) -> io::Result<[u8; 512]>,
) -> io::Result<EndpointReply> {
    let (selector, kind) = endpoint.wire();
    let mut transfer = |stage: &str, command: &[u8]| {
        let annotate = |error: io::Error| {
            io::Error::new(
                error.kind(),
                format!(
                    "{endpoint:?} {stage}: {error}; endpoint state uncertain, restore iCUE after release"
                ),
            )
        };
        let budget = deadline.saturating_duration_since(Instant::now());
        if budget.is_zero() {
            return Err(annotate(io::Error::from(io::ErrorKind::TimedOut)));
        }
        let mut output = [0; 513];
        output[2] = 1;
        output[3..3 + command.len()].copy_from_slice(command);
        output[3 + command.len()] = selector;
        let reply = exchange(&output, budget).map_err(annotate)?;
        if Instant::now() >= deadline {
            return Err(annotate(io::Error::from(io::ErrorKind::TimedOut)));
        }
        if reply[3] != 0 {
            return Err(annotate(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("LINK status {}", reply[3]),
            )));
        }
        Ok(reply)
    };
    transfer("initial close", &[0x05, 0x01, 0x01])?;
    transfer("open", &[0x0d, 0x01])?;
    let first = transfer("read", &[0x08, 0x01])?;
    if first[4..6] != kind {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "{endpoint:?} read returned the wrong type; endpoint state uncertain, restore iCUE after release"
            ),
        ));
    }
    // Fixed-width sensor records declare their count in byte 6. A second read
    // is only needed if the declared records cannot fit in the first report.
    let continuation = if matches!(endpoint, Endpoint::Topology)
        || usize::from(first[6]) * 3 > first.len() - 7
    {
        let next = transfer("continuation", &[0x08, 0x01])?;
        if next[..4] != first[..4] || next == first {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "{endpoint:?} continuation did not match; endpoint state uncertain, restore iCUE after release"
                ),
            ));
        }
        Some(next)
    } else {
        None
    };
    transfer("final close", &[0x05, 0x01, 0x01])?;
    Ok(EndpointReply {
        first,
        continuation,
    })
}

#[derive(Clone, Copy, Debug)]
pub struct Device {
    pub channel: u8,
    pub port: u8,
    pub type_id: u8,
    pub model_id: u8,
    pub name: &'static str,
    pub led_count: Option<u8>,
    pub fan_rpm: Option<u16>,
    pub pump_rpm: Option<u16>,
    pub coolant_tenths_c: Option<i16>,
}

/// Join sensor slots to discovered channels. No command is issued by this decoder.
pub fn discover(
    layout: Layout,
    firmware_major: u8,
    topology: LinkReports<'_>,
    speeds: LinkReports<'_>,
    temperatures: LinkReports<'_>,
) -> Result<Vec<Device>, Error> {
    let channels = topology_reports(layout, topology)?;
    let speeds = telemetry_reports(layout, Sensor::Speed, speeds, &channels)?;
    let temperatures = telemetry_reports(layout, Sensor::Temperature, temperatures, &channels)?;
    Ok(speeds
        .into_iter()
        .zip(temperatures)
        .map(|((channel, speed), (_, temperature))| {
            let rpm = match speed {
                Sample::Available(Reading::Rpm(value)) => Some(value),
                _ => None,
            };
            let coolant = match temperature {
                Sample::Available(Reading::CelsiusTenths(value)) => Some(value),
                _ => None,
            };
            let (name, led_count, fan_rpm, pump_rpm, coolant_tenths_c) =
                match (channel.device_type, channel.model) {
                    (3, 0) => ("iCUE LINK RX RGB MAX", Some(8), rpm, None, None),
                    (15, 0) => ("iCUE LINK RX RGB", Some(8), rpm, None, None),
                    (17, model @ 0..=5) => {
                        let name = match model {
                            0 | 4 => "iCUE LINK TITAN 240",
                            1 => "iCUE LINK TITAN 280",
                            2 | 5 => "iCUE LINK TITAN 360",
                            _ => "iCUE LINK TITAN 420",
                        };
                        (name, Some(20), None, rpm, coolant)
                    }
                    _ => ("Unknown LINK device", None, None, None, None),
                };
            Device {
                channel: channel.index,
                port: if channel.index >= 13 || (firmware_major < 2 && channel.index >= 7) {
                    2
                } else {
                    1
                },
                type_id: channel.device_type,
                model_id: channel.model,
                name,
                led_count,
                fan_rpm,
                pump_rpm,
                coolant_tenths_c,
            }
        })
        .collect())
}

/// Synthetic reports exercise the same slot and telemetry decoders as offline captures.
pub fn demo() -> Result<Vec<Device>, Error> {
    let mut topology = [0; 512];
    topology[4..7].copy_from_slice(&[0x21, 0, 13]);
    let channels = [(1u8, 15, 820u16), (2, 15, 850), (13, 17, 2270)];
    let mut offset = 7;
    for slot in 1..=13 {
        if let Some(&(_, type_id, _)) = channels.iter().find(|&&(index, _, _)| index == slot) {
            topology[offset + 2] = type_id;
            topology[offset + 7] = 1;
            topology[offset + 8] = slot;
            offset += 1;
        }
        offset += 8;
    }
    let mut speeds = [0; 512];
    let mut temperatures = [0; 512];
    speeds[4..7].copy_from_slice(&[0x25, 0, 14]);
    temperatures[4..7].copy_from_slice(&[0x10, 0, 14]);
    for offset in (7..49).step_by(3) {
        speeds[offset] = 1;
        temperatures[offset] = 1;
    }
    for (slot, _, rpm) in channels {
        let offset = 7 + usize::from(slot) * 3;
        speeds[offset] = 0;
        speeds[offset + 1..offset + 3].copy_from_slice(&rpm.to_le_bytes());
    }
    temperatures[46] = 0;
    temperatures[47..49].copy_from_slice(&291i16.to_le_bytes());
    discover(
        Layout::SyntheticUpstream,
        2,
        topology.as_slice().into(),
        speeds.as_slice().into(),
        temperatures.as_slice().into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_framing_keeps_chunk_continuations_offline() {
        let colors = [[3, 5, 7]; 200];
        let reports = rgb_packets(&colors).unwrap();
        assert_eq!(reports.len(), 2);
        assert_eq!(&reports[0][..11], &[0, 0, 1, 6, 0, 0x5a, 2, 0, 0, 0x12, 0]);
        assert_eq!(&reports[1][..5], &[0, 0, 1, 7, 0]);
        assert_eq!(&reports[1][5..8], &[5, 7, 3]);
        assert!(rgb_packets(&[]).is_err());
    }

    #[test]
    fn upstream_endpoint_sequence_is_bounded_and_stops_on_io_failure() {
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut commands = Vec::new();
        let result = read_endpoint(Endpoint::Speed, deadline, |packet, budget| {
            assert!(budget <= Duration::from_secs(2));
            assert_eq!(&packet[..3], &[0, 0, 1]);
            commands.push(packet[3..7].to_vec());
            let mut reply = [0; 512];
            if commands.len() == 3 {
                reply[4..6].copy_from_slice(&[0x25, 0]);
                reply[6] = 15;
            }
            Ok(reply)
        })
        .unwrap();
        assert_eq!(result.reports().first[4], 0x25);
        assert!(result.reports().continuation.is_none());
        assert_eq!(
            commands,
            [
                [5, 1, 1, 0x17],
                [0x0d, 1, 0x17, 0],
                [8, 1, 0x17, 0],
                [5, 1, 1, 0x17]
            ]
        );
        let mut calls = 0;
        assert!(
            read_endpoint(Endpoint::Topology, deadline, |_, _| {
                calls += 1;
                Err(io::Error::from(io::ErrorKind::TimedOut))
            })
            .is_err()
        );
        assert_eq!(calls, 1);
    }

    #[test]
    fn incomplete_endpoint_reports_stage_and_issues_no_recovery_command() {
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut calls = 0;
        let error = read_endpoint(Endpoint::Temperature, deadline, |_, _| {
            calls += 1;
            if calls == 4 {
                return Err(io::Error::from(io::ErrorKind::TimedOut));
            }
            let mut reply = [0; 512];
            if calls == 3 {
                reply[4..6].copy_from_slice(&[0x10, 0]);
                reply[6] = 255;
            }
            Ok(reply)
        })
        .err()
        .expect("continuation should fail");
        assert_eq!(calls, 4);
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(error.to_string().contains("Temperature continuation"));
        assert!(error.to_string().contains("endpoint state uncertain"));
    }

    #[test]
    fn demo_maps_fans_pump_temperature_and_lighting_to_channels() {
        let devices = demo().unwrap();
        assert_eq!(devices.len(), 3);
        assert_eq!((devices[0].channel, devices[0].port), (1, 1));
        assert_eq!(devices[0].fan_rpm, Some(820));
        assert_eq!(devices[1].fan_rpm, Some(850));
        assert_eq!(devices[1].led_count, Some(8));
        assert_eq!(devices[1].coolant_tenths_c, None);
        assert_eq!(devices[2].fan_rpm, None);
        assert_eq!((devices[2].channel, devices[2].port), (13, 2));
        assert_eq!(devices[2].pump_rpm, Some(2270));
        assert_eq!(devices[2].coolant_tenths_c, Some(291));
        assert_eq!(devices[2].led_count, Some(20));
    }
}
