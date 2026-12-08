//! Session thread logic shared by the apps: read, parse, map, submit, rumble back.
//!
//! The hot path ([`session::run`]) allocates nothing per report, takes no
//! contended lock and uses no async runtime (AGENTS.md). Threads, config and the
//! controller manager arrive in later milestones.

pub mod config;
pub mod hide;
pub mod io;
pub mod manager;
pub mod metrics;
pub mod session;
pub mod statusfile;
// Win32 glue: the only `unsafe` in this crate (AGENTS.md).
#[cfg(windows)]
#[allow(unsafe_code)]
pub mod win32;

pub use config::{Config, ConfigError, Lightbar, Loaded, ProfileConfig};
pub use io::{IoError, ReportIo};
pub use manager::{
    Command, ControllerManager, ControllerStatus, DeviceSource, HidSource, ManagerParams, Notice,
    OpenedDevice, Problem, SourceFactory, Status, Timing, UiEvent, Waker, event_channel,
};
pub use metrics::{LatencySummary, LatencyWindow};
pub use session::{Controls, Scenario, SessionConfig, SessionError, SessionReport, run};
