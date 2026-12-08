//! DS4Tray settings window: a separate process so the tray stays small and the
//! window's memory is returned when it closes (ADR-0003).
//!
//! v0.1 shows the controller header only; the Lightbar card arrives in M7.
#![windows_subsystem = "windows"]

mod model;
mod ui;

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, anyhow};
use app_core::config::log_dir;
use app_core::win32::SingleInstance;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};

/// Mutex name: one settings window at a time (per Windows session).
const INSTANCE_MUTEX: &str = r"Local\DS4Tray-settings";
/// Days of logs kept.
const KEPT_FILES: usize = 7;

fn main() -> anyhow::Result<()> {
    // Keep the guard alive: dropping it at exit flushes the log.
    let _log_guard = log_dir().and_then(|dir| init_logging(&dir));
    std::panic::set_hook(Box::new(|info| tracing::error!("panic: {info}")));

    let Some(_instance) = SingleInstance::acquire(INSTANCE_MUTEX)
        .context("cannot create the single-instance mutex")?
    else {
        tracing::info!("the settings window is already open");
        return Ok(());
    };

    // ADR-0003: no fonts are bundled; Segoe UI ships with Windows 10 and 11.
    let font = load_system_font().inspect_err(|err| tracing::error!("{err:#}"))?;
    ui::run(font).map_err(|err| anyhow!("{err}"))
}

fn init_logging(dir: &std::path::Path) -> Option<WorkerGuard> {
    let appender = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("ds4tray-settings")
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

/// Reads Segoe UI from the Windows fonts folder.
fn load_system_font() -> anyhow::Result<Vec<u8>> {
    let windir = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
    let path = PathBuf::from(windir).join("Fonts").join("segoeui.ttf");
    fs::read(&path).with_context(|| format!("cannot read the font {}", path.display()))
}
