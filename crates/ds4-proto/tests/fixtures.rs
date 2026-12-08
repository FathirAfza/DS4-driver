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
