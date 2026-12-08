//! The mapping itself: DS4 `BasicState` to Xbox 360 `XState`.

use ds4_proto::{BasicState, Dpad};

use crate::axis::{stick, trigger};
use crate::profile::Profile;
use crate::xstate::{XButtons, XState};

/// D-pad hat to Xbox d-pad flags (diagonals press two directions).
fn dpad_buttons(dpad: Dpad) -> XButtons {
    match dpad {
        Dpad::North => XButtons::UP,
        Dpad::NorthEast => XButtons::UP | XButtons::RIGHT,
        Dpad::East => XButtons::RIGHT,
        Dpad::SouthEast => XButtons::DOWN | XButtons::RIGHT,
        Dpad::South => XButtons::DOWN,
        Dpad::SouthWest => XButtons::DOWN | XButtons::LEFT,
        Dpad::West => XButtons::LEFT,
        Dpad::NorthWest => XButtons::UP | XButtons::LEFT,
        Dpad::Neutral => XButtons::NONE,
    }
}

/// Maps one DS4 input to the Xbox 360 state described by `profile`.
///
/// Takes a [`BasicState`], the part every report carries, so full and minimal
/// Bluetooth reports go through the same code. No allocation.
#[must_use]
pub fn map(input: &BasicState, profile: &Profile) -> XState {
    let mut buttons = dpad_buttons(input.dpad);
    for (from, to) in profile.pairs() {
        if input.buttons.contains(from) {
            buttons |= to;
        }
    }
    let (lx, ly) = stick(input.lx, input.ly, profile.left_deadzone);
    let (rx, ry) = stick(input.rx, input.ry, profile.right_deadzone);
    XState {
        buttons,
        lt: trigger(input.l2, profile.trigger_deadzone),
        rt: trigger(input.r2, profile.trigger_deadzone),
        lx,
        ly,
        rx,
        ry,
    }
}

#[cfg(test)]
mod tests {
    use ds4_proto::Buttons;

    use super::*;

    /// A resting controller: sticks centred, nothing pressed.
    fn rest() -> BasicState {
        BasicState {
            lx: 128,
            ly: 128,
            rx: 128,
            ry: 128,
            ..BasicState::default()
        }
    }

    #[test]
    fn rest_maps_to_nothing() {
        assert_eq!(map(&rest(), &Profile::default()), XState::default());
    }

    #[test]
    fn every_button_maps_per_the_plan_table() {
        let p = Profile::default();
        for (ds4, xbox) in [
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
        ] {
            let state = map(
                &BasicState {
                    buttons: ds4,
                    ..rest()
                },
                &p,
            );
            assert_eq!(state.buttons, xbox, "{ds4:?}");
        }
    }

    #[test]
    fn touchpad_click_and_digital_triggers_do_nothing_by_default() {
        let p = Profile::default();
        let state = map(
            &BasicState {
                buttons: Buttons::TOUCHPAD | Buttons::L2 | Buttons::R2,
                ..rest()
            },
            &p,
        );
        assert_eq!(state.buttons, XButtons::NONE);
    }

    #[test]
    fn dpad_directions_including_diagonals() {
        let p = Profile::default();
        let cases = [
            (Dpad::North, XButtons::UP),
            (Dpad::NorthEast, XButtons::UP | XButtons::RIGHT),
            (Dpad::East, XButtons::RIGHT),
            (Dpad::SouthEast, XButtons::DOWN | XButtons::RIGHT),
            (Dpad::South, XButtons::DOWN),
            (Dpad::SouthWest, XButtons::DOWN | XButtons::LEFT),
            (Dpad::West, XButtons::LEFT),
            (Dpad::NorthWest, XButtons::UP | XButtons::LEFT),
            (Dpad::Neutral, XButtons::NONE),
        ];
        for (dpad, expected) in cases {
            let state = map(&BasicState { dpad, ..rest() }, &p);
            assert_eq!(state.buttons, expected, "{dpad:?}");
        }
    }

    #[test]
    fn buttons_and_dpad_combine() {
        let state = map(
            &BasicState {
                buttons: Buttons::CROSS | Buttons::R1,
                dpad: Dpad::West,
                ..rest()
            },
            &Profile::default(),
        );
        assert_eq!(state.buttons, XButtons::A | XButtons::RB | XButtons::LEFT);
    }

    #[test]
    fn triggers_pass_through_analog() {
        let p = Profile {
            trigger_deadzone: 0.0,
            ..Profile::default()
        };
        let state = map(
            &BasicState {
                l2: 255,
                r2: 77,
                ..rest()
            },
            &p,
        );
        assert_eq!((state.lt, state.rt), (255, 77));
    }

    #[test]
    fn sticks_flip_y_and_keep_x() {
        let p = Profile {
            left_deadzone: 0.0,
            right_deadzone: 0.0,
            ..Profile::default()
        };
        // Left stick pushed right and up (DS4: y small = up); right stick left and down.
        let state = map(
            &BasicState {
                lx: 255,
                ly: 0,
                rx: 0,
                ry: 255,
                ..rest()
            },
            &p,
        );
        assert_eq!((state.lx, state.ly), (32767, 32767));
        assert_eq!((state.rx, state.ry), (-32768, -32767));
    }

    #[test]
    fn deadzone_is_per_stick() {
        let p = Profile {
            left_deadzone: 0.5,
            right_deadzone: 0.0,
            ..Profile::default()
        };
        let state = map(
            &BasicState {
                lx: 160,
                rx: 160,
                ..rest()
            },
            &p,
        );
        assert_eq!(state.lx, 0, "inside the left deadzone");
        assert!(state.rx > 0, "no right deadzone");
    }

    #[test]
    fn remapped_profile_is_used() {
        let mut p = Profile::default();
        assert!(p.remap(Buttons::TOUCHPAD, XButtons::BACK));
        let state = map(
            &BasicState {
                buttons: Buttons::TOUCHPAD,
                ..rest()
            },
            &p,
        );
        assert_eq!(state.buttons, XButtons::BACK);
    }
}
