//! Input report parsing (USB `0x01`, Bluetooth `0x11`, minimal `0x01`).
//!
//! Layout (RESEARCH §6, cross-checked with SDL). `base` is 1 for USB and 3 for
//! Bluetooth, i.e. the offset of the 32-byte `common` block:
//!
//! | `common` offset | field |
//! |---|---|
//! | 0..4 | `lx, ly, rx, ry` |
//! | 4..7 | `buttons[3]` |
//! | 7, 8 | `l2, r2` |
//! | 9..11 | sensor timestamp (u16 LE) |
//! | 11 | temperature |
//! | 12..18 | gyro X, Y, Z (i16 LE) |
//! | 18..24 | accel X, Y, Z (i16 LE) |
//! | 24..29 | reserved |
//! | 29 | `status[0]`: battery level (low nibble), cable (bit 4) |
//! | 30, 31 | `status[1]`, reserved |
//!
//! After `common` comes the touch report count, then touch reports of 9 bytes:
//! `[timestamp][point 4 bytes][point 4 bytes]`, with a point being
//! `[contact][x low][x high | y low << 4][y high]`.

use crate::ParseError;
use crate::consts::{
    BT_HID_DATA_FLAG, BT_INPUT_ID, BT_INPUT_LEN, COMMON_LEN, CRC_SEED_INPUT, MINIMAL_INPUT_LEN,
    TOUCH_REPORT_LEN, USB_INPUT_ID, USB_INPUT_LEN,
};
use crate::crc::crc32_with_seed;
use crate::types::{BasicState, Battery, Buttons, Dpad, InputState, TouchPoint, Transport};

/// Result of parsing one input report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parsed {
    /// USB `0x01` (64 B) or Bluetooth `0x11` (78 B).
    Full(InputState),
    /// Short `0x01` report: sticks, buttons and triggers only.
    Minimal(BasicState),
}

/// Offset of the `common` block in a USB report (after the report ID).
const USB_BASE: usize = 1;
/// Offset of the `common` block in a Bluetooth report (ID + 2 header bytes).
const BT_BASE: usize = 3;
/// Offset of the CRC in a Bluetooth report.
const BT_CRC_OFFSET: usize = BT_INPUT_LEN - 4;

/// Parses one input report as read from the device (report ID included).
///
/// * USB `0x01`: 64 bytes or more is a full report, exactly 10 bytes is minimal.
/// * Bluetooth `0x11`: needs 78 bytes, the HID-data flag and a valid CRC.
/// * Bluetooth `0x01`: 10 bytes or more is a minimal report.
///
/// # Errors
///
/// Returns a [`ParseError`] for empty, short, unknown or corrupt reports.
pub fn parse_input(report: &[u8], transport: Transport) -> Result<Parsed, ParseError> {
    let Some(&id) = report.first() else {
        return Err(ParseError::TooShort(0));
    };
    let len = report.len();
    match (transport, id) {
        (Transport::Usb, USB_INPUT_ID) => {
            if len >= USB_INPUT_LEN {
                Ok(Parsed::Full(parse_full(report, USB_BASE)))
            } else if len == MINIMAL_INPUT_LEN {
                Ok(Parsed::Minimal(parse_basic(&report[USB_BASE..])))
            } else {
                Err(ParseError::TooShort(len))
            }
        }
        (Transport::Bluetooth, USB_INPUT_ID) => {
            if len >= MINIMAL_INPUT_LEN {
                Ok(Parsed::Minimal(parse_basic(&report[USB_BASE..])))
            } else {
                Err(ParseError::TooShort(len))
            }
        }
        (Transport::Bluetooth, BT_INPUT_ID) => {
            if len < BT_INPUT_LEN {
                return Err(ParseError::TooShort(len));
            }
            if report[1] & BT_HID_DATA_FLAG == 0 {
                return Err(ParseError::MissingHidFlag);
            }
            let stored = u32::from_le_bytes([
                report[BT_CRC_OFFSET],
                report[BT_CRC_OFFSET + 1],
                report[BT_CRC_OFFSET + 2],
                report[BT_CRC_OFFSET + 3],
            ]);
            let computed = crc32_with_seed(CRC_SEED_INPUT, &report[..BT_CRC_OFFSET]);
            if stored != computed {
                return Err(ParseError::BadCrc {
                    expected: computed,
                    actual: stored,
                });
            }
            Ok(Parsed::Full(parse_full(report, BT_BASE)))
        }
        _ => Err(ParseError::UnknownReportId(id)),
    }
}

