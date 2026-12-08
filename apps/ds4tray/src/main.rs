//! DS4Tray: system tray app that exposes a DualShock 4 as a virtual Xbox 360 pad.
#![windows_subsystem = "windows"]

mod app;
mod icons;
mod logging;
mod notify;
mod view;

use anyhow::Context;
use app_core::config::{config_path, log_dir};
use app_core::hide::{self, Hider};
use app_core::win32::SingleInstance;
use app_core::{Config, ControllerManager, DeviceSource, HidSource, ManagerParams, Timing};
use vpad::{Backend, NullBackend, ViGEmBackend};

/// Mutex name for the single-instance check (per Windows session).
const INSTANCE_MUTEX: &str = r"Local\DS4Tray-single-instance";

fn main() -> anyhow::Result<()> {
    // Keep the guard alive: dropping it at exit flushes the log.
    let _log_guard = log_dir().and_then(|dir| logging::init(&dir));
    let journal = hide::journal_path();
    install_panic_hook(journal.clone());

    let _instance = match SingleInstance::acquire(INSTANCE_MUTEX) {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            tracing::info!("another instance is already running");
            notify::toast("DS4Tray", "DS4Tray is already running (check the tray).");
            // The toast thread needs a moment before the process ends.
            std::thread::sleep(std::time::Duration::from_millis(800));
            return Ok(());
        }
        Err(err) => return Err(err).context("cannot create the single-instance mutex"),
    };

    let config_path = config_path();
    let (config, config_warning) = match &config_path {
        Some(path) => {
            let loaded = Config::load_or_default(path);
            if !path.exists()
                && let Err(err) = loaded.config.save(path)
            {
                tracing::warn!("cannot write the default config: {err}");
            }
            (loaded.config, loaded.warning)
        }
        None => (Config::default(), None),
    };
    tracing::info!("DS4Tray {} starting", env!("CARGO_PKG_VERSION"));

    let event_loop = app::new_event_loop()?;
    let wake = app::waker(event_loop.create_proxy());
    let (events_tx, events) = app_core::event_channel();
    let extra: Vec<(u16, u16)> = config
        .devices
        .allow
        .iter()
        .map(|d| (d.vid, d.pid))
        .collect();
    let manager = ControllerManager::spawn(ManagerParams {
        backend: make_backend(&config.general.backend),
        source: Box::new(move || {
            HidSource::new(extra)
                .map(|s| Box::new(s) as Box<dyn DeviceSource>)
                .map_err(|e| e.to_string())
        }),
        config: config.clone(),
        events: events_tx,
        wake,
        timing: Timing::default(),
        status_file: app_core::statusfile::status_path(),
        hider: Some(Hider::new(
            Box::new(hide::Driver),
            journal,
            hide::own_image_path(),
        )),
    })
    .context("cannot start the controller manager")?;

    app::run(
        event_loop,
        app::Startup {
            manager,
            events,
            config,
            config_path,
            log_dir: log_dir(),
            config_warning,
        },
    )
}

/// Logs the panic, then makes the DS4 visible again if DS4Tray had put it on
/// HidHide's persistent blacklist (ADR-0005). Session entries need nothing:
/// the driver drops them when the process ends. If the panicking thread holds
/// HidHide's control device this fails, and the next start recovers instead.
fn install_panic_hook(journal: Option<std::path::PathBuf>) {
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("panic: {info}");
        if let Some(path) = &journal {
            match hide::restore_from_journal(&mut hide::Driver, path) {
                Ok(0) => {}
                Ok(n) => tracing::info!("panic: made {n} hidden device(s) visible again"),
                Err(err) => {
                    tracing::error!("panic: could not unhide the DS4 ({err}); the next start will");
                }
            }
        }
    }));
}

fn make_backend(name: &str) -> Box<dyn Backend> {
    match name {
        "null" => Box::new(NullBackend::new()),
        "vigem" => Box::new(ViGEmBackend::new()),
        other => {
            tracing::warn!("unknown backend {other:?}; using vigem");
            Box::new(ViGEmBackend::new())
        }
    }
}
