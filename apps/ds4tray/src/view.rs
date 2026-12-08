//! What the tray shows for a [`Status`]: icon kind, tooltip and menu label.
//! Pure functions, so they are tested without a window.

use std::fmt::Write as _;

use app_core::{ControllerStatus, Problem, Status};
use ds4_proto::{ChargeState, Transport};

/// The five tray states of PRD §8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    /// No controller.
    Idle,
    /// Connected by cable.
    Usb,
    /// Connected wirelessly.
    Bluetooth,
    /// Battery at or below the configured threshold.
    LowBattery,
    /// The backend or `hidapi` is not working.
    Error,
}

/// Picks the icon. `low_percent` is `general.low_battery_percent`.
#[must_use]
pub fn icon_kind(status: &Status, low_percent: u8) -> IconKind {
    if status.problem.is_some() {
        return IconKind::Error;
    }
    let Some(c) = &status.controller else {
        return IconKind::Idle;
    };
    if let Some(b) = c.battery
        && b.state() == ChargeState::Discharging
        && b.percent().is_some_and(|p| p <= low_percent)
    {
        return IconKind::LowBattery;
    }
    match c.transport {
        Transport::Usb => IconKind::Usb,
        Transport::Bluetooth => IconKind::Bluetooth,
    }
}

fn transport_name(t: Transport) -> &'static str {
    match t {
        Transport::Usb => "USB",
        Transport::Bluetooth => "Bluetooth",
    }
}

/// `DS4 v2 · Bluetooth · 76% (charging)`; also used as the menu label.
#[must_use]
pub fn controller_label(c: &ControllerStatus) -> String {
    let mut text = format!("{} · {}", c.name, transport_name(c.transport));
    if let Some(b) = c.battery
        && let Some(p) = b.percent()
    {
        let _ = write!(text, " · {p}%");
        match b.state() {
            ChargeState::Charging => text.push_str(" (charging)"),
            ChargeState::Full => text.push_str(" (full)"),
            ChargeState::Discharging | ChargeState::Unknown => {}
        }
    }
    if c.degraded {
        text.push_str(" · limited mode");
    }
    text
}

/// Why the app is not working, in words for a person.
#[must_use]
pub fn problem_text(problem: &Problem) -> String {
    problem.to_string()
}

/// The first line of a (possibly multi-line) error, short enough for a toast.
#[must_use]
pub fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or(text).trim()
}

/// Tooltip text. Windows cuts tooltips at 127 characters.
#[must_use]
pub fn tooltip(status: &Status) -> String {
    let body = if let Some(p) = &status.problem {
        problem_text(p)
    } else if let Some(c) = &status.controller {
        controller_label(c)
    } else {
        "No controller".to_owned()
    };
    let text = format!("DS4Tray · {body}");
    text.chars().take(127).collect()
}

/// First line of the menu.
#[must_use]
pub fn menu_label(status: &Status) -> String {
    if let Some(p) = &status.problem {
        problem_text(p)
    } else if let Some(c) = &status.controller {
        controller_label(c)
    } else {
        "No controller connected".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use ds4_proto::Battery;

    use super::*;

    fn controller(transport: Transport, battery: Option<Battery>) -> Status {
        Status {
            controller: Some(ControllerStatus {
                name: "DS4 v2".to_owned(),
                transport,
                battery,
                degraded: false,
            }),
            problem: None,
            hide: app_core::hide::HideState::Disabled,
        }
    }

    #[test]
    fn icon_follows_the_state() {
        assert_eq!(icon_kind(&Status::default(), 20), IconKind::Idle);
        assert_eq!(
            icon_kind(&controller(Transport::Usb, None), 20),
            IconKind::Usb
        );
        assert_eq!(
            icon_kind(&controller(Transport::Bluetooth, None), 20),
            IconKind::Bluetooth
        );
        let err = Status {
            problem: Some(Problem::DriverMissing),
            ..controller(Transport::Usb, None)
        };
        assert_eq!(icon_kind(&err, 20), IconKind::Error);
    }

    #[test]
    fn low_battery_only_counts_while_discharging() {
        // level 1 -> 15 %.
        let low = Battery {
            level: 1,
            cable: false,
        };
        assert_eq!(
            icon_kind(&controller(Transport::Bluetooth, Some(low)), 20),
            IconKind::LowBattery
        );
        let charging = Battery {
            level: 1,
            cable: true,
        };
        assert_eq!(
            icon_kind(&controller(Transport::Usb, Some(charging)), 20),
            IconKind::Usb
        );
        // level 3 -> 35 %, above the threshold.
        let fine = Battery {
            level: 3,
            cable: false,
        };
        assert_eq!(
            icon_kind(&controller(Transport::Bluetooth, Some(fine)), 20),
            IconKind::Bluetooth
        );
    }

    #[test]
    fn tooltip_matches_the_prd_example() {
        let battery = Battery {
            level: 7,
            cable: false,
        };
        assert_eq!(
            tooltip(&controller(Transport::Bluetooth, Some(battery))),
            "DS4Tray · DS4 v2 · Bluetooth · 75%"
        );
        assert_eq!(tooltip(&Status::default()), "DS4Tray · No controller");
    }

    #[test]
    fn label_mentions_charging_and_limited_mode() {
        let mut status = controller(
            Transport::Usb,
            Some(Battery {
                level: 4,
                cable: true,
            }),
        );
        if let Some(c) = status.controller.as_mut() {
            c.degraded = true;
        }
        assert_eq!(
            menu_label(&status),
            "DS4 v2 · USB · 45% (charging) · limited mode"
        );
    }

    #[test]
    fn a_problem_wins_over_the_controller_in_text() {
        let status = Status {
            problem: Some(Problem::DriverMissing),
            ..controller(Transport::Usb, None)
        };
        assert_eq!(tooltip(&status), "DS4Tray · ViGEmBus is not installed");
        assert_eq!(menu_label(&status), "ViGEmBus is not installed");
    }

    #[test]
    fn toasts_get_the_first_line_of_an_error() {
        assert_eq!(
            first_line("TOML parse error at line 1\n  |\n1 | [general"),
            "TOML parse error at line 1"
        );
        assert_eq!(first_line("one line"), "one line");
        assert_eq!(first_line(""), "");
    }

    #[test]
    fn tooltip_is_cut_at_127_characters() {
        let status = Status {
            problem: Some(Problem::Hid("x".repeat(300))),
            ..Status::default()
        };
        assert_eq!(tooltip(&status).chars().count(), 127);
    }
}
