// SPDX-License-Identifier: GPL-3.0-only
#![cfg_attr(windows, windows_subsystem = "windows")]

mod client;
#[cfg(windows)]
mod simulation;
#[cfg(windows)]
mod window;

#[cfg(windows)]
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let result = if args == ["--ipc-smoke"] {
        ipc_smoke()
    } else {
        window::run(&args)
    };
    std::process::exit(if result.is_ok() { 0 } else { 1 });
}

#[cfg(windows)]
fn ipc_smoke() -> Result<(), Box<dyn std::error::Error>> {
    use client::{Managed, service_path};
    let path = service_path()?;
    let mut passive = Managed::start(&path, false)?;
    passive.snapshot()?;
    passive.terminate_for_smoke_test()?;
    if !passive.exited() || passive.snapshot().is_ok() {
        return Err("service disconnect was not detected".into());
    }
    drop(passive);
    let mut simulation = Managed::start(&path, true)?;
    let reply = simulation.snapshot()?;
    if reply.simulated_components.len() != 2 || reply.capabilities.len() != 2 {
        return Err("incomplete simulated snapshot".into());
    }
    let report = std::env::temp_dir().join(format!(
        "openperipheral-desktop-test-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    client::export(&reply, &report)?;
    let verification = (|| -> Result<(), Box<dyn std::error::Error>> {
        let data = std::fs::read(&report)?;
        let json: serde_json::Value = serde_json::from_slice(&data)?;
        if json["data_origin"] != "simulation"
            || json["inventory"]["devices"][0]
                .as_object()
                .is_none_or(|row| row.len() != 8)
            || !matches!(client::export(&reply, &report), Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists)
        {
            return Err("invalid export or destination reused".into());
        }
        Ok(())
    })();
    std::fs::remove_file(report)?;
    verification?;
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("OpenPeripheral desktop requires Windows.");
}
