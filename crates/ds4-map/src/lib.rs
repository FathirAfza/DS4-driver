//! Mapping from DS4 input state to Xbox 360 state: deadzone, remap, rumble scaling. Pure.
//!
//! Everything on the hot path (`map`, `rumble_to_output`) works on `Copy` values
//! and fixed-size arrays, so it never allocates and never locks.
#![forbid(unsafe_code)]

mod axis;
mod feedback;
mod map;
mod profile;
mod xstate;

pub use axis::{axis, stick, trigger};
pub use feedback::{Feedback, FeedbackMailbox, Motors, rumble_to_output};
pub use map::map;
pub use profile::{DS4_BUTTONS, Profile};
pub use xstate::{XButtons, XState};
