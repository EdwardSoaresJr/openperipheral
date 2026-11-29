// SPDX-License-Identifier: GPL-3.0-only
use openperipheral_core::inventory::{Inventory, Kind};
use openperipheral_windows::{WindowsInventory, mouse};
use std::{
    error::Error,
    io::{self, IsTerminal, Write},
};

pub fn run(action: &str) -> Result<(), Box<dyn Error>> {
    if action == "recover" {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Recovery requires an interactive elevated console.",
            )
            .into());
        }
        println!(
            "Confirm the prior process has terminated or released its handles, the mouse works normally, and the owner authorizes recovery. This changes only the bench ledger."
        );
        print!(
            "Type {} to clear or initialize the ledger: ",
            mouse::RECOVERY_CONFIRMATION
        );
        io::stdout().flush()?;
        let mut approval = String::new();
        io::stdin().read_line(&mut approval)?;
        mouse::confirm_recovery(approval.trim())?;
        println!("Recovery clearance recorded. No hardware was opened.");
        return Ok(());
    }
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
        "descriptor" => descriptor(candidates, false, false),
        "descriptor-primary" => descriptor(candidates, true, false),
        "prepare" => descriptor(candidates, false, true),
        _ => Err(io::Error::new(io::ErrorKind::InvalidInput, "Use bench guide, descriptor, descriptor-primary, prepare, recover, or firmware.").into()),
    }
}

fn descriptor(candidates: usize, shared: bool, prepare: bool) -> Result<(), Box<dyn Error>> {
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
    let phrase = if shared {
        println!(
            "Confirm alternate input and a shared zero-access descriptor-only open on the primary PC. Keep iCUE and cooling running."
        );
        mouse::PRIMARY_DESCRIPTOR_CONFIRMATION
    } else {
        println!(
            "Confirm isolated bench, alternate input, and permission to open only the exact descriptor collection."
        );
        mouse::DESCRIPTOR_CONFIRMATION
    };
    print!("Type {phrase} to approve: ");
    io::stdout().flush()?;
    let mut approval = String::new();
    io::stdin().read_line(&mut approval)?;
    if approval.trim() != phrase {
        return Err(mouse::Error::InvalidApproval.into());
    }
    let evidence = mouse::inspect_descriptor(phrase)?;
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
    if prepare {
        if !evidence.supports_fixed_framing() {
            return Err(mouse::Error::DescriptorMismatch.into());
        }
        let parts: Vec<_> = firmware.split('.').collect();
        let [major, minor, build] = parts.as_slice() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected vendor firmware as major.minor.build.",
            )
            .into());
        };
        let baseline = openperipheral_core::Firmware {
            major: major.parse()?,
            minor: minor.parse()?,
            build: build.parse()?,
        };
        println!(
            "Prepared operation: one 65-byte fixed firmware request and one candidate reply, two-second deadline. Transmission stays disabled."
        );
        print!(
            "Type {} to prepare the sealed review grant: ",
            mouse::PREPARE_CONFIRMATION
        );
        io::stdout().flush()?;
        let mut confirmation = String::new();
        io::stdin().read_line(&mut confirmation)?;
        let session =
            std::num::NonZeroU64::new(u64::from(std::process::id())).expect("nonzero process ID");
        let grant =
            mouse::prepare_firmware_grant(evidence, baseline, session, confirmation.trim())?;
        grant.check(session)?;
        println!(
            "Sealed review grant checked. Governed by this process and a 30-second expiry. It cannot transmit."
        );
    }
    Ok(())
}
