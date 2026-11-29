// SPDX-License-Identifier: GPL-3.0-only
use std::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_openperipheral"))
}

#[test]
fn offline_link_decode_labels_data_and_omits_device_id() {
    let dir =
        std::env::temp_dir().join(format!("openperipheral-link-decode-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let paths = ["topology.bin", "speed.bin", "temperature.bin"].map(|name| dir.join(name));
    let mut topology = [0; 512];
    topology[4..7].copy_from_slice(&[0x21, 0, 1]);
    topology[9] = 17;
    topology[14] = 4;
    topology[15..19].copy_from_slice(b"TEST");
    let mut speed = [0; 512];
    speed[4..8].copy_from_slice(&[0x25, 0, 2, 1]);
    speed[11..13].copy_from_slice(&2270u16.to_le_bytes());
    let mut temperature = [0; 512];
    temperature[4..8].copy_from_slice(&[0x10, 0, 2, 1]);
    temperature[11..13].copy_from_slice(&291i16.to_le_bytes());
    for (path, data) in paths.iter().zip([topology, speed, temperature]) {
        std::fs::write(path, data).unwrap();
    }
    let run = cli()
        .args(["link", "decode", "2"])
        .args(&paths)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(run.status.success());
    let output = String::from_utf8(run.stdout).unwrap();
    let report: serde_json::Value = serde_json::from_str(&output).unwrap();
    assert_eq!(report["live"], false);
    assert_eq!(report["qualification"], "upstream_candidate");
    assert_eq!(report["devices"][0]["pump_rpm"], 2270);
    assert_eq!(report["devices"][0]["coolant_tenths_c"], 291);
    assert!(!output.contains("TEST"));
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

#[cfg(windows)]
#[test]
fn hosted_link_diagnostic_cannot_open_the_collection() {
    let output = cli()
        .env("GITHUB_ACTIONS", "true")
        .args(["link", "diagnostic-approved"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    #[cfg(feature = "link-diagnostic")]
    assert!(String::from_utf8_lossy(&output.stderr).contains("authorized native console"));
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
