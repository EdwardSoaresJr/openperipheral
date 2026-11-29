// SPDX-License-Identifier: GPL-3.0-only
use crate::bench::cancellation::ConsoleGuard;
use openperipheral_corsair::{
    Family, Layout, firmware,
    link::{self, Endpoint},
};
use serde_json::json;
use std::{
    error::Error,
    fs,
    io::{self, IsTerminal},
    path::PathBuf,
    sync::atomic::AtomicBool,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub fn run() -> Result<(), Box<dyn Error>> {
    let console = ConsoleGuard::install()?;
    run_monitored(console.signal(), "telemetry-approved", || Ok(()))
}

pub fn run_monitored(
    cancel: &AtomicBool,
    scope: &str,
    mut monitor: impl FnMut() -> io::Result<()>,
) -> Result<(), Box<dyn Error>> {
    if std::env::var_os("GITHUB_ACTIONS").is_some() || !io::stdin().is_terminal() {
        return Err(io::Error::other(
            "Physical LINK diagnostic requires an authorized native console",
        )
        .into());
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    let layout = Layout::NativeLinkCandidate;
    let firmware_only = scope == "firmware-approved";
    let mode_probe = scope == "mode-probe-approved";
    let mode_telemetry = scope == "mode-telemetry-approved";
    let (version, devices) = openperipheral_windows::link::with_link_collection(|collection| {
        let mut request = [0; 513];
        request[..5].copy_from_slice(&[0, 0, 1, 2, 0x13]);
        let mut exchange = |packet: &[u8; 513], budget: Duration| {
            monitor()?;
            collection.exchange(
                packet,
                budget.min(deadline.saturating_duration_since(Instant::now())),
                cancel,
            )
        };
        let reply = exchange(&request, deadline.saturating_duration_since(Instant::now()))
            .map_err(|error| {
                io::Error::new(error.kind(), format!("LINK firmware query: {error}"))
            })?;
        let version = firmware(layout, Family::Link, &reply)
            .map_err(|error| io::Error::other(format!("LINK firmware reply: {error}")))?;
        println!("LINK firmware candidate: {version}");
        if firmware_only {
            return Ok((version, None));
        }
        if (version.major, version.minor, version.build) != (4, 1, 656) {
            return Err(io::Error::other(
                "LINK firmware differs from the approved 4.1.656 baseline",
            ));
        }
        if mode_probe || mode_telemetry {
            monitor()?;
            let mut enter = [0; 513];
            enter[..7].copy_from_slice(&[0, 0, 1, 1, 3, 0, 2]);
            let devices = with_mode_cleanup(
                || {
                    let reply = collection
                        .exchange(
                            &enter,
                            deadline.saturating_duration_since(Instant::now()),
                            cancel,
                        )
                        .map_err(|error| {
                            io::Error::other(format!("LINK software-mode request: {error}"))
                        })?;
                    if reply[3] != 0 {
                        return Err(io::Error::other(format!(
                            "LINK software-mode candidate status {}",
                            reply[3]
                        )));
                    }
                    let mut exchange = |packet: &[u8; 513], budget: Duration| {
                        monitor()?;
                        collection.exchange(
                            packet,
                            budget.min(deadline.saturating_duration_since(Instant::now())),
                            cancel,
                        )
                    };
                    let reports = link::read_endpoint(Endpoint::Topology, deadline, &mut exchange)?;
                    let channels =
                        openperipheral_corsair::topology_reports(layout, reports.reports())
                            .map_err(io::Error::other)?;
                    if mode_telemetry {
                        let identity: Vec<_> = channels
                            .iter()
                            .map(|c| (c.index, c.device_type, c.model))
                            .collect();
                        if identity != [(1, 17, 4), (13, 15, 0), (14, 15, 0)] {
                            return Err(io::Error::other(
                                "LINK topology differs from the approved channels",
                            ));
                        }
                        let speed = link::read_endpoint(Endpoint::Speed, deadline, &mut exchange)?;
                        let temperature =
                            link::read_endpoint(Endpoint::Temperature, deadline, &mut exchange)?;
                        return link::discover(
                            layout,
                            version.major,
                            reports.reports(),
                            speed.reports(),
                            temperature.reports(),
                        )
                        .map_err(io::Error::other);
                    }
                    Ok(channels
                        .into_iter()
                        .map(|channel| link::Device {
                            channel: channel.index,
                            port: if channel.index >= 13 { 2 } else { 1 },
                            type_id: channel.device_type,
                            model_id: channel.model,
                            name: "LINK downstream device",
                            led_count: None,
                            fan_rpm: None,
                            pump_rpm: None,
                            coolant_tenths_c: None,
                        })
                        .collect())
                },
                || {
                    collection.request_hardware_mode()?;
                    println!(
                        "Hardware-mode return report completed; mode itself remains unverified."
                    );
                    Ok(())
                },
            )?;
            return Ok((version, Some(devices)));
        }
        let topology = link::read_endpoint(Endpoint::Topology, deadline, &mut exchange)?;
        let speed = link::read_endpoint(Endpoint::Speed, deadline, &mut exchange)?;
        let temperature = link::read_endpoint(Endpoint::Temperature, deadline, &mut exchange)?;
        let devices = link::discover(
            layout,
            version.major,
            topology.reports(),
            speed.reports(),
            temperature.reports(),
        )
        .map_err(io::Error::other)?;
        Ok((version, Some(devices)))
    })?;
    let devices: Vec<_> = devices.into_iter().flatten().map(|device| json!({
        "channel": device.channel, "port": device.port, "device_type": device.type_id,
        "model_id": device.model_id, "name": device.name, "led_count": device.led_count,
        "fan_rpm": device.fan_rpm, "pump_rpm": device.pump_rpm, "coolant_tenths_c": device.coolant_tenths_c,
    })).collect();
    let report = json!({
        "source": "native_link_candidate", "device": "1B1C:0C3F",
        "collected_unix_s": SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
        "firmware": version.to_string(), "devices": devices,
        "firmware_only": firmware_only,
        "topology_only": mode_probe,
    });
    let directory = PathBuf::from(
        std::env::var_os("LOCALAPPDATA")
            .ok_or_else(|| io::Error::other("Local AppData missing"))?,
    )
    .join("OpenPeripheral")
    .join("Diagnostics");
    fs::create_dir_all(&directory)?;
    let temporary = directory.join(format!("link-snapshot-{}.tmp", std::process::id()));
    fs::write(&temporary, report.to_string())?;
    fs::rename(
        &temporary,
        directory.join(if firmware_only {
            "link-firmware.json"
        } else if mode_probe {
            "link-topology.json"
        } else {
            "link-snapshot.json"
        }),
    )?;
    println!("LINK hardware candidate: {report}");
    Ok(())
}

fn with_mode_cleanup<T>(
    operation: impl FnOnce() -> io::Result<T>,
    restore: impl FnOnce() -> io::Result<()>,
) -> io::Result<T> {
    let result = operation();
    match (result, restore()) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), Ok(())) => Err(error),
        (result, Err(error)) => {
            let earlier = result
                .err()
                .map_or_else(String::new, |failure| format!("{failure}; "));
            Err(io::Error::other(format!(
                "{earlier}hardware-mode return failed: {error}; hub mode uncertain"
            )))
        }
    }
}

#[cfg(test)]
#[test]
fn mode_cleanup_runs_after_failure_and_reports_both_errors() {
    let error = with_mode_cleanup(
        || Err::<(), _>(io::Error::other("topology rejected")),
        || Err(io::Error::other("write failed")),
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("topology rejected"));
    assert!(error.contains("hardware-mode return failed"));
}