/// Parses the first nine bytes of `bytes` (starting at `lx`).
/// The caller guarantees `bytes.len() >= 9`.
fn parse_basic(bytes: &[u8]) -> BasicState {
    BasicState {
        lx: bytes[0],
        ly: bytes[1],
        rx: bytes[2],
        ry: bytes[3],
        buttons: Buttons::from_raw(bytes[4], bytes[5], bytes[6]),
        dpad: Dpad::from_hat(bytes[4]),
        l2: bytes[7],
        r2: bytes[8],
        counter: bytes[6] >> 2,
    }
}

fn le_i16(bytes: &[u8], at: usize) -> i16 {
    i16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn parse_point(bytes: &[u8]) -> TouchPoint {
    TouchPoint {
        active: bytes[0] & 0x80 == 0,
        id: bytes[0] & 0x7F,
        x: u16::from(bytes[1]) | (u16::from(bytes[2] & 0x0F) << 8),
        y: u16::from(bytes[2] >> 4) | (u16::from(bytes[3]) << 4),
    }
}

/// Parses a full report whose `common` block starts at `base`.
/// The caller guarantees the report holds at least `base + 32 + 1 + 9` bytes.
fn parse_full(report: &[u8], base: usize) -> InputState {
    let common = &report[base..base + COMMON_LEN];
    let touch_count_at = base + COMMON_LEN;
    // First touch report: skip its timestamp byte, then two 4-byte points.
    let touch = &report[touch_count_at + 1 + 1..touch_count_at + 1 + TOUCH_REPORT_LEN];
    InputState {
        basic: parse_basic(common),
        timestamp: u16::from_le_bytes([common[9], common[10]]),
        temperature: common[11],
        gyro: [le_i16(common, 12), le_i16(common, 14), le_i16(common, 16)],
        accel: [le_i16(common, 18), le_i16(common, 20), le_i16(common, 22)],
        battery: Battery::from_status(common[29]),
        touch_report_count: report[touch_count_at],
        touch: [parse_point(&touch[0..4]), parse_point(&touch[4..8])],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consts::CRC_SEED_INPUT;

    /// Hand-written USB report. Every offset below is a literal on purpose:
    /// it must not depend on the constants used by the parser.
    fn usb_report() -> [u8; 64] {
        let mut r = [0u8; 64];
        r[0] = 0x01;
        r[1] = 10; // lx
        r[2] = 20; // ly
        r[3] = 30; // rx
        r[4] = 40; // ry
        r[5] = 0x22; // hat = 2 (east), bit 5 = cross
        r[6] = 0x05; // L1 + L2
        r[7] = 0x03 | (13 << 2); // PS + touchpad, counter 13
        r[8] = 0x80; // l2
        r[9] = 0xFF; // r2
        r[10] = 0x34; // timestamp low
        r[11] = 0x12; // timestamp high
        r[12] = 77; // temperature
        r[13..19].copy_from_slice(&[0xFE, 0xFF, 0x01, 0x00, 0x00, 0x80]); // gyro -2, 1, -32768
        r[19..25].copy_from_slice(&[0x10, 0x00, 0xF0, 0xFF, 0xFF, 0x7F]); // accel 16, -16, 32767
        r[30] = 0x10 | 0x0B; // status[0]: cable, level 11 (full)
        r[33] = 1; // touch report count
        r[34] = 0x99; // touch report timestamp (ignored)
        // point 0: id 5, active, x = 1000 (0x3E8), y = 500 (0x1F4)
        r[35] = 0x05;
        r[36] = 0xE8;
        r[37] = 0x03 | (0x4 << 4);
        r[38] = 0x1F;
        // point 1: released
        r[39] = 0x80;
        r
    }

    /// Re-frames the USB report as a Bluetooth `0x11` report with a valid CRC.
    fn bt_report_from(usb: &[u8; 64]) -> [u8; 78] {
        let mut r = [0u8; 78];
        r[0] = 0x11;
        r[1] = 0xC1; // HID data flag + something in the low bits
        r[2] = 0x00;
        r[3..35].copy_from_slice(&usb[1..33]); // common
        r[35..62].copy_from_slice(&usb[33..60]); // touch count + 3 reports
        let crc = crc32_with_seed(CRC_SEED_INPUT, &r[..74]);
        r[74..78].copy_from_slice(&crc.to_le_bytes());
        r
    }

    fn expect_full(parsed: Result<Parsed, ParseError>) -> InputState {
        match parsed {
            Ok(Parsed::Full(state)) => state,
            other => panic!("expected a full report, got {other:?}"),
        }
    }

    #[test]
    fn parses_every_field_of_a_usb_report() {
        let s = expect_full(parse_input(&usb_report(), Transport::Usb));
        assert_eq!(
            (s.basic.lx, s.basic.ly, s.basic.rx, s.basic.ry),
            (10, 20, 30, 40)
        );
        assert_eq!(s.basic.dpad, Dpad::East);
        assert_eq!(
            s.basic.buttons,
            Buttons::CROSS | Buttons::L1 | Buttons::L2 | Buttons::PS | Buttons::TOUCHPAD
        );
        assert_eq!(s.basic.counter, 13);
        assert_eq!((s.basic.l2, s.basic.r2), (0x80, 0xFF));
        assert_eq!(s.timestamp, 0x1234);
        assert_eq!(s.temperature, 77);
        assert_eq!(s.gyro, [-2, 1, i16::MIN]);
        assert_eq!(s.accel, [16, -16, i16::MAX]);
        assert!(s.battery.cable);
        assert_eq!(s.battery.level, 11);
        assert_eq!(s.touch_report_count, 1);
        assert_eq!(
            s.touch[0],
            TouchPoint {
                active: true,
                id: 5,
                x: 1000,
                y: 500
            }
        );
        assert!(!s.touch[1].active);
    }

    #[test]
    fn usb_and_bluetooth_layouts_agree() {
        let usb = usb_report();
        let from_usb = expect_full(parse_input(&usb, Transport::Usb));
        let from_bt = expect_full(parse_input(&bt_report_from(&usb), Transport::Bluetooth));
        assert_eq!(from_usb, from_bt);
    }

    #[test]
    fn each_button_bit_maps_to_one_button() {
        // (byte index in the USB report, mask, expected button)
        let table = [
            (5usize, 0x10u8, Buttons::SQUARE),
            (5, 0x20, Buttons::CROSS),
            (5, 0x40, Buttons::CIRCLE),
            (5, 0x80, Buttons::TRIANGLE),
            (6, 0x01, Buttons::L1),
            (6, 0x02, Buttons::R1),
            (6, 0x04, Buttons::L2),
            (6, 0x08, Buttons::R2),
            (6, 0x10, Buttons::SHARE),
            (6, 0x20, Buttons::OPTIONS),
            (6, 0x40, Buttons::L3),
            (6, 0x80, Buttons::R3),
            (7, 0x01, Buttons::PS),
            (7, 0x02, Buttons::TOUCHPAD),
        ];
        for (index, mask, expected) in table {
            let mut r = [0u8; 64];
            r[0] = 0x01;
            r[5] = 0x08; // hat neutral
            r[index] |= mask;
            let s = expect_full(parse_input(&r, Transport::Usb));
            assert_eq!(s.basic.buttons, expected, "byte {index} mask {mask:#x}");
        }
    }

    #[test]
    fn counter_bits_do_not_press_buttons() {
        let mut r = [0u8; 64];
        r[0] = 0x01;
        r[5] = 0x08;
        r[7] = 0xFC;
        let s = expect_full(parse_input(&r, Transport::Usb));
        assert_eq!(s.basic.buttons, Buttons::default());
        assert_eq!(s.basic.counter, 0x3F);
    }

    #[test]
    fn touch_decoding_edges() {
        let mut r = usb_report();
        // x = 0xABC, y = 0x123 -> bytes [0xBC, 0x3A, 0x12]
        r[35] = 0x7F; // id 127, active
        r[36] = 0xBC;
        r[37] = 0x0A | (0x3 << 4);
        r[38] = 0x12;
        let s = expect_full(parse_input(&r, Transport::Usb));
        assert_eq!(
            s.touch[0],
            TouchPoint {
                active: true,
                id: 127,
                x: 0xABC,
                y: 0x123
            }
        );
        r[35] = 0xFF; // bit 7 set: finger lifted
        let s = expect_full(parse_input(&r, Transport::Usb));
        assert!(!s.touch[0].active);
        assert_eq!(s.touch[0].id, 127);
    }

    #[test]
    fn minimal_reports() {
        let mut r = [0u8; 10];
        r[0] = 0x01;
        r[1..10].copy_from_slice(&[1, 2, 3, 4, 0x18, 0x01, 0x00, 5, 6]);
        for transport in [Transport::Usb, Transport::Bluetooth] {
            match parse_input(&r, transport) {
                Ok(Parsed::Minimal(b)) => {
                    assert_eq!((b.lx, b.ly, b.rx, b.ry), (1, 2, 3, 4));
                    assert_eq!(b.dpad, Dpad::Neutral);
                    // 0x18: hat nibble 8 (neutral) + square; 0x01: L1.
                    assert_eq!(b.buttons, Buttons::SQUARE | Buttons::L1);
                    assert_eq!((b.l2, b.r2), (5, 6));
                }
                other => panic!("expected minimal, got {other:?}"),
            }
        }
        // A Bluetooth minimal report may be longer than 10 bytes.
        let mut long = [0u8; 12];
        long[..10].copy_from_slice(&r);
        assert!(matches!(
            parse_input(&long, Transport::Bluetooth),
            Ok(Parsed::Minimal(_))
        ));
        // USB only accepts exactly 10 bytes as minimal.
        assert_eq!(
            parse_input(&long, Transport::Usb),
            Err(ParseError::TooShort(12))
        );
    }

    #[test]
    fn rejects_short_and_unknown_reports() {
        assert_eq!(
            parse_input(&[], Transport::Usb),
            Err(ParseError::TooShort(0))
        );
        assert_eq!(
            parse_input(&[0x01; 9], Transport::Usb),
            Err(ParseError::TooShort(9))
        );
        assert_eq!(
            parse_input(&[0x01; 9], Transport::Bluetooth),
            Err(ParseError::TooShort(9))
        );
        assert_eq!(
            parse_input(&[0x11; 77], Transport::Bluetooth),
            Err(ParseError::TooShort(77))
        );
        assert_eq!(
            parse_input(&[0x07; 64], Transport::Usb),
            Err(ParseError::UnknownReportId(7))
        );
        // 0x11 only exists on Bluetooth.
        assert_eq!(
            parse_input(&[0x11; 78], Transport::Usb),
            Err(ParseError::UnknownReportId(0x11))
        );
    }

    #[test]
    fn bluetooth_validates_flag_and_crc() {
        let good = bt_report_from(&usb_report());
        assert!(parse_input(&good, Transport::Bluetooth).is_ok());

        let mut no_flag = good;
        no_flag[1] &= 0x7F;
        assert_eq!(
            parse_input(&no_flag, Transport::Bluetooth),
            Err(ParseError::MissingHidFlag)
        );

        let mut corrupt = good;
        corrupt[10] ^= 0x01;
        match parse_input(&corrupt, Transport::Bluetooth) {
            Err(ParseError::BadCrc { expected, actual }) => assert_ne!(expected, actual),
            other => panic!("expected BadCrc, got {other:?}"),
        }

        let mut bad_crc_bytes = good;
        bad_crc_bytes[77] ^= 0xFF;
        assert!(matches!(
            parse_input(&bad_crc_bytes, Transport::Bluetooth),
            Err(ParseError::BadCrc { .. })
        ));
    }

    #[test]
    fn longer_bluetooth_reports_still_check_crc_at_byte_74() {
        let good = bt_report_from(&usb_report());
        let mut long = [0u8; 90];
        long[..78].copy_from_slice(&good);
        assert!(parse_input(&long, Transport::Bluetooth).is_ok());
    }
}
