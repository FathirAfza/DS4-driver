//! DS4 device enumeration and HID read/write through `hidapi`.
//!
//! M2 scope: USB only. Bluetooth output and report activation arrive in M3, so
//! [`Ds4Device::send_output`] refuses Bluetooth for now.

mod device;
mod entry;
mod filter;

pub use device::{Ds4Device, Ds4Hid, prepare_output, transport_from_report};
pub use entry::{Bus, DeviceEntry};
pub use filter::{DeviceFilter, PID_DS4_V1, PID_DS4_V2, PID_SONY_DONGLE, SONY_VID, parse_vid_pid};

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
    /// Output over Bluetooth is not implemented yet (milestone M3).
    #[error("output over Bluetooth is not supported yet (planned for M3)")]
    BluetoothUnsupported,
    /// The controller returned a report we could not accept.
    #[error("report rejected: {0}")]
    Report(#[from] ds4_proto::ParseError),
}
