// SPDX-License-Identifier: GPL-3.0-only
use std::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_openperipheral"))
}

#[cfg(windows)]
#[test]
fn firmware_command_is_gated_before_enumeration() {
    let expected = if cfg!(feature = "mouse-firmware-experiment") {
        "disabled on hosted CI"
    } else {
        "gated in the default build"
    };
    for action in ["firmware", "firmware-approved"] {
        let output = cli()
            .env("GITHUB_ACTIONS", "true")
            .args(["bench", action])
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected));
    }
}

#[test]
fn simulation_is_labeled() {
    let output = cli().arg("simulate").output().unwrap();
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .starts_with("SIMULATED ")
    );
}

#[test]
fn invalid_vendor_does_not_enumerate() {
    let output = cli()
        .args(["devices", "list", "--vendor", "bogus"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("four hexadecimal digits"));
}

#[cfg(windows)]
#[test]
fn windows_cli_exports_sanitized_filtered_json() {
    let output = cli()
        .args(["devices", "list", "--vendor", "1b1c", "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["vendor_filter"], "1B1C");
    for row in json["devices"].as_array().unwrap() {
        assert_eq!(row["vendor_id"], "1B1C");
        assert_eq!(row.as_object().unwrap().len(), 8);
        assert!(row.get("description").is_none());
    }
}
