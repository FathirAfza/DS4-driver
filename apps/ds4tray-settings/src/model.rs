//! What the window says, decided without any UI code so it can be tested.

use app_core::statusfile::StatusFile;

/// The header of the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Header {
    /// No fresh `status.toml`: the tray is not running.
    TrayNotRunning,
    /// Something stops the app from working.
    Problem {
        /// What is wrong.
        what: String,
        /// What to do about it.
        next: &'static str,
    },
    /// The tray runs and no controller is connected.
    NoController,
    /// A controller is connected.
    Connected {
        /// Model or product name.
        name: String,
        /// `Bluetooth · charging` and similar, without the name.
        detail: String,
        /// Battery percentage, when known.
        battery: Option<u8>,
    },
}

/// Decides the header from the status file (`None`: missing) and the clock.
#[must_use]
pub fn header(file: Option<&StatusFile>, now_unix: u64) -> Header {
    let Some(file) = file.filter(|f| f.is_fresh(now_unix)) else {
        return Header::TrayNotRunning;
    };
    if let Some(what) = &file.problem {
        let next = if what.contains("ViGEmBus is not installed") {
            "Install ViGEmBus v1.22.0, then restart DS4Tray."
        } else {
            "Restart DS4Tray. The log folder has details (tray menu, Open log folder)."
        };
        return Header::Problem {
            what: what.clone(),
            next,
        };
    }
    let Some(c) = &file.controller else {
        return Header::NoController;
    };
    let mut parts = vec![c.connection.clone()];
    if let Some(p) = c.battery_percent {
        parts.push(format!("{p}%"));
    }
    if c.charging {
        parts.push("charging".to_owned());
    }
    if c.degraded {
        parts.push("limited mode".to_owned());
    }
    Header::Connected {
        name: c.name.clone(),
        detail: parts.join(" · "),
        battery: c.battery_percent,
    }
}

#[cfg(test)]
mod tests {
    use app_core::statusfile::ControllerInfo;

    use super::*;

    fn file(controller: Option<ControllerInfo>, problem: Option<&str>) -> StatusFile {
        StatusFile {
            updated_unix: 1000,
            controller,
            problem: problem.map(str::to_owned),
        }
    }

    fn pad() -> ControllerInfo {
        ControllerInfo {
            name: "DS4 v2".to_owned(),
            connection: "Bluetooth".to_owned(),
            battery_percent: Some(75),
            charging: false,
            degraded: false,
        }
    }

    #[test]
    fn a_missing_or_stale_file_means_the_tray_is_not_running() {
        assert_eq!(header(None, 1000), Header::TrayNotRunning);
        assert_eq!(
            header(Some(&file(Some(pad()), None)), 1100),
            Header::TrayNotRunning
        );
    }

    #[test]
    fn a_connected_controller_shows_name_and_details() {
        let h = header(Some(&file(Some(pad()), None)), 1005);
        assert_eq!(
            h,
            Header::Connected {
                name: "DS4 v2".to_owned(),
                detail: "Bluetooth · 75%".to_owned(),
                battery: Some(75),
            }
        );
    }

    #[test]
    fn charging_and_limited_mode_are_spelled_out() {
        let mut c = pad();
        c.charging = true;
        c.degraded = true;
        c.battery_percent = None;
        let Header::Connected {
            detail, battery, ..
        } = header(Some(&file(Some(c), None)), 1000)
        else {
            panic!("expected a connected header");
        };
        assert_eq!(detail, "Bluetooth · charging · limited mode");
        assert_eq!(battery, None);
    }

    #[test]
    fn no_controller_is_its_own_state() {
        assert_eq!(header(Some(&file(None, None)), 1000), Header::NoController);
    }

    #[test]
    fn a_missing_driver_says_what_to_install() {
        let h = header(Some(&file(None, Some("ViGEmBus is not installed"))), 1000);
        let Header::Problem { what, next } = h else {
            panic!("expected a problem");
        };
        assert_eq!(what, "ViGEmBus is not installed");
        assert!(next.contains("v1.22.0"));
    }

    #[test]
    fn any_other_problem_points_at_the_log() {
        let h = header(
            Some(&file(None, Some("cannot look for controllers: x"))),
            1000,
        );
        let Header::Problem { next, .. } = h else {
            panic!("expected a problem");
        };
        assert!(next.contains("log"));
    }
}
