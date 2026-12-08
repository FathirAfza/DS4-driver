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
        line.len() % 2 == 0 && line.is_ascii(),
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
