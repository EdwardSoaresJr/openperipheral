// SPDX-License-Identifier: GPL-3.0-only
//! Offline LINK discovery, channel mapping and telemetry.
//! Model metadata and channel rules adapted from OpenLinkHubWindows (CodeCat04 and
//! contributors), itself based on OpenLinkHub (Nikola Jurkovic and contributors).

use crate::{
    Error, Layout, LinkReports, Reading, Sample, Sensor, telemetry_reports, topology_reports,
};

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
