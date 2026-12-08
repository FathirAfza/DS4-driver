//! Hardware check, run by hand with a DS4 connected (USB or Bluetooth):
//! `cargo test -p app-core --test instance_id -- --ignored`
//!
//! The instance ID identifies the user's hardware, so the test compares it
//! with what Windows lists and never prints it.
#![cfg(windows)]

use std::process::Command;

use ds4_hid::{DeviceFilter, Ds4Hid};

#[test]
#[ignore = "needs a connected DS4"]
fn the_instance_id_of_a_connected_ds4_is_one_windows_knows() {
    let hid = Ds4Hid::new().unwrap_or_else(|e| panic!("hidapi: {e}"));
    let entries = hid.list(&DeviceFilter::new(Vec::new()), false);
    assert!(!entries.is_empty(), "connect a DS4 first");
    let id = hidhide_client::instance_id_from_interface(&entries[0].interface_path())
        .unwrap_or_else(|e| panic!("no instance ID: {e}"));
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "Get-PnpDevice -PresentOnly -Class HIDClass | ForEach-Object InstanceId",
        ])
        .output()
        .unwrap_or_else(|e| panic!("powershell: {e}"));
    let listed = String::from_utf8_lossy(&out.stdout).to_lowercase();
    let wanted = id.to_lowercase();
    assert!(
        listed.lines().any(|line| line.trim() == wanted),
        "the instance ID is not among the HID devices Windows lists"
    );
    assert!(wanted.starts_with("hid\\"), "not a HID device instance");
    assert!(wanted.contains("054c"), "not a Sony device");
}
