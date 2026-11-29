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
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub fn run() -> Result<(), Box<dyn Error>> {
    run_monitored(|| Ok(()))
}

pub fn run_monitored(mut monitor: impl FnMut() -> io::Result<()>) -> Result<(), Box<dyn Error>> {
    if std::env::var_os("GITHUB_ACTIONS").is_some() || !io::stdin().is_terminal() {
        return Err(io::Error::other(
            "Physical LINK diagnostic requires an authorized native console",
        )
        .into());
    }
    let console = ConsoleGuard::install()?;
    let deadline = Instant::now() + Duration::from_secs(10);
    let layout = Layout::NativeLinkCandidate;
    let (version, devices) = openperipheral_windows::link::with_link_collection(|collection| {
        let mut request = [0; 513];
        request[..5].copy_from_slice(&[0, 0, 1, 2, 0x13]);
        let mut exchange = |packet: &[u8; 513], budget: Duration| {
            monitor()?;
            collection.exchange(
                packet,
                budget.min(deadline.saturating_duration_since(Instant::now())),
                console.signal(),
            )
        };
        let reply = exchange(&request, deadline.saturating_duration_since(Instant::now()))
            .map_err(|error| {
                io::Error::new(error.kind(), format!("LINK firmware query: {error}"))
            })?;
        let version = firmware(layout, Family::Link, &reply)
            .map_err(|error| io::Error::other(format!("LINK firmware reply: {error}")))?;
        println!("LINK firmware candidate: {version}");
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
        Ok((version, devices))
    })?;
    let devices: Vec<_> = devices.into_iter().map(|device| json!({
        "channel": device.channel, "port": device.port, "device_type": device.type_id,
        "model_id": device.model_id, "name": device.name, "led_count": device.led_count,
        "fan_rpm": device.fan_rpm, "pump_rpm": device.pump_rpm, "coolant_tenths_c": device.coolant_tenths_c,
    })).collect();
    let report = json!({
        "source": "native_link_candidate", "device": "1B1C:0C3F",
        "collected_unix_s": SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
        "firmware": version.to_string(), "devices": devices,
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
    fs::rename(&temporary, directory.join("link-snapshot.json"))?;
    println!("LINK hardware candidate: {report}");
    Ok(())
}
