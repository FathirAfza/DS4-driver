//! Regression tests against reports captured from a real controller
//! (`ds4ctl dump --raw --out fixtures/<name>.hex`).

use std::fs;
use std::path::Path;

use ds4_proto::{Buttons, Dpad, InputState, Parsed, Transport, parse_input};

fn load(name: &str) -> Vec<Vec<u8>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(decode_line)
        .collect()
}

fn decode_line(line: &str) -> Vec<u8> {
    let line = line.trim();
    assert!(
        line.len().is_multiple_of(2) && line.is_ascii(),
        "bad hex line: {line:?}"
    );
    (0..line.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&line[i..i + 2], 16)
                .unwrap_or_else(|e| panic!("bad hex digit in {line:?}: {e}"))
        })
        .collect()
}

fn full_states(name: &str, transport: Transport) -> Vec<InputState> {
    load(name)
        .iter()
        .map(|report| match parse_input(report, transport) {
            Ok(Parsed::Full(state)) => state,
            other => panic!("{name}: expected a full report, got {other:?}"),
        })
        .collect()
}

#[test]
fn usb_idle_capture_parses_and_looks_idle() {
    let reports = load("usb_idle.hex");
    assert_eq!(reports.len(), 200);
    assert!(reports.iter().all(|r| r.len() == 64 && r[0] == 0x01));

    let states = full_states("usb_idle.hex", Transport::Usb);
    for s in &states {
        // Sticks rest near the centre (about 128) and nothing is pressed.
        for stick in [s.basic.lx, s.basic.ly, s.basic.rx, s.basic.ry] {
            assert!((118..=138).contains(&stick), "stick at rest read {stick}");
        }
        assert_eq!(s.basic.buttons, Buttons::default());
        assert_eq!(s.basic.dpad, Dpad::Neutral);
        assert_eq!((s.basic.l2, s.basic.r2), (0, 0));
        assert!(s.battery.cable, "captured on a USB cable");
        assert!(s.touch.iter().all(|p| !p.active), "nobody touched the pad");
    }

    // The frame counter and sensor timestamp advance while the controller idles.
    let counters: std::collections::BTreeSet<u8> = states.iter().map(|s| s.basic.counter).collect();
    assert!(counters.len() > 1, "frame counter never moved");
    let timestamps: std::collections::BTreeSet<u16> = states.iter().map(|s| s.timestamp).collect();
    assert!(timestamps.len() > 1, "sensor timestamp never moved");
}

#[test]
fn usb_calibration_capture_has_the_documented_shape() {
    let text = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/usb_calibration.hex"),
    )
    .expect("fixtures/usb_calibration.hex");
    let report = decode_line(&text);
    let parsed = ds4_proto::parse_calibration(&report, Transport::Usb).expect("valid calibration");
    assert_eq!(parsed.as_bytes(), &report[..]);
    assert_eq!(report.len(), 37);
}

#[test]
fn bt_idle_capture_is_valid_and_looks_idle() {
    let reports = load("bt_idle.hex");
    assert_eq!(reports.len(), 200);
    // Windows pads Bluetooth reports; the captures are cut at 128 bytes.
    assert!(reports.iter().all(|r| r.len() == 128 && r[0] == 0x11));

    let mut states = Vec::new();
    let mut rejected = Vec::new();
    for (i, report) in reports.iter().enumerate() {
        match parse_input(report, Transport::Bluetooth) {
            Ok(Parsed::Full(state)) => states.push(state),
            Ok(other) => panic!("report {i}: expected a full report, got {other:?}"),
            Err(err) => rejected.push((i, err)),
        }
    }

    // The CRC seed 0xA1 is right: nearly every real report passes. A report can
    // fail right after activation (seen at indices 1 and 6 in separate captures,
    // about 0.2% overall); those are dropped, never mis-parsed.
    assert!(rejected.len() <= 3, "too many rejected: {rejected:?}");
    assert!(
        rejected
            .iter()
            .all(|(i, e)| *i < 20 && matches!(e, ds4_proto::ParseError::BadCrc { .. })),
        "unexpected rejections: {rejected:?}"
    );

    for s in &states {
        for stick in [s.basic.lx, s.basic.ly, s.basic.rx, s.basic.ry] {
            assert!((118..=138).contains(&stick), "stick at rest read {stick}");
        }
        assert_eq!(s.basic.buttons, Buttons::default());
        assert_eq!(s.basic.dpad, Dpad::Neutral);
        assert_eq!((s.basic.l2, s.basic.r2), (0, 0));
        assert!(!s.battery.cable, "captured on battery, no cable");
        assert!(s.touch.iter().all(|p| !p.active), "nobody touched the pad");
    }
    let timestamps: std::collections::BTreeSet<u16> = states.iter().map(|s| s.timestamp).collect();
    assert!(timestamps.len() > 1, "sensor timestamp never moved");
}

