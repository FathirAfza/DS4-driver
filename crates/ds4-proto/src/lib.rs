//! DS4 report parsing and building, CRC32 and calibration. Pure: no I/O, no OS APIs.
#![forbid(unsafe_code)]

mod calib;
pub mod consts;
mod crc;
mod input;
mod output;
mod types;

pub use calib::{CalibrationReport, parse_calibration};
pub use crc::crc32_with_seed;
pub use input::{Parsed, parse_input};
pub use output::build_output;
pub use types::{
    BasicState, Battery, Buttons, ChargeState, Dpad, InputState, OutputState, Rgb, TouchPoint,
    Transport,
};

/// Why a report was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ParseError {
    /// The report is shorter than the format requires (or empty, `0`).
    #[error("report too short: {0} bytes")]
    TooShort(usize),
    /// The report ID is not valid for this transport.
    #[error("unknown report id {0:#04x}")]
    UnknownReportId(u8),
    /// Bluetooth CRC mismatch. `expected` is the CRC we computed, `actual` the one in the report.
    #[error("bad CRC: computed {expected:#010x}, report has {actual:#010x}")]
    BadCrc {
        /// CRC computed over the report.
        expected: u32,
        /// CRC stored in the last four bytes of the report.
        actual: u32,
    },
    /// Bluetooth `0x11` report without the "HID data present" flag (byte 1, bit 7).
    #[error("bluetooth report has no HID data flag")]
    MissingHidFlag,
}
