//! The Xbox 360 side of the mapping.

/// Xbox 360 button flags, packed the way XInput does it (`XINPUT_GAMEPAD_*`).
///
/// Values: Microsoft XInput documentation (`XINPUT_GAMEPAD`), plus `GUIDE`
/// (`0x0400`) as `ViGEmBus` defines it. `vpad` has a test that compares every
/// value with the `vigem-client` constants.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct XButtons(u16);

impl XButtons {
    /// No button.
    pub const NONE: Self = Self(0);
    /// D-pad up (`XINPUT_GAMEPAD_DPAD_UP`).
    pub const UP: Self = Self(0x0001);
    /// D-pad down.
    pub const DOWN: Self = Self(0x0002);
    /// D-pad left.
    pub const LEFT: Self = Self(0x0004);
    /// D-pad right.
    pub const RIGHT: Self = Self(0x0008);
    /// Start.
    pub const START: Self = Self(0x0010);
    /// Back.
    pub const BACK: Self = Self(0x0020);
    /// Left stick click.
    pub const LTHUMB: Self = Self(0x0040);
    /// Right stick click.
    pub const RTHUMB: Self = Self(0x0080);
    /// Left bumper.
    pub const LB: Self = Self(0x0100);
    /// Right bumper.
    pub const RB: Self = Self(0x0200);
    /// Guide (Xbox) button.
    pub const GUIDE: Self = Self(0x0400);
    /// A.
    pub const A: Self = Self(0x1000);
    /// B.
    pub const B: Self = Self(0x2000);
    /// X.
    pub const X: Self = Self(0x4000);
    /// Y.
    pub const Y: Self = Self(0x8000);

    /// Raw XInput bits.
    #[must_use]
    pub fn bits(self) -> u16 {
        self.0
    }

    /// Builds a value from raw XInput bits.
    #[must_use]
    pub fn from_bits(bits: u16) -> Self {
        Self(bits)
    }

    /// Returns true when every button in `other` is set.
    #[must_use]
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for XButtons {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl std::ops::BitOrAssign for XButtons {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// What a virtual Xbox 360 controller reports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct XState {
    /// Buttons and d-pad.
    pub buttons: XButtons,
    /// Left trigger, `0..=255`.
    pub lt: u8,
    /// Right trigger, `0..=255`.
    pub rt: u8,
    /// Left stick X, `-32768..=32767`, right is positive.
    pub lx: i16,
    /// Left stick Y, up is positive.
    pub ly: i16,
    /// Right stick X.
    pub rx: i16,
    /// Right stick Y, up is positive.
    pub ry: i16,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_bits_match_xinput() {
        // XINPUT_GAMEPAD_* values (Microsoft XInput docs); GUIDE per ViGEmBus.
        let table = [
            (XButtons::UP, 0x0001),
            (XButtons::DOWN, 0x0002),
            (XButtons::LEFT, 0x0004),
            (XButtons::RIGHT, 0x0008),
            (XButtons::START, 0x0010),
            (XButtons::BACK, 0x0020),
            (XButtons::LTHUMB, 0x0040),
            (XButtons::RTHUMB, 0x0080),
            (XButtons::LB, 0x0100),
            (XButtons::RB, 0x0200),
            (XButtons::GUIDE, 0x0400),
            (XButtons::A, 0x1000),
            (XButtons::B, 0x2000),
            (XButtons::X, 0x4000),
            (XButtons::Y, 0x8000),
        ];
        let mut all = 0u16;
        for (button, bits) in table {
            assert_eq!(button.bits(), bits);
            assert_eq!(all & bits, 0, "each flag is a separate bit");
            all |= bits;
        }
        assert_eq!(XButtons::NONE.bits(), 0);
    }

    #[test]
    fn contains_and_or() {
        let both = XButtons::A | XButtons::LB;
        assert!(both.contains(XButtons::A) && both.contains(XButtons::LB));
        assert!(!both.contains(XButtons::B));
        assert!(both.contains(XButtons::NONE));
        let mut grow = XButtons::NONE;
        grow |= XButtons::Y;
        assert_eq!(grow, XButtons::Y);
        assert_eq!(XButtons::from_bits(0x1000), XButtons::A);
    }
}
