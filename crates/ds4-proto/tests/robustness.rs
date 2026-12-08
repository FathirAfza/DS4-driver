//! Property tests: arbitrary bytes never panic, and built reports parse back.

use ds4_proto::{
    OutputState, Parsed, Rgb, Transport, build_output, crc32_with_seed, parse_calibration,
    parse_input,
};
use proptest::prelude::*;

fn transport() -> impl Strategy<Value = Transport> {
    prop_oneof![Just(Transport::Usb), Just(Transport::Bluetooth)]
}

proptest! {
    #[test]
    fn parse_input_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..=130), t in transport()) {
        let _ = parse_input(&bytes, t);
        let _ = parse_calibration(&bytes, t);
    }

    /// Random bodies behind a correct header and CRC always parse as full reports.
    #[test]
    fn valid_bluetooth_reports_parse(body in proptest::collection::vec(any::<u8>(), 74), flag_low in 0u8..0x80) {
        let mut report = [0u8; 78];
        report[..74].copy_from_slice(&body);
        report[0] = 0x11;
        report[1] = 0x80 | flag_low;
        let crc = crc32_with_seed(0xA1, &report[..74]);
        report[74..].copy_from_slice(&crc.to_le_bytes());
        prop_assert!(matches!(parse_input(&report, Transport::Bluetooth), Ok(Parsed::Full(_))));
    }

    /// Flipping any single bit after the report ID is detected (CRC32 catches all single-bit
    /// errors). The ID byte is excluded on purpose: `0x11 ^ 0x10 == 0x01`, which is a valid
    /// minimal report ID on Bluetooth, so that flip is legitimately accepted.
    #[test]
    fn single_bit_flip_is_rejected(body in proptest::collection::vec(any::<u8>(), 74), bit in 8usize..(78 * 8)) {
        let mut report = [0u8; 78];
        report[..74].copy_from_slice(&body);
        report[0] = 0x11;
        report[1] = 0x80;
        let crc = crc32_with_seed(0xA1, &report[..74]);
        report[74..].copy_from_slice(&crc.to_le_bytes());
        report[bit / 8] ^= 1 << (bit % 8);
        prop_assert!(parse_input(&report, Transport::Bluetooth).is_err());
    }

    #[test]
    fn built_output_has_expected_length_and_crc(
        large in any::<u8>(), small in any::<u8>(),
        r in any::<u8>(), g in any::<u8>(), b in any::<u8>(),
        on in any::<u8>(), off in any::<u8>(), interval in any::<u8>(),
    ) {
        let out = OutputState { motor_large: large, motor_small: small, led: Rgb { r, g, b }, blink_on: on, blink_off: off, bt_interval: interval };
        let mut buf = [0u8; 78];
        prop_assert_eq!(build_output(&out, Transport::Usb, &mut buf), 32);
        prop_assert_eq!(buf[0], 0x05);
        prop_assert_eq!(build_output(&out, Transport::Bluetooth, &mut buf), 78);
        prop_assert_eq!(buf[0], 0x11);
        prop_assert_eq!(buf[1] & 0xC0, 0xC0, "HID + CRC flags are always set");
        prop_assert!([0xC0, 0xC1, 0xC2, 0xC4].contains(&buf[1]));
        let stored = u32::from_le_bytes([buf[74], buf[75], buf[76], buf[77]]);
        prop_assert_eq!(stored, crc32_with_seed(0xA2, &buf[..74]));
    }
}
