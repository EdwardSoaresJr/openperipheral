// SPDX-License-Identifier: GPL-3.0-only
use openperipheral_core::{
    inventory::{Inventory, Report, matches_vendor, vendor_id},
    transport::{Limits, Reply, Session, Simulated},
};
use openperipheral_corsair::{
    Channel, DEVICES, Family, Layout, LinkReports, Sensor, firmware, link, telemetry,
};
use openperipheral_windows::WindowsInventory;
use std::{error::Error, io, path::PathBuf, sync::atomic::AtomicBool, time::Duration};

#[cfg(windows)]
mod bench;
#[cfg(windows)]
mod fallback;
#[cfg(all(windows, feature = "link-diagnostic"))]
mod link_diagnostic;

const USAGE: &str = "openperipheral --version | devices list [--vendor HEX] [--json] | devices export PATH [--vendor HEX] | doctor | protocols list | sensors cpu | link decode MAJOR TOPOLOGY SPEED TEMPERATURE | link fallback check [sensor.csv] | simulate | bench [guide|descriptor|descriptor-primary|prepare|recover|firmware]";

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

fn main() {
    if let Err(error) = run(std::env::args_os().skip(1).collect()) {
        eprintln!("openperipheral: {error}");
        std::process::exit(1);
    }
}

fn run(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let words: Vec<_> = args.iter().map(|arg| arg.to_str().unwrap_or("")).collect();
    match words.as_slice() {
        [] | ["--help"] | ["-h"] => println!("{USAGE}"),
        #[cfg(windows)]
        ["bench"] => bench::run("guide")?,
        #[cfg(windows)]
        ["bench", action] => bench::run(action)?,
        ["--version"] => println!("openperipheral {}", env!("CARGO_PKG_VERSION")),
        ["devices", "list", rest @ ..] => devices(rest, None)?,
        ["devices", "export", _, rest @ ..] => devices(rest, Some(PathBuf::from(&args[2])))?,
        ["doctor"] => doctor()?,
        #[cfg(windows)]
        ["sensors", "cpu"] => {
            let sample = openperipheral_windows::sensors::cpu_temperature()?;
            println!(
                "{}",
                serde_json::json!({
                    "source": "OpenLinkHub Sensors",
                    "celsius": sample.celsius,
                    "sample_tick_ms": sample.sample_tick_ms,
                    "age_ms": sample.age_ms
                })
            );
        }
        #[cfg(windows)]
        ["link", "fallback", ..] => fallback::run(&args[2..])?,
        #[cfg(windows)]
        ["link", "descriptor"] => {
            let caps = openperipheral_windows::link::inspect_link()?;
            println!(
                "{}",
                serde_json::json!({
                    "device": "1B1C:0C3F interface 0 FF42:0001",
                    "input_bytes": caps.input_bytes, "output_bytes": caps.output_bytes,
                    "feature_bytes": caps.feature_bytes, "input_ids": caps.input_report_ids,
                    "output_ids": caps.output_report_ids, "reports_transmitted": false
                })
            );
        }
        #[cfg(all(windows, feature = "link-diagnostic"))]
        ["link", "diagnostic-approved"] => link_diagnostic::run()?,
        ["link", "decode", major, _, _, _] => decode_link(major.parse()?, &args[3..])?,
        ["protocols", "list"] => {
            for entry in DEVICES {
                println!(
                    "{} {:04X}:{:04X} interface {} {:04X}:{:04X}: {:?}, {:?} (candidate, offline fixtures only)",
                    entry.name,
                    entry.identity.usb.vendor,
                    entry.identity.usb.product,
                    entry.identity.interface,
                    entry.identity.usage_page,
                    entry.identity.usage_id,
                    entry.family,
                    entry.candidates
                );
            }
        }
        ["simulate"] => simulate()?,
        _ => return Err(invalid(USAGE).into()),
    }
    Ok(())
}

fn decode_link(major: u8, paths: &[std::ffi::OsString]) -> Result<(), Box<dyn Error>> {
    use io::Read;
    let reports = paths
        .iter()
        .map(|path| {
            let mut bytes = Vec::new();
            std::fs::File::open(path)?
                .take(1025)
                .read_to_end(&mut bytes)?;
            if !matches!(bytes.len(), 512 | 1024) {
                return Err(invalid(
                    "expected one or two normalized 512-byte reports per file",
                ));
            }
            Ok(bytes)
        })
        .collect::<io::Result<Vec<_>>>()?;
    let frame = |index: usize| LinkReports {
        first: &reports[index][..512],
        continuation: reports[index].get(512..).filter(|tail| !tail.is_empty()),
    };
    let devices = link::discover(
        Layout::OfflineCaptureCandidate,
        major,
        frame(0),
        frame(1),
        frame(2),
    )?;
    let devices: Vec<_> = devices.into_iter().map(|device| serde_json::json!({
        "channel": device.channel, "port": device.port, "device_type": device.type_id,
        "model_id": device.model_id, "name": device.name, "led_count": device.led_count,
        "fan_rpm": device.fan_rpm, "pump_rpm": device.pump_rpm, "coolant_tenths_c": device.coolant_tenths_c,
    })).collect();
    println!(
        "{}",
        serde_json::json!({
            "data_origin": "user_supplied_offline_reports", "qualification": "upstream_candidate",
            "live": false, "firmware_major": major, "devices": devices
        })
    );
    Ok(())
}

