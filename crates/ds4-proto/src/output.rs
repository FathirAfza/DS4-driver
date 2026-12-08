//! Output report builder (rumble and lightbar).
//!
//! USB (32 B), offsets confirmed against SDL:
//! `[0]=0x05 [1]=valid_flag0 [2]=valid_flag1 [3]=reserved [4]=motor_right [5]=motor_left
//! [6..9]=RGB [9]=blink_on [10]=blink_off`, the rest zero.
//!
//! Bluetooth (78 B): `[0]=0x11 [1]=hw_control(0xC0) [2]=audio_control [3]=valid_flag0
//! [4]=valid_flag1 [5]=reserved [6]=motor_right [7]=motor_left [8..11]=RGB [11]=blink_on
//! [12]=blink_off`, zeros, then a CRC32 (seed `0xA2`) at `[74..78]`, little endian.
//!
//! `motor_right` is the small, light motor and `motor_left` the large, heavy one.

use crate::consts::{
    BT_HW_CONTROL, BT_OUTPUT_ID, BT_OUTPUT_LEN, CRC_SEED_OUTPUT, FLAG_BLINK, FLAG_LED, FLAG_MOTOR,
    USB_OUTPUT_ID, USB_OUTPUT_LEN,
};
use crate::crc::crc32_with_seed;
use crate::types::{OutputState, Transport};

/// Writes an output report into `buf` and returns the number of bytes to send
/// (32 for USB, 78 for Bluetooth). Bytes past that length are zeroed.
///
/// Every report sets all three valid flags (motors, lightbar, blink), so one
/// report fully describes the state. Whether a given clone tolerates this is
/// to be confirmed on hardware (M2/M3).
pub fn build_output(
    out: &OutputState,
    transport: Transport,
    buf: &mut [u8; BT_OUTPUT_LEN],
) -> usize {
    buf.fill(0);
    let flags = FLAG_MOTOR | FLAG_LED | FLAG_BLINK;
    match transport {
        Transport::Usb => {
            buf[0] = USB_OUTPUT_ID;
            buf[1] = flags;
            write_effects(&mut buf[4..11], *out);
            USB_OUTPUT_LEN
        }
        Transport::Bluetooth => {
            buf[0] = BT_OUTPUT_ID;
            buf[1] = BT_HW_CONTROL;
            buf[3] = flags;
            write_effects(&mut buf[6..13], *out);
            let crc_at = BT_OUTPUT_LEN - 4;
            let crc = crc32_with_seed(CRC_SEED_OUTPUT, &buf[..crc_at]);
            buf[crc_at..].copy_from_slice(&crc.to_le_bytes());
            BT_OUTPUT_LEN
        }
    }
}

/// `[motor_right, motor_left, r, g, b, blink_on, blink_off]`.
fn write_effects(dst: &mut [u8], out: OutputState) {
    dst[0] = out.motor_small;
    dst[1] = out.motor_large;
    dst[2] = out.led.r;
    dst[3] = out.led.g;
    dst[4] = out.led.b;
    dst[5] = out.blink_on;
    dst[6] = out.blink_off;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Rgb;

    fn sample() -> OutputState {
        OutputState {
            motor_large: 0xAA,
            motor_small: 0x55,
            led: Rgb { r: 1, g: 2, b: 3 },
            blink_on: 4,
            blink_off: 5,
        }
    }

    #[test]
    fn usb_layout() {
        let mut buf = [0xEE; 78];
        let len = build_output(&sample(), Transport::Usb, &mut buf);
        assert_eq!(len, 32);
        assert_eq!(buf[0], 0x05);
        assert_eq!(buf[1], 0x07, "valid_flag0: motor | led | blink");
        assert_eq!(buf[2], 0);
        assert_eq!(buf[3], 0);
        assert_eq!(buf[4], 0x55, "motor_right is the small motor");
        assert_eq!(buf[5], 0xAA, "motor_left is the large motor");
        assert_eq!(&buf[6..9], &[1, 2, 3]);
        assert_eq!((buf[9], buf[10]), (4, 5));
        assert!(
            buf[11..].iter().all(|&b| b == 0),
            "rest is zeroed, including stale bytes"
        );
    }

    #[test]
    fn bluetooth_layout_and_crc() {
        let mut buf = [0xEE; 78];
        let len = build_output(&sample(), Transport::Bluetooth, &mut buf);
        assert_eq!(len, 78);
        assert_eq!(buf[0], 0x11);
        assert_eq!(buf[1], 0xC0, "hw_control");
        assert_eq!(buf[2], 0, "audio_control");
        assert_eq!(buf[3], 0x07, "valid_flag0");
        assert_eq!((buf[4], buf[5]), (0, 0));
        assert_eq!(buf[6], 0x55);
        assert_eq!(buf[7], 0xAA);
        assert_eq!(&buf[8..11], &[1, 2, 3]);
        assert_eq!((buf[11], buf[12]), (4, 5));
        assert!(buf[13..74].iter().all(|&b| b == 0));

        // Recompute the CRC without going through the crate's own CRC helper.
        let mut crc = 0xFFFF_FFFF_u32;
        for &byte in std::iter::once(&0xA2u8).chain(&buf[..74]) {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        assert_eq!(buf[74..78], (!crc).to_le_bytes());
    }

    #[test]
    fn default_state_is_all_zero_payload() {
        let mut buf = [0u8; 78];
        build_output(&OutputState::default(), Transport::Usb, &mut buf);
        assert_eq!(&buf[4..11], &[0; 7]);
    }

    #[test]
    fn crc_changes_with_payload() {
        let mut a = [0u8; 78];
        let mut b = [0u8; 78];
        build_output(&sample(), Transport::Bluetooth, &mut a);
        let mut other = sample();
        other.led.g = 99;
        build_output(&other, Transport::Bluetooth, &mut b);
        assert_ne!(a[74..78], b[74..78]);
    }
}
