//! The mapper against reports captured from a real controller (Bluetooth,
//! `fixtures/bt_*.hex`). The portable core runs these on Linux too.

use std::fs;
use std::path::Path;

use ds4_map::{Profile, XButtons, XState, map};
use ds4_proto::{BasicState, Parsed, Transport, parse_input};

fn load(name: &str) -> Vec<Vec<u8>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let line = line.trim();
            (0..line.len())
                .step_by(2)
                .map(|i| {
                    u8::from_str_radix(&line[i..i + 2], 16)
                        .unwrap_or_else(|e| panic!("bad hex in {name}: {e}"))
                })
                .collect()
        })
        .collect()
}

/// Maps every report of a capture that passes the parser (a report right after
/// activation can fail its CRC; those are dropped by the app too).
fn mapped(name: &str, profile: &Profile) -> Vec<(BasicState, XState)> {
    load(name)
        .iter()
        .filter_map(|report| match parse_input(report, Transport::Bluetooth) {
            Ok(Parsed::Full(s)) => Some(s.basic),
            Ok(Parsed::Minimal(b)) => Some(b),
            Err(_) => None,
        })
        .map(|basic| (basic, map(&basic, profile)))
        .collect()
}

#[test]
fn idle_capture_maps_to_a_quiet_xbox_pad() {
    let states = mapped("bt_idle.hex", &Profile::default());
    assert!(states.len() > 190);
    for (_, x) in &states {
        assert_eq!(x.buttons, XButtons::NONE);
        assert_eq!((x.lt, x.rt), (0, 0));
        // Resting drift stays at or just outside the 8% deadzone: far below 10% of full scale.
        for v in [x.lx, x.ly, x.rx, x.ry] {
            assert!(v.abs() < 3000, "idle stick read {v}");
        }
    }
}

#[test]
fn buttons_capture_produces_every_xbox_button() {
    let states = mapped("bt_buttons.hex", &Profile::default());
    let seen = |b: XButtons| states.iter().any(|(_, x)| x.buttons.contains(b));
    for (name, button) in [
        ("A", XButtons::A),
        ("B", XButtons::B),
        ("X", XButtons::X),
        ("Y", XButtons::Y),
        ("LB", XButtons::LB),
        ("RB", XButtons::RB),
        ("Back", XButtons::BACK),
        ("Start", XButtons::START),
        ("LS", XButtons::LTHUMB),
        ("RS", XButtons::RTHUMB),
        ("Guide", XButtons::GUIDE),
        ("Up", XButtons::UP),
        ("Down", XButtons::DOWN),
        ("Left", XButtons::LEFT),
        ("Right", XButtons::RIGHT),
    ] {
        assert!(seen(button), "{name} never appeared");
    }
    // The touchpad click maps to nothing by default.
    for (basic, x) in &states {
        if basic.buttons.bits() == ds4_proto::Buttons::TOUCHPAD.bits() {
            assert_eq!(x.buttons, XButtons::NONE);
        }
    }
}

#[test]
fn sticks_capture_covers_the_full_range_with_y_flipped() {
    let states = mapped("bt_sticks.hex", &Profile::default());
    for (name, pick) in [
        ("lx", (|x: &XState| x.lx) as fn(&XState) -> i16),
        ("ly", |x| x.ly),
        ("rx", |x| x.rx),
        ("ry", |x| x.ry),
    ] {
        let min = states.iter().map(|(_, x)| pick(x)).min().expect("states");
        let max = states.iter().map(|(_, x)| pick(x)).max().expect("states");
        assert!(min < -30000 && max > 30000, "{name}: {min}..={max}");
    }
    // Y is flipped: a stick pushed down on the DS4 (large raw Y) is negative on Xbox.
    for (basic, x) in &states {
        if basic.ly > 200 {
            assert!(x.ly < 0, "raw ly {} gave {}", basic.ly, x.ly);
        }
        if basic.ly < 56 {
            assert!(x.ly > 0, "raw ly {} gave {}", basic.ly, x.ly);
        }
        if basic.ry > 200 {
            assert!(x.ry < 0);
        }
        if basic.lx > 200 {
            assert!(x.lx > 0, "X is not flipped");
        }
    }
}

#[test]
fn triggers_capture_reaches_full_pull() {
    let states = mapped("bt_triggers.hex", &Profile::default());
    assert!(states.iter().any(|(_, x)| x.lt == 255));
    assert!(states.iter().any(|(_, x)| x.rt == 255));
    assert!(
        states.iter().any(|(_, x)| x.lt > 0 && x.lt < 255),
        "analog gradient survives"
    );
}
