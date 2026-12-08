//! Plain data types shared by the parser and the report builder.
//!
//! Everything is `Copy` with fixed-size arrays so the hot path never allocates.

/// How the controller is connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    /// Wired, or through the Sony wireless adapter (USB report format).
    Usb,
    /// Bluetooth.
    Bluetooth,
}

/// Digital buttons, packed into one value. Bit positions are an internal
/// convention of this crate, not the wire layout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Buttons(u16);

impl Buttons {
    /// Square (`buttons[0]` bit 4).
    pub const SQUARE: Self = Self(1 << 0);
    /// Cross (`buttons[0]` bit 5).
    pub const CROSS: Self = Self(1 << 1);
    /// Circle (`buttons[0]` bit 6).
    pub const CIRCLE: Self = Self(1 << 2);
    /// Triangle (`buttons[0]` bit 7).
    pub const TRIANGLE: Self = Self(1 << 3);
    /// L1 (`buttons[1]` bit 0).
    pub const L1: Self = Self(1 << 4);
    /// R1 (`buttons[1]` bit 1).
    pub const R1: Self = Self(1 << 5);
    /// L2 digital bit (`buttons[1]` bit 2).
    pub const L2: Self = Self(1 << 6);
    /// R2 digital bit (`buttons[1]` bit 3).
    pub const R2: Self = Self(1 << 7);
    /// Share (`buttons[1]` bit 4).
    pub const SHARE: Self = Self(1 << 8);
    /// Options (`buttons[1]` bit 5).
    pub const OPTIONS: Self = Self(1 << 9);
    /// Left stick click (`buttons[1]` bit 6).
    pub const L3: Self = Self(1 << 10);
    /// Right stick click (`buttons[1]` bit 7).
    pub const R3: Self = Self(1 << 11);
    /// PS button (`buttons[2]` bit 0).
    pub const PS: Self = Self(1 << 12);
    /// Touchpad click (`buttons[2]` bit 1).
    pub const TOUCHPAD: Self = Self(1 << 13);

    /// Packs the three raw button bytes. The d-pad nibble and the 6-bit
    /// counter are not part of the result.
    #[must_use]
    pub fn from_raw(b0: u8, b1: u8, b2: u8) -> Self {
        Self(u16::from(b0 >> 4) | (u16::from(b1) << 4) | (u16::from(b2 & 0x03) << 12))
    }

    /// Raw packed bits.
    #[must_use]
    pub fn bits(self) -> u16 {
        self.0
    }

    /// Returns true when every button in `other` is pressed.
    #[must_use]
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for Buttons {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// D-pad direction decoded from the hat nibble.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Dpad {
    /// Hat value 0.
    North,
    /// Hat value 1.
    NorthEast,
    /// Hat value 2.
    East,
    /// Hat value 3.
    SouthEast,
    /// Hat value 4.
    South,
    /// Hat value 5.
    SouthWest,
    /// Hat value 6.
    West,
    /// Hat value 7.
    NorthWest,
    /// Hat value 8 and above: nothing pressed.
    #[default]
    Neutral,
}

impl Dpad {
    /// Decodes the hat nibble (`buttons[0]` low 4 bits): 0 is up, clockwise to 7, 8+ is neutral.
    #[must_use]
    pub fn from_hat(hat: u8) -> Self {
        match hat & 0x0F {
            0 => Self::North,
            1 => Self::NorthEast,
            2 => Self::East,
            3 => Self::SouthEast,
            4 => Self::South,
            5 => Self::SouthWest,
            6 => Self::West,
            7 => Self::NorthWest,
            _ => Self::Neutral,
        }
    }
}

/// Charge state derived from the status byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargeState {
    /// Running on battery.
    Discharging,
    /// Cable connected and charging.
    Charging,
    /// Cable connected and fully charged.
    Full,
    /// Cable connected but the level nibble is out of range.
    Unknown,
}

/// Battery information from `status[0]` (low nibble: level, bit 4: cable).
///
/// The percentage rule follows SDL: `level * 10 + 5`, capped at 100. It has not
/// been verified against a real controller yet (M2/M3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Battery {
    /// Raw level nibble, `0..=15`.
    pub level: u8,
    /// True when a USB cable is connected.
    pub cable: bool,
}