#[test]
fn bt_calibration_capture_has_a_valid_feature_crc() {
    let text = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/bt_calibration.hex"),
    )
    .unwrap_or_else(|e| panic!("fixtures/bt_calibration.hex: {e}"));
    let report = decode_line(&text);
    assert_eq!(report.len(), 41);
    assert_eq!(report[0], 0x05);
    let parsed =
        ds4_proto::parse_calibration(&report, Transport::Bluetooth).expect("valid calibration");
    assert_eq!(parsed.as_bytes(), &report[..]);

    // Feature seed 0xA3 over the report without its last four bytes (RESEARCH §6).
    let stored = u32::from_le_bytes([report[37], report[38], report[39], report[40]]);
    assert_eq!(ds4_proto::crc32_with_seed(0xA3, &report[..37]), stored);
}

/// Parses a Bluetooth capture. A report may fail its CRC right after
/// activation (seen in 4 of 6 captures, at most one per capture); those are
/// skipped here, anything else rejected fails the test.
fn bt_states(name: &str, expected: usize) -> Vec<InputState> {
    let reports = load(name);
    assert_eq!(reports.len(), expected, "{name}: report count");
    let mut states = Vec::new();
    let mut rejected = 0;
    for (i, report) in reports.iter().enumerate() {
        match parse_input(report, Transport::Bluetooth) {
            Ok(Parsed::Full(state)) => states.push(state),
            Err(ds4_proto::ParseError::BadCrc { .. }) if i < 20 => rejected += 1,
            other => panic!("{name}: report {i}: unexpected {other:?}"),
        }
    }
    assert!(rejected <= 2, "{name}: {rejected} early CRC failures");
    states
}

#[test]
fn bt_buttons_capture_covers_every_button_and_the_dpad() {
    let states = bt_states("bt_buttons.hex", 3000);
    let seen = |b: Buttons| states.iter().any(|s| s.basic.buttons.contains(b));
    for (name, button) in [
        ("square", Buttons::SQUARE),
        ("cross", Buttons::CROSS),
        ("circle", Buttons::CIRCLE),
        ("triangle", Buttons::TRIANGLE),
        ("l1", Buttons::L1),
        ("r1", Buttons::R1),
        ("l2", Buttons::L2),
        ("r2", Buttons::R2),
        ("share", Buttons::SHARE),
        ("options", Buttons::OPTIONS),
        ("l3", Buttons::L3),
        ("r3", Buttons::R3),
        ("ps", Buttons::PS),
        ("touchpad", Buttons::TOUCHPAD),
    ] {
        assert!(seen(button), "{name} never appeared in the capture");
    }
    for (name, dir) in [
        ("up", Dpad::North),
        ("right", Dpad::East),
        ("down", Dpad::South),
        ("left", Dpad::West),
        ("neutral", Dpad::Neutral),
    ] {
        assert!(
            states.iter().any(|s| s.basic.dpad == dir),
            "dpad {name} never appeared"
        );
    }
}

#[test]
fn bt_sticks_capture_sweeps_every_axis() {
    let states = bt_states("bt_sticks.hex", 1182);
    for (name, pick) in [
        ("lx", (|s: &InputState| s.basic.lx) as fn(&InputState) -> u8),
        ("ly", |s| s.basic.ly),
        ("rx", |s| s.basic.rx),
        ("ry", |s| s.basic.ry),
    ] {
        let min = states.iter().map(pick).min().expect("states");
        let max = states.iter().map(pick).max().expect("states");
        assert!(min <= 5 && max >= 250, "{name} only reached {min}..={max}");
    }
}

#[test]
fn bt_triggers_capture_reaches_full_pull_with_a_gradient() {
    let states = bt_states("bt_triggers.hex", 3000);
    for (name, pick) in [
        ("l2", (|s: &InputState| s.basic.l2) as fn(&InputState) -> u8),
        ("r2", |s| s.basic.r2),
    ] {
        let values: std::collections::BTreeSet<u8> = states.iter().map(pick).collect();
        assert_eq!(values.first(), Some(&0), "{name} never rested at 0");
        assert_eq!(values.last(), Some(&255), "{name} never reached 255");
        assert!(values.len() > 50, "{name} had only {} levels", values.len());
    }
}

#[test]
fn bt_touch_capture_tracks_one_and_two_fingers_inside_the_pad() {
    let states = bt_states("bt_touch.hex", 3000);
    let points: Vec<_> = states.iter().flat_map(|s| s.touch.iter()).collect();
    assert!(points.iter().any(|p| p.active), "no finger ever touched");
    for p in points.iter().filter(|p| p.active) {
        // DS4 touchpad is 1920 x 942 (RESEARCH §6).
        assert!(p.x < 1920 && p.y < 942, "finger outside the pad: {p:?}");
    }
    // Two fingers at once means two active points in the same report.
    let two = states
        .iter()
        .any(|s| s.touch.iter().filter(|p| p.active).count() >= 2);
    assert!(two, "two-finger touch never appeared");
}
