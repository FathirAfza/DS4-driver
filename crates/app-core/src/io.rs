//! What a session needs from a controller, so tests can replay captures.

use ds4_hid::Ds4Device;
use ds4_proto::OutputState;

/// A failed read or write on the controller (the underlying error, boxed so
/// that fakes in tests can use their own).
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct IoError(pub Box<dyn std::error::Error + Send + Sync>);

impl IoError {
    /// Wraps any error.
    pub fn new(err: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self(Box::new(err))
    }
}

/// Raw report I/O for one controller.
pub trait ReportIo {
    /// Reads one input report into `buf`. Returns the byte count, `0` on timeout.
    ///
    /// # Errors
    ///
    /// Fails when the controller is gone or the read fails.
    fn read(&mut self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, IoError>;

    /// Sends rumble and lightbar state.
    ///
    /// # Errors
    ///
    /// Fails when the report cannot be written.
    fn write_output(&mut self, out: &OutputState) -> Result<(), IoError>;
}

impl ReportIo for Box<dyn ReportIo + Send> {
    fn read(&mut self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, IoError> {
        (**self).read(buf, timeout_ms)
    }

    fn write_output(&mut self, out: &OutputState) -> Result<(), IoError> {
        (**self).write_output(out)
    }
}

impl ReportIo for Ds4Device {
    fn read(&mut self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, IoError> {
        self.read_input(buf, timeout_ms).map_err(IoError::new)
    }

    fn write_output(&mut self, out: &OutputState) -> Result<(), IoError> {
        self.send_output(out).map_err(IoError::new)
    }
}
