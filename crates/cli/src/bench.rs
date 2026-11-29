// SPDX-License-Identifier: GPL-3.0-only
use openperipheral_core::inventory::{Inventory, Kind};
use openperipheral_windows::{WindowsInventory, mouse};
use std::{
    error::Error,
    io::{self, IsTerminal, Write},
};

pub fn run(action: &str) -> Result<(), Box<dyn Error>> {
    if matches!(action, "firmware" | "firmware-approved") {
        if !cfg!(feature = "mouse-firmware-experiment") {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Firmware transmission is gated in the default build.",
            )
            .into());
        }
        if std::env::var_os("GITHUB_ACTIONS").is_some() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Firmware transmission is disabled on hosted CI.",
            )
            .into());
        }
    }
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
    println!("Firmware baseline: read the vendor-visible version before testing.");
    println!(
        "Requirements: one wired candidate, alternate input, and exclusive ownership of its collection."
    );
    println!(
        "Keep existing cooling active. Stop if the exact mouse collection cannot be isolated without interrupting cooling."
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
        #[cfg(feature = "mouse-firmware-experiment")]
        "firmware" => descriptor(candidates, false, true, true, false),
        #[cfg(feature = "mouse-firmware-experiment")]
        "firmware-approved" => descriptor(candidates, false, true, true, true),
        #[cfg(not(feature = "mouse-firmware-experiment"))]
        "firmware" | "firmware-approved" => Err(mouse::Error::InvalidApproval.into()),
        "descriptor" => descriptor(candidates, false, false, false, false),
        "descriptor-primary" => descriptor(candidates, true, false, false, false),
        "prepare" => descriptor(candidates, false, true, false, false),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Use bench guide, descriptor, descriptor-primary, prepare, recover, or firmware.",
        )
        .into()),
    }
}

