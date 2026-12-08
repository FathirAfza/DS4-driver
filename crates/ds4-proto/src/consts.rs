//! Report IDs, sizes and CRC seeds.
//!
//! Every value here comes from `docs/RESEARCH.md` section 6 and was cross-checked
//! against the SDL `SDL_hidapi_ps4.c` driver (zlib) when M1 was written.

/// USB input report ID. RESEARCH §6, "Input report".
pub const USB_INPUT_ID: u8 = 0x01;
/// Size of a full USB input report: `[id][common 32][touch count][3 x 9][3]`.
pub const USB_INPUT_LEN: usize = 64;
/// Size of the minimal (non-enhanced) `0x01` report: `[id][9 bytes]`.
pub const MINIMAL_INPUT_LEN: usize = 10;

/// Bluetooth full input report ID. RESEARCH §6, "Input report".
pub const BT_INPUT_ID: u8 = 0x11;
/// Size of a full Bluetooth input report: `[id][2][common 32][touch count][4 x 9][2][crc 4]`.
pub const BT_INPUT_LEN: usize = 78;
/// Bit 7 of byte 1 of a Bluetooth `0x11` report: "HID data present" (SDL).
pub const BT_HID_DATA_FLAG: u8 = 0x80;

/// Size of the `common` input block that follows the report header.
pub const COMMON_LEN: usize = 32;
/// Size of one touch report: `[timestamp][point 4][point 4]`.
pub const TOUCH_REPORT_LEN: usize = 9;

/// USB output report ID.
pub const USB_OUTPUT_ID: u8 = 0x05;
/// Size of a USB output report.
pub const USB_OUTPUT_LEN: usize = 32;
/// Bluetooth output report ID (same as the input ID).
pub const BT_OUTPUT_ID: u8 = 0x11;
/// Size of a Bluetooth output report.
pub const BT_OUTPUT_LEN: usize = 78;
/// `hw_control` for Bluetooth output: HID + CRC flags. The low 6 bits carry the
/// report interval in SDL (`0xC0 | report_interval`); this is the value with
/// the interval left at zero, which is what DS4Tray sends unless told otherwise.
pub const BT_HW_CONTROL: u8 = 0xC0;
/// Report interval values that SDL (zlib, `SDL_hidapi_ps4.c`, read 8 Dec 2026)
/// accepts for `hw_control = 0xC0 | interval`: its default is 4 and its sensor
/// rate is `1000 / interval`, so the unit looks like milliseconds. `0` is "do
/// not set an interval" (our default). **Not verified on a controller yet**
/// (PRD D7): the effect is measured with `ds4ctl rate` before anything uses it.
pub const BT_INTERVALS: [u8; 4] = [0, 1, 2, 4];

/// `valid_flag0`: rumble motors are applied.
pub const FLAG_MOTOR: u8 = 0x01;
/// `valid_flag0`: lightbar colour is applied.
pub const FLAG_LED: u8 = 0x02;
/// `valid_flag0`: lightbar blink timing is applied.
pub const FLAG_BLINK: u8 = 0x04;

/// CRC seed for input reports (`0xA1`). RESEARCH §6, "CRC32 Bluetooth".
pub const CRC_SEED_INPUT: u8 = 0xA1;
/// CRC seed for output reports (`0xA2`).
pub const CRC_SEED_OUTPUT: u8 = 0xA2;
/// CRC seed for feature reports (`0xA3`).
pub const CRC_SEED_FEATURE: u8 = 0xA3;

/// USB calibration feature report ID and size. RESEARCH §6, "Feature report".
pub const USB_CALIBRATION_ID: u8 = 0x02;
/// Size of the USB calibration feature report.
pub const USB_CALIBRATION_LEN: usize = 37;
/// Bluetooth calibration feature report ID.
pub const BT_CALIBRATION_ID: u8 = 0x05;
/// Size of the Bluetooth calibration feature report.
pub const BT_CALIBRATION_LEN: usize = 41;
