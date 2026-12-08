//! Calibration feature report (`0x02` on USB, `0x05` on Bluetooth).
//!
//! RESEARCH §6 only gives the report ID and size, so the payload is stored raw.
//! Decoding the IMU fields comes later, once their layout is confirmed.

use crate::ParseError;
use crate::consts::{
    BT_CALIBRATION_ID, BT_CALIBRATION_LEN, USB_CALIBRATION_ID, USB_CALIBRATION_LEN,
};
use crate::types::Transport;

/// A validated, raw calibration feature report (report ID included).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalibrationReport {
    transport: Transport,
    len: usize,
    bytes: [u8; BT_CALIBRATION_LEN],
}

impl CalibrationReport {
    /// Transport the report was read over.
    #[must_use]
    pub fn transport(&self) -> Transport {
        self.transport
    }

    /// The raw report, report ID included (37 bytes on USB, 41 on Bluetooth).
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

/// Validates a calibration feature report and keeps its raw bytes.
///
/// The Bluetooth CRC (seed `0xA3`) is not checked here yet.
///
/// # Errors
///
/// Returns [`ParseError::TooShort`] or [`ParseError::UnknownReportId`].
pub fn parse_calibration(
    report: &[u8],
    transport: Transport,
) -> Result<CalibrationReport, ParseError> {
    let Some(&id) = report.first() else {
        return Err(ParseError::TooShort(0));
    };
    let (expected_id, len) = match transport {
        Transport::Usb => (USB_CALIBRATION_ID, USB_CALIBRATION_LEN),
        Transport::Bluetooth => (BT_CALIBRATION_ID, BT_CALIBRATION_LEN),
    };
    if id != expected_id {
        return Err(ParseError::UnknownReportId(id));
    }
    if report.len() < len {
        return Err(ParseError::TooShort(report.len()));
    }
    let mut bytes = [0u8; BT_CALIBRATION_LEN];
    bytes[..len].copy_from_slice(&report[..len]);
    Ok(CalibrationReport {
        transport,
        len,
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usb_keeps_37_raw_bytes() {
        let mut r = [0u8; 40];
        r[0] = 0x02;
        r[1] = 7;
        r[36] = 9;
        r[37] = 0xEE; // beyond the documented size, dropped
        let c = parse_calibration(&r, Transport::Usb).unwrap();
        assert_eq!(c.as_bytes().len(), 37);
        assert_eq!(c.as_bytes(), &r[..37]);
        assert_eq!(c.transport(), Transport::Usb);
    }

    #[test]
    fn bluetooth_keeps_41_raw_bytes() {
        let mut r = [3u8; 41];
        r[0] = 0x05;
        let c = parse_calibration(&r, Transport::Bluetooth).unwrap();
        assert_eq!(c.as_bytes(), &r[..]);
    }

    #[test]
    fn rejects_wrong_id_and_short_reports() {
        assert_eq!(
            parse_calibration(&[], Transport::Usb),
            Err(ParseError::TooShort(0))
        );
        assert_eq!(
            parse_calibration(&[0x05; 41], Transport::Usb),
            Err(ParseError::UnknownReportId(0x05))
        );
        assert_eq!(
            parse_calibration(&[0x02; 41], Transport::Bluetooth),
            Err(ParseError::UnknownReportId(0x02))
        );
        let mut short = [0u8; 36];
        short[0] = 0x02;
        assert_eq!(
            parse_calibration(&short, Transport::Usb),
            Err(ParseError::TooShort(36))
        );
        let mut short_bt = [0u8; 40];
        short_bt[0] = 0x05;
        assert_eq!(
            parse_calibration(&short_bt, Transport::Bluetooth),
            Err(ParseError::TooShort(40))
        );
    }
}
