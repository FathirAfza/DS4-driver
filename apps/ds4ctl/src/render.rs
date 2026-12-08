//! Human-readable rendering of parsed reports and device lists.

use ds4_hid::{Bus, DeviceEntry};
use std::fmt::Write;

use ds4_proto::{BasicState, Buttons, InputState, Parsed, Transport};

/// Shown when a controller only sends minimal reports (PRD FR-03).
pub const DEGRADED_WARNING: &str = "warning: minimal reports only; sticks, buttons and triggers work,      but battery, touchpad and motion data are unavailable";

/// Short name of a connection type.
pub fn transport_name(transport: Transport) -> &'static str {
    match transport {
        Transport::Usb => "usb",
        Transport::Bluetooth => "bluetooth",
    }
}

const BUTTON_NAMES: [(Buttons, &str); 14] = [
    (Buttons::CROSS, "Cross"),
    (Buttons::CIRCLE, "Circle"),
    (Buttons::SQUARE, "Square"),
    (Buttons::TRIANGLE, "Triangle"),
    (Buttons::L1, "L1"),
    (Buttons::R1, "R1"),
    (Buttons::L2, "L2"),
    (Buttons::R2, "R2"),
    (Buttons::SHARE, "Share"),
    (Buttons::OPTIONS, "Options"),
    (Buttons::L3, "L3"),
    (Buttons::R3, "R3"),
    (Buttons::PS, "PS"),
    (Buttons::TOUCHPAD, "Touchpad"),
];

/// Names of the pressed buttons.
pub fn pressed(buttons: Buttons) -> Vec<&'static str> {
    BUTTON_NAMES
        .iter()
        .filter(|(button, _)| buttons.contains(*button))
        .map(|&(_, name)| name)
        .collect()
}

fn basic_text(b: &BasicState) -> String {
    format!(
        "L({:3},{:3}) R({:3},{:3}) L2={:3} R2={:3} dpad={:?} btn=[{}]",
        b.lx,
        b.ly,
        b.rx,
        b.ry,
        b.l2,
        b.r2,
        b.dpad,
        pressed(b.buttons).join(",")
    )
}

fn full_text(s: &InputState) -> String {
    let battery = match (s.battery.percent(), s.battery.state()) {
        (Some(percent), state) => format!("{percent}% {state:?}"),
        (None, state) => format!("? {state:?}"),
    };
    let touch: Vec<String> = s
        .touch
        .iter()
        .filter(|p| p.active)
        .map(|p| format!("#{}({},{})", p.id, p.x, p.y))
        .collect();
    format!(
        "{} bat={battery} touch=[{}]",
        basic_text(&s.basic),
        touch.join(" ")
    )
}

/// One line describing a parsed report.
pub fn describe(parsed: &Parsed) -> String {
    match parsed {
        Parsed::Full(state) => full_text(state),
        Parsed::Minimal(basic) => format!("(minimal) {}", basic_text(basic)),
    }
}

/// Header and one row per device.
pub fn device_table(entries: &[DeviceEntry]) -> String {
    let mut text = String::from("IDX  VID:PID    BUS        USAGE      IF  REL   DS4  PRODUCT\n");
    let mut matched = 0usize;
    for entry in entries {
        let index = if entry.is_ds4 {
            matched += 1;
            format!("{:<3}", matched - 1)
        } else {
            "-  ".to_owned()
        };
        // Writing to a `String` cannot fail.
        let _ = writeln!(
            text,
            "{index}  {:04x}:{:04x}  {:<9}  {:04x}/{:04x}  {:<2}  {:04x}  {:<3}  {}",
            entry.vid,
            entry.pid,
            bus_name(entry.bus),
            entry.usage_page,
            entry.usage,
            entry.interface,
            entry.release,
            if entry.is_ds4 { "yes" } else { "no" },
            entry.product.as_deref().unwrap_or("(unknown)")
        );
    }
    text
}

fn bus_name(bus: Bus) -> &'static str {
    match bus {
        Bus::Unknown => "unknown",
        Bus::Usb => "usb",
        Bus::Bluetooth => "bluetooth",
        Bus::Other => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ds4_proto::{Battery, ChargeState, Dpad, TouchPoint};

    #[test]
    fn lists_pressed_buttons_in_stable_order() {
        assert_eq!(pressed(Buttons::default()), Vec::<&str>::new());
        assert_eq!(
            pressed(Buttons::L1 | Buttons::CROSS | Buttons::PS),
            ["Cross", "L1", "PS"]
        );
    }

    #[test]
    fn describes_a_full_report() {
        let state = InputState {
            basic: BasicState {
                lx: 128,
                ly: 127,
                buttons: Buttons::CROSS,
                dpad: Dpad::North,
                ..BasicState::default()
            },
            battery: Battery {
                level: 4,
                cable: false,
            },
            touch: [
                TouchPoint {
                    active: true,
                    id: 1,
                    x: 10,
                    y: 20,
                },
                TouchPoint::default(),
            ],
            ..InputState::default()
        };
        let text = describe(&Parsed::Full(state));
        assert!(text.contains("L(128,127)"), "{text}");
        assert!(text.contains("dpad=North"), "{text}");
        assert!(text.contains("btn=[Cross]"), "{text}");
        assert!(text.contains("bat=45% Discharging"), "{text}");
        assert!(text.contains("touch=[#1(10,20)]"), "{text}");
        assert!(matches!(
            Battery {
                level: 12,
                cable: true
            }
            .state(),
            ChargeState::Unknown
        ));
    }

    #[test]
    fn transport_names() {
        assert_eq!(transport_name(Transport::Usb), "usb");
        assert_eq!(transport_name(Transport::Bluetooth), "bluetooth");
        assert!(DEGRADED_WARNING.contains("minimal reports only"));
    }

    #[test]
    fn describes_a_minimal_report() {
        let text = describe(&Parsed::Minimal(BasicState::default()));
        assert!(text.starts_with("(minimal) "), "{text}");
    }

    #[test]
    fn table_numbers_only_ds4_rows() {
        let table = device_table(&[]);
        assert!(table.starts_with("IDX"));
        assert_eq!(table.lines().count(), 1);
    }
}
