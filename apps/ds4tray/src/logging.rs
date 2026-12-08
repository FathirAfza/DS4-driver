//! Rolling log file under `%LOCALAPPDATA%\DS4Tray\logs` (FR-13).

use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};

/// Days of logs kept.
const KEPT_FILES: usize = 7;

/// Starts logging to a daily file. Keep the returned guard alive until exit:
/// dropping it flushes the last lines. Returns `None` when the folder or file
/// cannot be created; the app then runs without a log.
pub fn init(dir: &Path) -> Option<WorkerGuard> {
    let appender = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("ds4tray")
        .filename_suffix("log")
        .max_log_files(KEPT_FILES)
        .build(dir)
        .ok()?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    tracing_subscriber::fmt()
        .with_writer(writer)
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .init();
    Some(guard)
}
