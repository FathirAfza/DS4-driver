//! Virtual pad backends behind the [`Backend`] and [`VirtualPad`] traits.
//!
//! [`NullBackend`] records what it is given (tests, `--backend null`);
//! `ViGEmBackend` (Windows only) creates a virtual Xbox 360 controller through
//! `ViGEmBus`. A future VIIPER backend plugs into the same traits (PLAN §4).
//!
//! This crate contains no `unsafe`: `vigem-client` wraps the IOCTLs itself.

mod null;
#[cfg(windows)]
mod vigem;

use ds4_map::{FeedbackMailbox, XState};

pub use null::{NullBackend, NullLog};
#[cfg(windows)]
pub use vigem::ViGEmBackend;

/// Why a backend call failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VpadError {
    /// The driver behind the backend is not installed (`ViGEmBus` missing).
    #[error("the virtual controller driver (ViGEmBus) is not installed")]
    BusNotFound,
    /// The backend could not create or reach the virtual controller.
    #[error("virtual controller unavailable: {0}")]
    Unavailable(String),
    /// Submitting a state failed.
    #[error("virtual controller update failed: {0}")]
    Update(String),
}

/// One virtual controller. Dropping it removes the controller from the system.
pub trait VirtualPad: Send {
    /// Submits the current controller state.
    ///
    /// # Errors
    ///
    /// Fails when the backend rejects the update, for example after the driver went away.
    fn update(&mut self, state: &XState) -> Result<(), VpadError>;
}

/// A source of virtual controllers.
pub trait Backend: Send + Sync {
    /// Short name for logs and config (`"vigem"`, `"null"`).
    fn name(&self) -> &'static str;

    /// Checks that the driver is reachable without creating a controller, so
    /// the app can tell the user about a missing driver at start (FR-14).
    ///
    /// # Errors
    ///
    /// [`VpadError::BusNotFound`] when the driver is missing, otherwise
    /// [`VpadError::Unavailable`].
    fn probe(&self) -> Result<(), VpadError> {
        Ok(())
    }

    /// Creates a virtual controller. Rumble requested by games is posted to
    /// `feedback`; the session reads the newest value from it.
    ///
    /// # Errors
    ///
    /// [`VpadError::BusNotFound`] when the driver is missing, otherwise
    /// [`VpadError::Unavailable`].
    fn connect_pad(&self, feedback: FeedbackMailbox) -> Result<Box<dyn VirtualPad>, VpadError>;
}