impl Battery {
    /// Decodes the `status[0]` byte.
    #[must_use]
    pub fn from_status(status: u8) -> Self {
        Self {
            level: status & 0x0F,
            cable: status & 0x10 != 0,
        }
    }

    /// Charge state.
    #[must_use]
    pub fn state(self) -> ChargeState {
        if !self.cable {
            ChargeState::Discharging
        } else if self.level <= 10 {
            ChargeState::Charging
        } else if self.level == 11 {
            ChargeState::Full
        } else {
            ChargeState::Unknown
        }
    }

    /// Battery percentage, or `None` when the level is not meaningful.
    #[must_use]
    pub fn percent(self) -> Option<u8> {
        match self.state() {
            ChargeState::Full => Some(100),
            ChargeState::Unknown => None,
            ChargeState::Discharging | ChargeState::Charging => {
                Some((self.level * 10 + 5).min(100))
            }
        }
    }
}

/// One finger on the touchpad (resolution about 1920 x 942).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TouchPoint {
    /// True while the finger touches the pad (contact byte bit 7 is clear).
    pub active: bool,
    /// Tracking ID, 7 bits.
    pub id: u8,
    /// Horizontal position, 12 bits.
    pub x: u16,
    /// Vertical position, 12 bits.
    pub y: u16,
}

/// The first nine bytes after the report ID: all that a minimal report carries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BasicState {
    /// Left stick X, `0..=255`, centre about 128.
    pub lx: u8,
    /// Left stick Y, `0..=255`, grows downwards.
    pub ly: u8,
    /// Right stick X.
    pub rx: u8,
    /// Right stick Y.
    pub ry: u8,
    /// Digital buttons.
    pub buttons: Buttons,
    /// D-pad.
    pub dpad: Dpad,
    /// L2 analog value.
    pub l2: u8,
    /// R2 analog value.
    pub r2: u8,
    /// Rolling 6-bit frame counter (`buttons[2]` bits 2..8).
    pub counter: u8,
}

/// Full input state of a USB `0x01` or Bluetooth `0x11` report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InputState {
    /// Sticks, buttons, triggers.
    pub basic: BasicState,
    /// Sensor timestamp (u16, little endian).
    pub timestamp: u16,
    /// Raw temperature byte.
    pub temperature: u8,
    /// Gyroscope X, Y, Z (raw, uncalibrated).
    pub gyro: [i16; 3],
    /// Accelerometer X, Y, Z (raw, uncalibrated).
    pub accel: [i16; 3],
    /// Battery and cable status.
    pub battery: Battery,
    /// Number of touch reports the controller packed into this report.
    pub touch_report_count: u8,
    /// The two points of the first touch report.
    pub touch: [TouchPoint; 2],
}

/// RGB colour for the lightbar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rgb {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

impl Rgb {
    /// Parses `RRGGBB` or `#RRGGBB` (hex digits in either case).
    /// Returns `None` for any other input.
    #[must_use]
    pub fn from_hex(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#').unwrap_or(text);
        // Reject non-hex characters up front: `from_str_radix` would accept a leading `+`.
        if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
        Some(Self {
            r: channel(0)?,
            g: channel(2)?,
            b: channel(4)?,
        })
    }
}

