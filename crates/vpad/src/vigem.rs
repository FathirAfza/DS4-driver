//! `ViGEmBus` backend: a virtual wired Xbox 360 controller through `vigem-client`.

use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ds4_map::{Feedback, FeedbackMailbox, XState};
use vigem_client::{Client, TargetId, XGamepad, Xbox360Wired};

use crate::{Backend, VirtualPad, VpadError};

/// How long dropping a pad waits for the rumble notification thread to end.
const NOTIFIER_JOIN_WAIT: Duration = Duration::from_secs(1);

/// Backend for `ViGEmBus` (v1.22.0 and compatible).
#[derive(Debug, Default, Clone, Copy)]
pub struct ViGEmBackend;

impl ViGEmBackend {
    /// Creates the backend. The driver is only contacted by `connect_pad`.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

fn to_vpad(err: vigem_client::Error) -> VpadError {
    match err {
        vigem_client::Error::BusNotFound => VpadError::BusNotFound,
        other => VpadError::Unavailable(other.to_string()),
    }
}

impl Backend for ViGEmBackend {
    fn name(&self) -> &'static str {
        "vigem"
    }

    fn probe(&self) -> Result<(), VpadError> {
        Client::connect().map(drop).map_err(to_vpad)
    }

    fn connect_pad(&self, feedback: FeedbackMailbox) -> Result<Box<dyn VirtualPad>, VpadError> {
        let client = Client::connect().map_err(to_vpad)?;
        let mut target = Xbox360Wired::new(client, TargetId::XBOX360_WIRED);
        target.plugin().map_err(to_vpad)?;
        target.wait_ready().map_err(to_vpad)?;
        let notification = target.request_notification().map_err(to_vpad)?;
        // The crate runs this thread; it ends when the target is unplugged.
        let notifier = notification.spawn_thread(move |_, n| {
            feedback.post(Feedback {
                large_motor: n.large_motor,
                small_motor: n.small_motor,
            });
        });
        Ok(Box::new(ViGEmPad {
            target: Some(target),
            notifier: Some(notifier),
        }))
    }
}

struct ViGEmPad {
    target: Option<Xbox360Wired<Client>>,
    notifier: Option<JoinHandle<()>>,
}

impl VirtualPad for ViGEmPad {
    fn update(&mut self, state: &XState) -> Result<(), VpadError> {
        let Some(target) = self.target.as_mut() else {
            return Err(VpadError::Update("controller already removed".to_owned()));
        };
        let report = XGamepad {
            buttons: vigem_client::XButtons(state.buttons.bits()),
            left_trigger: state.lt,
            right_trigger: state.rt,
            thumb_lx: state.lx,
            thumb_ly: state.ly,
            thumb_rx: state.rx,
            thumb_ry: state.ry,
        };
        target
            .update(&report)
            .map_err(|e| VpadError::Update(e.to_string()))
    }
}

impl Drop for ViGEmPad {
    fn drop(&mut self) {
        // Unplugging aborts the pending notification request, which ends the thread.
        drop(self.target.take());
        if let Some(handle) = self.notifier.take() {
            let deadline = Instant::now() + NOTIFIER_JOIN_WAIT;
            while !handle.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            // A thread that did not end in time is left behind rather than blocking shutdown.
            if handle.is_finished() {
                let _ = handle.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use ds4_map::XButtons;

    use super::*;

    #[test]
    fn button_bits_equal_the_vigem_constants() {
        for (ours, theirs) in [
            (XButtons::UP, vigem_client::XButtons::UP),
            (XButtons::DOWN, vigem_client::XButtons::DOWN),
            (XButtons::LEFT, vigem_client::XButtons::LEFT),
            (XButtons::RIGHT, vigem_client::XButtons::RIGHT),
            (XButtons::START, vigem_client::XButtons::START),
            (XButtons::BACK, vigem_client::XButtons::BACK),
            (XButtons::LTHUMB, vigem_client::XButtons::LTHUMB),
            (XButtons::RTHUMB, vigem_client::XButtons::RTHUMB),
            (XButtons::LB, vigem_client::XButtons::LB),
            (XButtons::RB, vigem_client::XButtons::RB),
            (XButtons::GUIDE, vigem_client::XButtons::GUIDE),
            (XButtons::A, vigem_client::XButtons::A),
            (XButtons::B, vigem_client::XButtons::B),
            (XButtons::X, vigem_client::XButtons::X),
            (XButtons::Y, vigem_client::XButtons::Y),
        ] {
            assert_eq!(ours.bits(), theirs);
        }
    }

    #[test]
    fn a_missing_driver_maps_to_bus_not_found() {
        assert_eq!(
            to_vpad(vigem_client::Error::BusNotFound),
            VpadError::BusNotFound
        );
        assert!(matches!(
            to_vpad(vigem_client::Error::NoFreeSlot),
            VpadError::Unavailable(_)
        ));
    }
}