fn descriptor(
    candidates: usize,
    shared: bool,
    prepare: bool,
    execute: bool,
    preauthorized: bool,
) -> Result<(), Box<dyn Error>> {
    if candidates != 1 || !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Descriptor access requires exactly one passive candidate and an interactive console.",
        )
        .into());
    }
    let mut firmware = String::new();
    if preauthorized {
        #[cfg(feature = "mouse-firmware-experiment")]
        mouse::initialize_experiment_ledger()?;
        firmware = mouse::QUALIFIED_MOUSE_BASELINE.to_string();
        println!("Experiment ledger verified clear.");
    } else {
        print!("Enter the vendor-reported firmware baseline: ");
        io::stdout().flush()?;
        io::stdin().read_line(&mut firmware)?;
    }
    let firmware = firmware.trim();
    if execute && firmware != "5.0.41" {
        return Err(mouse::Error::InvalidApproval.into());
    }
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
            "Confirm alternate input, live cooling monitoring, and permission to open only the exact mouse descriptor collection."
        );
        mouse::DESCRIPTOR_CONFIRMATION
    };
    if !preauthorized {
        print!("Type {phrase} to approve: ");
        io::stdout().flush()?;
        let mut approval = String::new();
        io::stdin().read_line(&mut approval)?;
        if approval.trim() != phrase {
            return Err(mouse::Error::InvalidApproval.into());
        }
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
            "Prepared operation: one 65-byte fixed firmware request and one candidate reply, two-second deadline."
        );
        let mut confirmation = String::new();
        if preauthorized {
            confirmation.push_str(mouse::PREPARE_CONFIRMATION);
        } else {
            print!(
                "Type {} to prepare the sealed review grant: ",
                mouse::PREPARE_CONFIRMATION
            );
            io::stdout().flush()?;
            io::stdin().read_line(&mut confirmation)?;
        }
        let session =
            std::num::NonZeroU64::new(u64::from(std::process::id())).expect("nonzero process ID");
        let grant =
            mouse::prepare_firmware_grant(evidence, baseline, session, confirmation.trim())?;
        grant.check(session)?;
        #[cfg(feature = "mouse-firmware-experiment")]
        if execute {
            println!(
                "Proceed only with separate owner approval for this run, alternate input ready, and mouse isolation established while cooling remains active."
            );
            println!(
                "A failed exclusive open, ledger check, or descriptor comparison stops the attempt."
            );
            confirmation.clear();
            if preauthorized {
                confirmation.push_str(mouse::EXECUTE_CONFIRMATION);
            } else {
                print!(
                    "Type {} to authorize one output report: ",
                    mouse::EXECUTE_CONFIRMATION
                );
                io::stdout().flush()?;
                io::stdin().read_line(&mut confirmation)?;
            }
            let console = cancellation::ConsoleGuard::install()?;
            eprintln!(
                "Ctrl+C requests cancellation. Leave this console open until the terminal report appears."
            );
            let mut evidence = mouse::ExperimentEvidence::default();
            let result = grant.execute(
                session,
                confirmation.trim(),
                console.signal(),
                &mut evidence,
            );
            drop(console);
            let transmission = mouse::transmission();
            let output_attempted = transmission != mouse::Transmission::NotAttempted;
            let report = serde_json::json!({
                "target": "DARK CORE RGB PRO wired 1B1C:1B80 interface 1 FF42:0001",
                "outcome": result.as_ref().err().map_or_else(|| "uncorrelated_candidate".to_owned(), ToString::to_string),
                "transmitted_bytes": evidence.transmitted_bytes,
                "submitted_output_bytes": output_attempted.then_some(evidence.output_buffer_bytes),
                "received_bytes": evidence.received_bytes,
                "output_report_id": output_attempted.then_some(0),
                "input_report_id": evidence.report_id,
                "response_header_hex": evidence.response_header.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" "),
                "elapsed_ms": evidence.elapsed.as_millis() as u64,
                "terminal_elapsed_ms": evidence.terminal_elapsed.as_millis() as u64,
                "transmission": transmission.label(),
                "vendor_baseline": baseline.to_string(),
                "candidate_firmware": evidence.candidate_firmware.map(|firmware| firmware.to_string()),
                "candidate_matches_baseline": evidence.candidate_firmware.map(|firmware| firmware == baseline),
                "response_identity_verified": false,
                "terminal_resources_released": evidence.resources_released,
            });
            println!("Sanitized experiment evidence: {report}");
            result?;
            return Ok(());
        }
        println!(
            "Sealed review grant checked. Governed by this process and a 30-second expiry. It cannot transmit."
        );
    }
    Ok(())
}

#[cfg(any(feature = "mouse-firmware-experiment", feature = "link-diagnostic"))]
pub(crate) mod cancellation {
    use std::{
        io,
        sync::atomic::{AtomicBool, Ordering},
    };

    static CANCEL: AtomicBool = AtomicBool::new(false);

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetConsoleCtrlHandler(handler: extern "system" fn(u32) -> i32, add: i32) -> i32;
    }

    extern "system" fn handler(event: u32) -> i32 {
        // CTRL_C_EVENT and CTRL_BREAK_EVENT. Keep handling repeated signals during drain.
        if matches!(event, 0 | 1) {
            CANCEL.store(true, Ordering::Release);
            return 1;
        }
        0
    }

    pub(crate) struct ConsoleGuard;

    impl ConsoleGuard {
        pub(crate) fn install() -> io::Result<Self> {
            CANCEL.store(false, Ordering::Release);
            // SAFETY: The callback and its atomic state have process lifetime.
            if unsafe { SetConsoleCtrlHandler(handler, 1) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self)
        }

        pub(crate) fn signal(&self) -> &AtomicBool {
            &CANCEL
        }
    }

    impl Drop for ConsoleGuard {
        fn drop(&mut self) {
            // SAFETY: Remove only the handler installed by this guard.
            unsafe { SetConsoleCtrlHandler(handler, 0) };
        }
    }

    #[cfg(test)]
    #[test]
    fn console_callback_signals_cancellation_without_handling_close() {
        CANCEL.store(false, Ordering::Release);
        assert_eq!(handler(2), 0);
        assert!(!CANCEL.load(Ordering::Acquire));
        assert_eq!(handler(0), 1);
        assert_eq!(handler(1), 1);
        assert!(CANCEL.load(Ordering::Acquire));
    }
}