/// Everything we can ask a DS4 to do through an output report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OutputState {
    /// Heavy, low-frequency motor (`motor_left` in the report).
    pub motor_large: u8,
    /// Light, high-frequency motor (`motor_right` in the report).
    pub motor_small: u8,
    /// Lightbar colour.
    pub led: Rgb,
    /// Lightbar blink: on time. Zero together with `blink_off` means steady.
    pub blink_on: u8,
    /// Lightbar blink: off time.
    pub blink_off: u8,
    /// Bluetooth only: report interval put in the low bits of `hw_control`
    /// (`0xC0 | interval`). Only `0`, `1`, `2` and `4` ([`crate::consts::BT_INTERVALS`])
    /// are sent; any other value counts as `0`. Unverified on hardware, so
    /// nothing sets it outside the `ds4ctl rate` experiment (PRD D7).
    pub bt_interval: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_from_hex() {
        assert_eq!(
            Rgb::from_hex("#FF8000"),
            Some(Rgb {
                r: 255,
                g: 128,
                b: 0
            })
        );
        assert_eq!(
            Rgb::from_hex("00ff7f"),
            Some(Rgb {
                r: 0,
                g: 255,
                b: 127
            })
        );
        assert_eq!(
            Rgb::from_hex("#aBcDeF"),
            Some(Rgb {
                r: 0xAB,
                g: 0xCD,
                b: 0xEF
            })
        );
        for bad in [
            "", "#", "#FFF", "FF80000", "#GG0000", "+FFFFF", "#FF 000", "##FF0000", "ÿÿÿ",
        ] {
            assert_eq!(Rgb::from_hex(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn dpad_hat_values() {
        let expected = [
            Dpad::North,
            Dpad::NorthEast,
            Dpad::East,
            Dpad::SouthEast,
            Dpad::South,
            Dpad::SouthWest,
            Dpad::West,
            Dpad::NorthWest,
        ];
        for (hat, dir) in (0u8..).zip(expected) {
            assert_eq!(Dpad::from_hat(hat), dir);
        }
        for hat in 8..=15 {
            assert_eq!(Dpad::from_hat(hat), Dpad::Neutral);
        }
        // The upper nibble holds face buttons and must be ignored.
        assert_eq!(Dpad::from_hat(0xF3), Dpad::SouthEast);
    }

    #[test]
    fn battery_discharging() {
        let b = Battery::from_status(0x04);
        assert_eq!(b.state(), ChargeState::Discharging);
        assert_eq!(b.percent(), Some(45));
        assert_eq!(Battery::from_status(0x0F).percent(), Some(100));
        assert_eq!(Battery::from_status(0x00).percent(), Some(5));
    }

    #[test]
    fn battery_with_cable() {
        let charging = Battery::from_status(0x10 | 7);
        assert!(charging.cable);
        assert_eq!(charging.state(), ChargeState::Charging);
        assert_eq!(charging.percent(), Some(75));
        assert_eq!(Battery::from_status(0x10 | 0x0A).percent(), Some(100));
        let full = Battery::from_status(0x10 | 0x0B);
        assert_eq!(full.state(), ChargeState::Full);
        assert_eq!(full.percent(), Some(100));
        let odd = Battery::from_status(0x10 | 0x0C);
        assert_eq!(odd.state(), ChargeState::Unknown);
        assert_eq!(odd.percent(), None);
    }

    #[test]
    fn buttons_pack_each_bit_once() {
        let table = [
            ((0x10, 0, 0), Buttons::SQUARE),
            ((0x20, 0, 0), Buttons::CROSS),
            ((0x40, 0, 0), Buttons::CIRCLE),
            ((0x80, 0, 0), Buttons::TRIANGLE),
            ((0, 0x01, 0), Buttons::L1),
            ((0, 0x02, 0), Buttons::R1),
            ((0, 0x04, 0), Buttons::L2),
            ((0, 0x08, 0), Buttons::R2),
            ((0, 0x10, 0), Buttons::SHARE),
            ((0, 0x20, 0), Buttons::OPTIONS),
            ((0, 0x40, 0), Buttons::L3),
            ((0, 0x80, 0), Buttons::R3),
            ((0, 0, 0x01), Buttons::PS),
            ((0, 0, 0x02), Buttons::TOUCHPAD),
        ];
        for ((b0, b1, b2), expected) in table {
            assert_eq!(Buttons::from_raw(b0, b1, b2), expected);
        }
        // Hat nibble and counter bits never leak into the button set.
        assert_eq!(Buttons::from_raw(0x0F, 0, 0xFC), Buttons::default());
        let all = Buttons::from_raw(0xF0, 0xFF, 0x03);
        assert!(all.contains(Buttons::CROSS) && all.contains(Buttons::TOUCHPAD));
        assert_eq!(all.bits().count_ones(), 14);
    }
}
