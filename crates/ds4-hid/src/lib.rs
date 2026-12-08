//! DS4 device enumeration and HID read/write through `hidapi`.
//!
//! USB works since M2. M3 adds Bluetooth: [`Ds4Device::activate_bluetooth`]
//! switches the controller into full report mode, and output reports have a
//! fallback send method.

mod activation;
mod device;
mod entry;
mod filter;
mod stats;

pub use activation::{Activation, FeatureRead, OutputMethod};
pub use device::{Ds4Device, Ds4Hid, transport_from_report};
pub use entry::{Bus, DeviceEntry};
pub use filter::{DeviceFilter, PID_DS4_V1, PID_DS4_V2, PID_SONY_DONGLE, SONY_VID, parse_vid_pid};
pub use stats::{LinkMode, ReportCounters};

/// Errors from device access.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The underlying `hidapi` call failed.
    #[error("hid error: {0}")]
    Hid(#[from] hidapi::HidError),
    /// A report was written only partially.
    #[error("short write: sent {sent} of {expected} bytes")]
    ShortWrite {
        /// Bytes accepted by the driver.
        sent: usize,
        /// Bytes we tried to send.
        expected: usize,
    },
    /// The connection type (USB or Bluetooth) is not known yet.
    #[error("cannot tell whether the controller is on USB or Bluetooth")]
    UnknownTransport,
    /// A Bluetooth-only operation was called on another connection.
    #[error("this controller is not known to be on Bluetooth")]
    NotBluetooth,
    /// Reading a feature report failed with every buffer length we tried.
    #[error("feature report read failed: {0}")]
    Feature(String),
    /// The controller returned a report we could not accept.
    #[error("report rejected: {0}")]
    Report(#[from] ds4_proto::ParseError),
}
