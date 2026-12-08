//! Client for the `HidHide` driver: whitelist our own program and hide the
//! physical DS4 from every other program (FR-10, ADR-0005).
//!
//! The control-device contract (IOCTL numbers, list format) is ported from
//! `HidHide` (`Shared/HidHideIoctlContract.h`, MIT); see `THIRD_PARTY_NOTICES.md`.
//! [`contract`] is pure and tested everywhere; the Win32 calls live in the
//! Windows-only [`Control`] and helper functions.

pub mod contract;
#[cfg(windows)]
#[allow(unsafe_code)]
mod win;

use std::io;

#[cfg(windows)]
pub use win::{Control, instance_id_from_interface, own_image_path};

/// Why a `HidHide` request failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The driver is not installed (its control device does not exist).
    #[error("HidHide is not installed")]
    NotInstalled,
    /// The control device refused us. It accepts one program at a time, so
    /// this usually means HidHide Configuration Client is open.
    #[error(
        "HidHide is in use by another program (close HidHide Configuration Client) or refused access"
    )]
    Busy,
    /// The installed driver does not know the session blacklist (releases up to
    /// at least v1.5.230).
    #[error("this HidHide version cannot hide devices for one session only")]
    Unsupported,
    /// Any other failure.
    #[error("HidHide request failed: {0}")]
    Io(#[from] io::Error),
}
