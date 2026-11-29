// SPDX-License-Identifier: GPL-3.0-only
use openperipheral_core::inventory::{Inventory, Kind};
use openperipheral_windows::{WindowsInventory, mouse};
use std::{
    error::Error,
    io::{self, IsTerminal, Write},
};

pub fn run(action: &str) -> Result<(), Box<dyn Error>> {
    let entries = WindowsInventory.enumerate()?;
    let rows: Vec<_> = entries
        .iter()
        .filter(|e| {
            e.id.is_some_and(|id| (id.vendor, id.product) == (0x1b1c, 0x1b80))
        })
        .collect();
    let candidates = rows
        .iter()
        .filter(|e| {
            e.kind == Kind::Hid
                && e.interface == Some(1)
                && e.collection.is_none()
                && e.usage == Some((0xff42, 1))
        })
        .count();
    println!(
        "Test computer (local only): {}",
        std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows host".into())
    );
    println!("Target: wired DARK CORE RGB PRO (1B1C:1B80), interface 1, HID FF42:0001.");
    println!(
        "Passive USB/HID rows: {}. Candidate collections: {candidates}.",
        rows.len()
    );
    match openperipheral_windows::potential_conflicts() {
        Ok(names) if names.is_empty() => {
            println!("Known controller processes: none observed (advisory only).")
        }
        Ok(names) => println!(
            "Known controller processes (advisory): {}.",
            names.join(", ")
        ),
        Err(_) => println!("Known controllers: process inventory unavailable."),
    }
    println!("Firmware baseline: read the vendor-visible version on the isolated bench.");
    println!(
        "Requirements: one wired candidate, alternate input, and exclusive ownership of its collection."
    );
    println!(
        "Primary cooling management must stay active. Use a separate Windows PC if iCUE owns the mouse."
    );
    println!(
        "Evidence: passive inventory only. Physical output: {}.",
        mouse::transmission().label()
    );
    println!(
        "Descriptor step: open with zero desired access, read Windows caps, close. No output/feature reports."
    );
    println!(
        "Later experiment: one fixed firmware request, at most one candidate input, two-second deadline, no retry."
    );
    println!(
        "Expected: compare candidate version with vendor baseline; header and reply identity can remain unresolved."
    );
    println!(
        "Abort on ambiguity, contention, changed identity or unexpected behavior. Use alternate input and confirm release before review."
    );
    match action {
        "guide" => Ok(()),
        "firmware" => Err(io::Error::new(io::ErrorKind::PermissionDenied,
            "Firmware transmission is gated. Complete descriptor review and obtain separate operation approval.").into()),
        "descriptor" => descriptor(candidates),
        _ => Err(io::Error::new(io::ErrorKind::InvalidInput, "Use bench guide, bench descriptor, or bench firmware.").into()),
    }
}

fn descriptor(candidates: usize) -> Result<(), Box<dyn Error>> {
    if candidates != 1 || !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Descriptor access requires exactly one passive candidate and an interactive console.",
        )
        .into());
    }
    print!("Enter the vendor-reported firmware baseline: ");
    io::stdout().flush()?;
    let mut firmware = String::new();
    io::stdin().read_line(&mut firmware)?;
    let firmware = firmware.trim();
    if firmware.is_empty() || firmware.len() > 64 || firmware.chars().any(char::is_control) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "A vendor firmware baseline is required.",
        )
        .into());
    }
    println!(
        "Confirm isolated bench, alternate input, and permission to open only the exact descriptor collection."
    );
    print!("Type {} to approve: ", mouse::DESCRIPTOR_CONFIRMATION);
    io::stdout().flush()?;
    let mut approval = String::new();
    io::stdin().read_line(&mut approval)?;
    let evidence = mouse::inspect_descriptor(approval.trim())?;
    println!("DESCRIPTOR ONLY · vendor firmware baseline {firmware}");
    println!(
        "Windows caps (bytes including ID slot): in={} out={} feature={}",
        evidence.input_bytes, evidence.output_bytes, evidence.feature_bytes
    );
    println!(
        "Report IDs from available button/value caps: in={:?} out={:?}",
        evidence.input_report_ids, evidence.output_report_ids
    );
    println!(
        "Collection released. No output or feature report was sent. No active protocol capability was qualified."
    );
    Ok(())
}
