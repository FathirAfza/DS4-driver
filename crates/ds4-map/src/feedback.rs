//! Rumble coming back from the game.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::profile::Profile;

/// Rumble the game asked for, as the virtual Xbox 360 pad reports it.
/// Defined here, not in `vpad`, so that no crate cycle appears (PLAN §4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Feedback {
    /// Large, low-frequency motor of the Xbox 360 pad.
    pub large_motor: u8,
    /// Small, high-frequency motor of the Xbox 360 pad.
    pub small_motor: u8,
}

impl Feedback {
    fn pack(self) -> u32 {
        u32::from(self.large_motor) | (u32::from(self.small_motor) << 8)
    }

    fn unpack(bits: u32) -> Self {
        let [large_motor, small_motor, ..] = bits.to_le_bytes();
        Self {
            large_motor,
            small_motor,
        }
    }
}

/// Latest-value-wins hand-off of [`Feedback`] from the backend's notification
/// thread to the session thread.
///
/// Rumble is state, not an event: only the newest value matters, and losing a
/// "motors off" message would leave the controller buzzing. A bounded channel
/// can drop exactly that message when full, so the value lives in one atomic
/// instead. No lock, no allocation after creation. Clones share the value.
#[derive(Debug, Clone, Default)]
pub struct FeedbackMailbox {
    cell: Arc<AtomicU32>,
}

impl FeedbackMailbox {
    /// Creates a mailbox holding "motors off".
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Stores the newest rumble request, replacing the previous one.
    pub fn post(&self, feedback: Feedback) {
        self.cell.store(feedback.pack(), Ordering::Release);
    }

    /// The newest rumble request.
    #[must_use]
    pub fn latest(&self) -> Feedback {
        Feedback::unpack(self.cell.load(Ordering::Acquire))
    }
}

/// Motor strengths for a DS4 output report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Motors {
    /// Heavy, low-frequency motor (`motor_left` in the DS4 report).
    pub large: u8,
    /// Light, high-frequency motor (`motor_right` in the DS4 report).
    pub small: u8,
}

/// Converts the game's rumble request to DS4 motor strengths, scaled by the
/// profile's `rumble_strength`. Xbox `large_motor` drives the DS4 large motor
/// and `small_motor` the small one (RESEARCH §6).
#[must_use]
pub fn rumble_to_output(fb: Feedback, profile: &Profile) -> Motors {
    let strength = if profile.rumble_strength.is_nan() {
        0.0
    } else {
        profile.rumble_strength.clamp(0.0, 1.0)
    };
    let scale = |v: u8| -> u8 {
        // The product is in 0.0..=255.0, so the cast cannot truncate or go negative.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let scaled = (f32::from(v) * strength).round() as u8;
        scaled
    };
    Motors {
        large: scale(fb.large_motor),
        small: scale(fb.small_motor),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(strength: f32) -> Profile {
        Profile {
            rumble_strength: strength,
            ..Profile::default()
        }
    }

    #[test]
    fn full_strength_passes_values_through() {
        let fb = Feedback {
            large_motor: 200,
            small_motor: 30,
        };
        assert_eq!(
            rumble_to_output(fb, &profile(1.0)),
            Motors {
                large: 200,
                small: 30
            }
        );
    }

    #[test]
    fn strength_scales_and_clamps() {
        let fb = Feedback {
            large_motor: 255,
            small_motor: 100,
        };
        assert_eq!(
            rumble_to_output(fb, &profile(0.5)),
            Motors {
                large: 128,
                small: 50
            }
        );
        assert_eq!(rumble_to_output(fb, &profile(0.0)), Motors::default());
        // Out of range strengths are clamped, never amplified past 255.
        assert_eq!(rumble_to_output(fb, &profile(7.0)).large, 255);
        assert_eq!(rumble_to_output(fb, &profile(-1.0)), Motors::default());
        assert_eq!(rumble_to_output(fb, &profile(f32::NAN)), Motors::default());
    }

    #[test]
    fn large_and_small_are_not_swapped() {
        let fb = Feedback {
            large_motor: 255,
            small_motor: 0,
        };
        let out = rumble_to_output(fb, &Profile::default());
        assert_eq!((out.large, out.small), (255, 0));
    }

    #[test]
    fn mailbox_keeps_the_latest_value_and_shares_between_clones() {
        let mailbox = FeedbackMailbox::new();
        assert_eq!(mailbox.latest(), Feedback::default());
        let writer = mailbox.clone();
        writer.post(Feedback {
            large_motor: 1,
            small_motor: 2,
        });
        writer.post(Feedback {
            large_motor: 250,
            small_motor: 7,
        });
        assert_eq!(
            mailbox.latest(),
            Feedback {
                large_motor: 250,
                small_motor: 7
            }
        );
        // "Motors off" is never lost.
        writer.post(Feedback::default());
        assert_eq!(mailbox.latest(), Feedback::default());
    }

    #[test]
    fn pack_round_trips_every_byte_pair_edge() {
        for (l, s) in [(0, 0), (255, 0), (0, 255), (255, 255), (1, 128)] {
            let fb = Feedback {
                large_motor: l,
                small_motor: s,
            };
            assert_eq!(Feedback::unpack(fb.pack()), fb);
        }
    }
}
