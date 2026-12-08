//! A backend that records instead of creating a controller.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ds4_map::{Feedback, FeedbackMailbox, XState};

use crate::{Backend, VirtualPad, VpadError};

#[derive(Default)]
struct Recorded {
    last: Option<XState>,
    all: Vec<XState>,
}

struct Shared {
    /// Keep every state (tests). Off, only the count and the last state are kept,
    /// so a long `ds4ctl run --backend null` does not grow without bound.
    keep_all: bool,
    submitted: AtomicU64,
    recorded: Mutex<Recorded>,
    mailbox: Mutex<Option<FeedbackMailbox>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic in another thread must not hide what was recorded.
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Read side of a [`NullBackend`]: what its pads received. Clones share the data.
#[derive(Clone)]
pub struct NullLog {
    shared: Arc<Shared>,
}

impl NullLog {
    /// Number of states submitted so far.
    #[must_use]
    pub fn submitted(&self) -> u64 {
        self.shared.submitted.load(Ordering::Acquire)
    }

    /// The most recent state.
    #[must_use]
    pub fn last(&self) -> Option<XState> {
        lock(&self.shared.recorded).last
    }

    /// Every state submitted (empty unless the backend was created with [`NullBackend::recording`]).
    #[must_use]
    pub fn states(&self) -> Vec<XState> {
        lock(&self.shared.recorded).all.clone()
    }

    /// Pretends a game asked for rumble. Returns false while no pad is connected.
    pub fn post_feedback(&self, feedback: Feedback) -> bool {
        match &*lock(&self.shared.mailbox) {
            Some(mailbox) => {
                mailbox.post(feedback);
                true
            }
            None => false,
        }
    }
}

/// Backend for tests and dry runs: pads just remember what they are given.
pub struct NullBackend {
    shared: Arc<Shared>,
}

impl NullBackend {
    fn with(keep_all: bool) -> Self {
        Self {
            shared: Arc::new(Shared {
                keep_all,
                submitted: AtomicU64::new(0),
                recorded: Mutex::new(Recorded::default()),
                mailbox: Mutex::new(None),
            }),
        }
    }

    /// Counts submissions and remembers the last state only.
    #[must_use]
    pub fn new() -> Self {
        Self::with(false)
    }

    /// Also keeps every submitted state, for assertions in tests.
    #[must_use]
    pub fn recording() -> Self {
        Self::with(true)
    }

    /// A handle to read what the pads received.
    #[must_use]
    pub fn log(&self) -> NullLog {
        NullLog {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl Default for NullBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Backend for NullBackend {
    fn name(&self) -> &'static str {
        "null"
    }

    fn connect_pad(&self, feedback: FeedbackMailbox) -> Result<Box<dyn VirtualPad>, VpadError> {
        *lock(&self.shared.mailbox) = Some(feedback);
        Ok(Box::new(NullPad {
            shared: Arc::clone(&self.shared),
        }))
    }
}

struct NullPad {
    shared: Arc<Shared>,
}

impl VirtualPad for NullPad {
    fn update(&mut self, state: &XState) -> Result<(), VpadError> {
        self.shared.submitted.fetch_add(1, Ordering::AcqRel);
        let mut recorded = lock(&self.shared.recorded);
        recorded.last = Some(*state);
        if self.shared.keep_all {
            recorded.all.push(*state);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use ds4_map::XButtons;

    use super::*;

    fn state(lx: i16) -> XState {
        XState {
            buttons: XButtons::A,
            lx,
            ..XState::default()
        }
    }

    #[test]
    fn recording_backend_keeps_every_state_in_order() {
        let backend = NullBackend::recording();
        let log = backend.log();
        let mut pad = backend.connect_pad(FeedbackMailbox::new()).unwrap();
        for lx in [1, 2, 3] {
            pad.update(&state(lx)).unwrap();
        }
        assert_eq!(log.submitted(), 3);
        assert_eq!(log.last(), Some(state(3)));
        assert_eq!(log.states(), vec![state(1), state(2), state(3)]);
    }

    #[test]
    fn plain_backend_keeps_only_the_last_state() {
        let backend = NullBackend::new();
        let log = backend.log();
        let mut pad = backend.connect_pad(FeedbackMailbox::new()).unwrap();
        pad.update(&state(1)).unwrap();
        pad.update(&state(2)).unwrap();
        assert_eq!(log.submitted(), 2);
        assert_eq!(log.last(), Some(state(2)));
        assert_eq!(log.states().len(), 0);
        assert_eq!(backend.name(), "null");
    }

    #[test]
    fn feedback_reaches_the_mailbox_given_to_connect() {
        let backend = NullBackend::new();
        let log = backend.log();
        let rumble = Feedback {
            large_motor: 200,
            small_motor: 10,
        };
        assert!(!log.post_feedback(rumble), "no pad yet");
        let mailbox = FeedbackMailbox::new();
        let _pad = backend.connect_pad(mailbox.clone()).unwrap();
        assert!(log.post_feedback(rumble));
        assert_eq!(mailbox.latest(), rumble);
    }
}
