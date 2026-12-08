//! `status.toml`: what the tray tells the settings window about the controller.
//!
//! The settings window is a separate process (ADR-0003), so the tray writes this
//! small file whenever the status changes and at least every
//! [`HEARTBEAT`]; the window reads it twice a second. No socket, no pipe.
//! A file older than [`STALE_AFTER`] means the tray is gone.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ds4_proto::{Battery, ChargeState, Transport};
use serde::{Deserialize, Serialize};

use crate::manager::{ControllerStatus, Status};

/// The tray rewrites the file at least this often while it runs.
pub const HEARTBEAT: Duration = Duration::from_secs(10);
/// A file this old is not trusted: the tray probably crashed.
pub const STALE_AFTER: Duration = Duration::from_secs(30);

/// The connected controller, in plain values for the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControllerInfo {
    /// Model or product name.
    pub name: String,
    /// `"USB"` or `"Bluetooth"`.
    pub connection: String,
    /// Battery percentage, when known.
    pub battery_percent: Option<u8>,
    /// True while a cable charges it (or it is full on the cable).
    pub charging: bool,
    /// True when only minimal reports arrive (FR-03).
    pub degraded: bool,
}

/// The whole file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StatusFile {
    /// When the tray wrote this, seconds since the Unix epoch.
    pub updated_unix: u64,
    /// The connected controller, if any.
    pub controller: Option<ControllerInfo>,
    /// Why nothing works, if something does not.
    pub problem: Option<String>,
}

impl From<&ControllerStatus> for ControllerInfo {
    fn from(c: &ControllerStatus) -> Self {
        Self {
            name: c.name.clone(),
            connection: match c.transport {
                Transport::Usb => "USB",
                Transport::Bluetooth => "Bluetooth",
            }
            .to_owned(),
            battery_percent: c.battery.and_then(Battery::percent),
            charging: c
                .battery
                .is_some_and(|b| matches!(b.state(), ChargeState::Charging | ChargeState::Full)),
            degraded: c.degraded,
        }
    }
}

impl StatusFile {
    /// Builds the file content for `status`, stamped `now_unix`.
    #[must_use]
    pub fn from_status(status: &Status, now_unix: u64) -> Self {
        Self {
            updated_unix: now_unix,
            controller: status.controller.as_ref().map(ControllerInfo::from),
            problem: status.problem.as_ref().map(ToString::to_string),
        }
    }

    /// True when the file is recent enough to describe a running tray.
    #[must_use]
    pub fn is_fresh(&self, now_unix: u64) -> bool {
        now_unix.saturating_sub(self.updated_unix) <= STALE_AFTER.as_secs()
    }

    /// Reads the file. `None` when it is missing or unreadable (tray not running).
    #[must_use]
    pub fn read(path: &Path) -> Option<Self> {
        toml::from_str(&fs::read_to_string(path).ok()?).ok()
    }

    /// Writes the file through a temporary file, so a reader never sees half of it.
    ///
    /// # Errors
    ///
    /// I/O or serialisation failures.
    pub fn write(&self, path: &Path) -> io::Result<()> {
        let text = toml::to_string(self).map_err(io::Error::other)?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, path)
    }
}

/// Seconds since the Unix epoch (0 if the clock is before it).
#[must_use]
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `%LOCALAPPDATA%\DS4Tray\status.toml`, or `None` when `%LOCALAPPDATA%` is not set.
#[must_use]
pub fn status_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty())?;
    Some(PathBuf::from(base).join("DS4Tray").join("status.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manager::Problem;

    fn status(battery: Option<Battery>) -> Status {
        Status {
            controller: Some(ControllerStatus {
                name: "DS4 v2".to_owned(),
                transport: Transport::Bluetooth,
                battery,
                degraded: false,
            }),
            problem: None,
            hide: crate::hide::HideState::Disabled,
        }
    }

    #[test]
    fn controller_values_are_plain() {
        let file = StatusFile::from_status(
            &status(Some(Battery {
                level: 7,
                cable: false,
            })),
            100,
        );
        let c = file.controller.unwrap();
        assert_eq!(c.name, "DS4 v2");
        assert_eq!(c.connection, "Bluetooth");
        assert_eq!(c.battery_percent, Some(75));
        assert!(!c.charging);
    }

    #[test]
    fn a_cable_means_charging() {
        let file = StatusFile::from_status(
            &status(Some(Battery {
                level: 4,
                cable: true,
            })),
            0,
        );
        assert!(file.controller.unwrap().charging);
    }

    #[test]
    fn a_problem_is_written_as_text() {
        let s = Status {
            controller: None,
            problem: Some(Problem::DriverMissing),
            hide: crate::hide::HideState::Disabled,
        };
        let file = StatusFile::from_status(&s, 0);
        assert_eq!(file.problem.as_deref(), Some("ViGEmBus is not installed"));
        assert!(file.controller.is_none());
    }

    #[test]
    fn freshness_has_a_limit() {
        let file = StatusFile {
            updated_unix: 1000,
            ..StatusFile::default()
        };
        assert!(file.is_fresh(1000));
        assert!(file.is_fresh(1030));
        assert!(!file.is_fresh(1031));
        // A clock that went backwards must not make the file look ancient.
        assert!(file.is_fresh(900));
    }

    #[test]
    fn write_then_read_round_trips() {
        let dir = std::env::temp_dir().join(format!("ds4tray-status-test-{}", std::process::id()));
        let path = dir.join("status.toml");
        let file = StatusFile::from_status(&status(None), 42);
        file.write(&path).unwrap();
        assert_eq!(StatusFile::read(&path), Some(file));
        assert!(!path.with_extension("toml.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(StatusFile::read(&path), None);
    }
}
