// SPDX-License-Identifier: GPL-3.0-only
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn call(bytes: &[u8]) -> Vec<serde_json::Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_openperipheral-service"))
        .arg("--simulate")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn foreground_ipc_round_trip() {
    let replies = call(
        b"{\"version\":1,\"operation\":\"status\"}\n{\"version\":2,\"operation\":\"status\"}\n",
    );
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0]["status"]["mode"], "simulation");
    let devices = &replies[0]["status"]["link_devices"];
    assert_eq!(devices[0]["fan_rpm"], 820);
    assert_eq!(devices[2]["pump_rpm"], 2270);
    assert_eq!(devices[2]["coolant_tenths_c"], 291);
    assert_eq!(devices[2]["led_count"], 20);
    assert_eq!(replies[1]["event"]["code"], "unsupported_version");
}

#[test]
fn foreground_ipc_ends_session_on_oversized_frame() {
    let mut oversized = vec![b' '; 4097];
    oversized.extend_from_slice(b"\n");
    let replies = call(&oversized);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0]["event"]["code"], "invalid_request");
}
