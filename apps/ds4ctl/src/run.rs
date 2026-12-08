//! `ds4ctl run`: the whole pipeline without a tray (PLAN M4, headless).
//!
//! Reads the controller, presents it as a virtual Xbox 360 pad, passes game
//! rumble back, and logs latency statistics at debug level every 10 seconds.
//! Ctrl+C stops rumble, restores the lightbar and removes the virtual pad.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use app_core::{Controls, Scenario, SessionConfig, SessionError, run as run_session};
use clap::ValueEnum;
use ds4_hid::DeviceFilter;
use ds4_map::{Feedback, FeedbackMailbox};
use ds4_proto::Rgb;
use vpad::{Backend, NullBackend, VpadError};

use crate::commands::{idle_output, open, prepare};

/// Backend choice on the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum BackendArg {
    /// A virtual Xbox 360 controller through `ViGEmBus`.
    Vigem,
    /// No virtual controller; only measures and logs.
    Null,
}

/// Scenario label for the latency log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ScenarioArg {
    /// Just input; nothing else is going on.
    Idle,
    /// A game or tester rumbles the controller continuously (you start it).
    Rumble,
    /// `ds4ctl` cycles the lightbar colour about ten times a second.
    Lightbar,
    /// Worst case for output writes: `ds4ctl` flips rumble and lightbar every
    /// 2 ms, so the session writes as often as its 5 ms limit allows. The
    /// controller buzzes and flashes; hold it loosely.
    Stress,
}

/// Log verbosity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum LogArg {
    /// Errors only.
    Error,
    /// Warnings and errors.
    Warn,
    /// Normal progress.
    Info,
    /// Includes the latency statistics.
    Debug,
}

impl From<ScenarioArg> for Scenario {
    fn from(arg: ScenarioArg) -> Self {
        match arg {
            ScenarioArg::Idle => Self::Idle,
            ScenarioArg::Rumble => Self::Rumble,
            ScenarioArg::Lightbar => Self::Lightbar,
            ScenarioArg::Stress => Self::Stress,
        }
    }
}

fn level(arg: LogArg) -> tracing::Level {
    match arg {
        LogArg::Error => tracing::Level::ERROR,
        LogArg::Warn => tracing::Level::WARN,
        LogArg::Info => tracing::Level::INFO,
        LogArg::Debug => tracing::Level::DEBUG,
    }
}

/// Dim colours for the `lightbar` scenario (kept low so it is easy on the eyes).
const LIGHTBAR_CYCLE: [Rgb; 6] = [
    Rgb { r: 64, g: 0, b: 0 },
    Rgb { r: 64, g: 64, b: 0 },
    Rgb { r: 0, g: 64, b: 0 },
    Rgb { r: 0, g: 64, b: 64 },
    Rgb { r: 0, g: 0, b: 64 },
    Rgb { r: 64, g: 0, b: 64 },
];
const LIGHTBAR_STEP: Duration = Duration::from_millis(100);
/// How often the `stress` scenario flips rumble and colour.
const STRESS_STEP: Duration = Duration::from_millis(2);

/// Starts the thread that drives the `lightbar` and `stress` scenarios.
fn spawn_driver(
    scenario: ScenarioArg,
    controls: &Arc<Controls>,
    mailbox: &FeedbackMailbox,
) -> Option<thread::JoinHandle<()>> {
    let controls = Arc::clone(controls);
    match scenario {
        ScenarioArg::Idle | ScenarioArg::Rumble => None,
        ScenarioArg::Lightbar => Some(thread::spawn(move || {
            for colour in LIGHTBAR_CYCLE.iter().cycle() {
                if controls.stop_requested() {
                    break;
                }
                controls.set_led(*colour);
                thread::sleep(LIGHTBAR_STEP);
            }
        })),
        ScenarioArg::Stress => {
            let mailbox = mailbox.clone();
            Some(thread::spawn(move || {
                let colours = [Rgb { r: 64, g: 0, b: 0 }, Rgb { r: 0, g: 0, b: 64 }];
                let mut on = false;
                while !controls.stop_requested() {
                    on = !on;
                    mailbox.post(Feedback {
                        large_motor: if on { 255 } else { 0 },
                        small_motor: if on { 0 } else { 255 },
                    });
                    controls.set_led(colours[usize::from(on)]);
                    thread::sleep(STRESS_STEP);
                }
                // The session restores the controller; make sure the game-side value is quiet.
                mailbox.post(Feedback::default());
            }))
        }
    }
}

pub fn run(
    filter: &DeviceFilter,
    index: usize,
    backend: BackendArg,
    scenario: ScenarioArg,
    log: LogArg,
) -> Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(level(log))
        .with_target(false)
        .with_writer(std::io::stderr)
        .init();

    let (mut dev, entry) = open(filter, index)?;
    eprintln!(
        "opened {}",
        entry.product.as_deref().unwrap_or("controller")
    );
    let initial = idle_output();
    prepare(&mut dev, initial)?;
    let transport = dev
        .transport()
        .ok_or_else(|| anyhow!("cannot tell whether the controller is on USB or Bluetooth"))?;

    let backend: Box<dyn Backend> = match backend {
        BackendArg::Vigem => Box::new(vpad::ViGEmBackend::new()),
        BackendArg::Null => Box::new(NullBackend::new()),
    };
    let mailbox = FeedbackMailbox::new();
    let mut pad = backend.connect_pad(mailbox.clone()).map_err(|e| match e {
        VpadError::BusNotFound => anyhow!(
            "ViGEmBus is not installed. Install ViGEmBus v1.22.0 (see docs/HARDWARE_TEST.md, Tes 10), \
             or try `--backend null`"
        ),
        other => anyhow!(other),
    })?;
    eprintln!(
        "{} backend ready ({transport:?}); press Ctrl+C to stop",
        backend.name()
    );

    let controls = Arc::new(Controls::new(initial.led));
    {
        let controls = Arc::clone(&controls);
        ctrlc::set_handler(move || controls.request_stop())
            .context("cannot install Ctrl+C handler")?;
    }
    let cycler = spawn_driver(scenario, &controls, &mailbox);

    let cfg = SessionConfig {
        scenario: scenario.into(),
        shutdown_led: initial.led,
        ..SessionConfig::default()
    };
    let result = run_session(&mut dev, transport, &mut *pad, &mailbox, &controls, &cfg);

    // Whatever ended the session: stop the helper, then remove the virtual pad.
    controls.request_stop();
    if let Some(handle) = cycler {
        let _ = handle.join();
    }
    drop(pad);

    match result {
        Ok(report) => {
            eprintln!(
                "stopped: {} | submitted {} states, {} pad errors, {} refused output reports",
                report.counters.summary(),
                report.submitted,
                report.pad_errors,
                report.write_errors
            );
            Ok(())
        }
        Err(err @ (SessionError::Read(_) | SessionError::Silent(_))) => {
            Err(anyhow!(err).context("the controller went away"))
        }
        Err(err) => Err(anyhow!(err)),
    }
}
