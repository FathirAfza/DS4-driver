//! Tunable mapping settings. The defaults follow PLAN §5 and §6.

use ds4_proto::Buttons;

use crate::xstate::XButtons;

/// Every DS4 digital button that goes through the remap table, in table order.
/// The D-pad is handled separately and L2/R2 map from their analog values.
pub const DS4_BUTTONS: [Buttons; 14] = [
    Buttons::CROSS,
    Buttons::CIRCLE,
    Buttons::SQUARE,
    Buttons::TRIANGLE,
    Buttons::L1,
    Buttons::R1,
    Buttons::L2,
    Buttons::R2,
    Buttons::SHARE,
    Buttons::OPTIONS,
    Buttons::L3,
    Buttons::R3,
    Buttons::PS,
    Buttons::TOUCHPAD,
];

/// Default targets for [`DS4_BUTTONS`] (PLAN §5). L2/R2 digital bits and the
/// touchpad click map to nothing: the triggers use the analog value, and the
/// touchpad click is free for a profile to assign.
const DEFAULT_TARGETS: [XButtons; 14] = [
    XButtons::A,
    XButtons::B,
    XButtons::X,
    XButtons::Y,
    XButtons::LB,
    XButtons::RB,
    XButtons::NONE,
    XButtons::NONE,
    XButtons::BACK,
    XButtons::START,
    XButtons::LTHUMB,
    XButtons::RTHUMB,
    XButtons::GUIDE,
    XButtons::NONE,
];

/// Settings for one profile (PLAN §6). Fixed size, so it is `Copy`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    /// Left stick radial deadzone, `0.0..1.0`.
    pub left_deadzone: f32,
    /// Right stick radial deadzone, `0.0..1.0`.
    pub right_deadzone: f32,
    /// Trigger linear deadzone, `0.0..1.0`.
    pub trigger_deadzone: f32,
    /// Rumble multiplier, `0.0..=1.0`.
    pub rumble_strength: f32,
    /// Xbox button each entry of [`DS4_BUTTONS`] produces. Prefer [`Profile::remap`] to change it.
    pub targets: [XButtons; 14],
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            left_deadzone: 0.08,
            right_deadzone: 0.08,
            trigger_deadzone: 0.02,
            rumble_strength: 1.0,
            targets: DEFAULT_TARGETS,
        }
    }
}

impl Profile {
    /// Makes pressing `from` produce `to` (use [`XButtons::NONE`] to disable it).
    /// Returns false when `from` is not a single DS4 button of [`DS4_BUTTONS`].
    pub fn remap(&mut self, from: Buttons, to: XButtons) -> bool {
        match DS4_BUTTONS.iter().position(|b| *b == from) {
            Some(i) => {
                self.targets[i] = to;
                true
            }
            None => false,
        }
    }

    /// The Xbox button that `from` produces, or `None` when `from` is not a DS4 button of the table.
    #[must_use]
    pub fn target_of(&self, from: Buttons) -> Option<XButtons> {
        DS4_BUTTONS
            .iter()
            .position(|b| *b == from)
            .map(|i| self.targets[i])
    }

    /// Pairs of (DS4 button, Xbox target) in table order.
    pub(crate) fn pairs(&self) -> impl Iterator<Item = (Buttons, XButtons)> + '_ {
        DS4_BUTTONS
            .iter()
            .copied()
            .zip(self.targets.iter().copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_follow_the_plan() {
        let p = Profile::default();
        assert!((p.left_deadzone - 0.08).abs() < f32::EPSILON);
        assert!((p.right_deadzone - 0.08).abs() < f32::EPSILON);
        assert!((p.trigger_deadzone - 0.02).abs() < f32::EPSILON);
        assert!((p.rumble_strength - 1.0).abs() < f32::EPSILON);
        // PLAN §5 table.
        for (from, to) in [
            (Buttons::CROSS, XButtons::A),
            (Buttons::CIRCLE, XButtons::B),
            (Buttons::SQUARE, XButtons::X),
            (Buttons::TRIANGLE, XButtons::Y),
            (Buttons::L1, XButtons::LB),
            (Buttons::R1, XButtons::RB),
            (Buttons::SHARE, XButtons::BACK),
            (Buttons::OPTIONS, XButtons::START),
            (Buttons::L3, XButtons::LTHUMB),
            (Buttons::R3, XButtons::RTHUMB),
            (Buttons::PS, XButtons::GUIDE),
            (Buttons::TOUCHPAD, XButtons::NONE),
        ] {
            assert_eq!(p.target_of(from), Some(to));
        }
        // The digital L2/R2 bits stay empty: the triggers are analog.
        assert_eq!(p.target_of(Buttons::L2), Some(XButtons::NONE));
        assert_eq!(p.target_of(Buttons::R2), Some(XButtons::NONE));
    }

    #[test]
    fn remap_changes_one_target_only() {
        let mut p = Profile::default();
        assert!(p.remap(Buttons::TOUCHPAD, XButtons::BACK));
        assert_eq!(p.target_of(Buttons::TOUCHPAD), Some(XButtons::BACK));
        assert_eq!(p.target_of(Buttons::SHARE), Some(XButtons::BACK));
        assert_eq!(p.target_of(Buttons::CROSS), Some(XButtons::A));
        // Combined or empty values are not single buttons.
        assert!(!p.remap(Buttons::CROSS | Buttons::CIRCLE, XButtons::A));
        assert!(!p.remap(Buttons::default(), XButtons::A));
        assert_eq!(p.target_of(Buttons::CROSS | Buttons::CIRCLE), None);
    }
}
