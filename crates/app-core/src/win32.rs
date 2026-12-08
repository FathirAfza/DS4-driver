//! Small Win32 helpers. Every `unsafe` block says why it is sound.

use std::io;
use std::ptr;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::Threading::CreateMutexW;

/// Holds the named mutex that makes the app single-instance (FR-12). The mutex
/// is released when this value is dropped or the process ends.
#[derive(Debug)]
pub struct SingleInstance {
    handle: HANDLE,
}

// SAFETY: a mutex HANDLE is just an identifier of a kernel object; any thread
// may close it, and this type only ever closes it (in `drop`).
unsafe impl Send for SingleInstance {}

impl SingleInstance {
    /// Takes the mutex called `name`. Returns `Ok(None)` when another instance
    /// already holds it. Use a `Local\` prefix to limit it to the current session.
    ///
    /// # Errors
    ///
    /// The OS error when the mutex cannot be created at all.
    pub fn acquire(name: &str) -> io::Result<Option<Self>> {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `wide` is NUL-terminated and outlives the call; null security
        // attributes mean "default", and `0` means we do not ask for initial ownership.
        let handle = unsafe { CreateMutexW(ptr::null(), 0, wide.as_ptr()) };
        // Read the error right away: nothing else may call Win32 in between.
        let err = io::Error::last_os_error();
        if handle.is_null() {
            return Err(err);
        }
        if err.raw_os_error() == i32::try_from(ERROR_ALREADY_EXISTS).ok() {
            // SAFETY: `handle` is a valid handle we just received and own.
            unsafe { CloseHandle(handle) };
            return Ok(None);
        }
        Ok(Some(Self { handle }))
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        // SAFETY: `handle` is valid and owned by this value; it is closed once, here.
        unsafe { CloseHandle(self.handle) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_holder_of_a_name_is_refused() {
        let name = format!(r"Local\DS4Tray-test-{}", std::process::id());
        let first = SingleInstance::acquire(&name).unwrap();
        assert!(first.is_some());
        assert!(SingleInstance::acquire(&name).unwrap().is_none());
        drop(first);
        assert!(
            SingleInstance::acquire(&name).unwrap().is_some(),
            "the name is free again once the first holder is gone"
        );
    }
}