fn devices(mut options: &[&str], export: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    let mut vendor = None;
    let mut json = false;
    while !options.is_empty() {
        match options {
            ["--vendor", value, rest @ ..] if vendor.is_none() => {
                vendor = Some(
                    vendor_id(value)
                        .ok_or_else(|| invalid("vendor must be four hexadecimal digits"))?,
                );
                options = rest;
            }
            ["--json", rest @ ..] if !json && export.is_none() => {
                json = true;
                options = rest;
            }
            _ => return Err(invalid(USAGE).into()),
        }
    }
    let entries = WindowsInventory.enumerate()?;
    let report = Report::new(&entries, vendor);
    if let Some(path) = export {
        report.export(&path)?;
        println!("Wrote sanitized diagnostic report");
    } else if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        for entry in entries.iter().filter(|e| matches_vendor(e, vendor)) {
            let identity = entry.id.map_or_else(
                || "----:----".to_owned(),
                |id| format!("{:04X}:{:04X}", id.vendor, id.product),
            );
            let usage = entry.usage.map_or_else(
                || "----:----".to_owned(),
                |(page, id)| format!("{page:04X}:{id:04X}"),
            );
            let revision = entry
                .revision
                .map_or_else(|| "----".to_owned(), |v| format!("{v:04X}"));
            println!(
                "{:?} {identity} interface {:?} collection {:?} usage {usage} PnP rev {revision} {}",
                entry.kind,
                entry.interface,
                entry.collection,
                entry.description.as_deref().unwrap_or("")
            );
        }
    }
    Ok(())
}

fn doctor() -> Result<(), Box<dyn Error>> {
    println!(
        "Platform: {} / {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let entries = WindowsInventory.enumerate()?;
    println!(
        "Passive Windows inventory available ({} entries)",
        entries.len()
    );
    for device in DEVICES {
        let identity = device.identity;
        let found = entries.iter().any(|entry| {
            entry.id == Some(identity.usb)
                && entry.interface == Some(identity.interface)
                && entry.usage == Some((identity.usage_page, identity.usage_id))
        });
        println!(
            "{}: {}",
            device.name,
            if found {
                "candidate HID interface present"
            } else {
                "candidate HID interface absent"
            }
        );
    }
    match openperipheral_windows::potential_conflicts() {
        Ok(processes) if processes.is_empty() => {
            println!("No known controller process observed; access ownership unverified")
        }
        Ok(processes) => println!("Potential controller conflicts: {}", processes.join(", ")),
        Err(e) => println!("Controller process check unavailable: {e}"),
    }
    println!(
        "Active protocol transport unavailable in this build. Rust is needed only to build from source."
    );
    Ok(())
}

fn simulate() -> Result<(), Box<dyn Error>> {
    let mut bytes = vec![0; 64];
    bytes[3..7].copy_from_slice(&[2, 3, 0xab, 0x01]);
    let sensor_report = |report_type, value: i16| {
        let mut report = vec![0; 512];
        report[4] = report_type;
        report[6] = 2;
        report[7] = 1;
        report[11..13].copy_from_slice(&value.to_le_bytes());
        report
    };
    let events = [bytes, sensor_report(0x25, 1400), sensor_report(0x10, 285)]
        .into_iter()
        .enumerate()
        .map(|(i, bytes)| {
            Ok((
                Reply {
                    simulation_transaction: i as u64 + 1,
                    part: 0,
                    final_part: true,
                    age: Duration::ZERO,
                    bytes,
                },
                Duration::ZERO,
            ))
        });
    let mut session = Session::new(Simulated::new(events));
    let limits = Limits {
        timeout: Duration::from_millis(100),
        max_age: Duration::from_millis(100),
        max_parts: 1,
        max_bytes: 512,
    };
    let cancel = AtomicBool::new(false);
    let layout = Layout::SyntheticUpstream;
    let bytes = session.transact(limits, &cancel)?;
    println!(
        "SIMULATED DARK CORE firmware {}",
        firmware(layout, Family::DarkCoreWired, &bytes)?
    );
    let fixture_channel = Channel {
        index: 1,
        device_type: 0,
        model: 0,
    };
    for sensor in [Sensor::Speed, Sensor::Temperature] {
        let bytes = session.transact(limits, &cancel)?;
        for (channel, reading) in telemetry(layout, sensor, &bytes, &[fixture_channel])? {
            println!("SIMULATED LINK channel {}: {reading:?}", channel.index);
        }
    }
    Ok(())
}
