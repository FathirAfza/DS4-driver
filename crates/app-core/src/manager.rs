//! `ControllerManager`: finds controllers, runs one session per controller on
//! its own thread, and tells the UI what is going on (PLAN §3).
//!
//! v0.1 drives one controller at a time. The UI never waits for this thread:
//! status goes out with `try_send` (a dropped status is re-sent on the next
//! tick because state, not events, is what the UI shows), and commands come in
//! over an unbounded channel so none are lost.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TrySendError, bounded, unbounded};
use ds4_hid::{DeviceFilter, Ds4Hid, LinkMode};
use ds4_map::FeedbackMailbox;
use ds4_proto::{Battery, OutputState, Rgb, Transport};
use vpad::{Backend, VpadError};

use crate::config::{Config, Lightbar};
use crate::hide::{HideState, Hider};
use crate::io::ReportIo;
use crate::session::{self, Controls, SessionConfig, SessionError, SessionReport};
use crate::statusfile::{HEARTBEAT, StatusFile, unix_now};

/// Capacity of the status channel to the UI.
const EVENT_QUEUE: usize = 32;
/// Colour the controller shows while it connects (its own idle blue, dimmed).
const CONNECT_LED: Rgb = Rgb { r: 0, g: 0, b: 64 };

/// Wakes the UI thread after an event was queued (`EventLoopProxy::send_event` in the tray).
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Builds a [`DeviceSource`] on the manager thread.
pub type SourceFactory = Box<dyn FnOnce() -> Result<Box<dyn DeviceSource>, String> + Send>;

/// A controller that is open and ready for a session.
pub struct OpenedDevice {
    /// Report I/O for the session thread.
    pub io: Box<dyn ReportIo + Send>,
    /// How the controller is connected.
    pub transport: Transport,
    /// Product name for the menu and tooltip.
    pub name: String,
    /// Device instance ID for `HidHide`, when Windows could tell. Identifies
    /// the user's hardware: never log it.
    pub instance_id: Option<String>,
}

/// Where controllers come from. [`HidSource`] is the real one; tests use fakes.
pub trait DeviceSource {
    /// Replaces the extra `VID:PID` pairs treated as DS4 (config `devices.allow`).
    fn set_allowed(&mut self, extra: &[(u16, u16)]);

    /// Looks for a controller and, when there is one, opens it (activating
    /// Bluetooth full report mode). `Ok(None)` means none is connected.
    ///
    /// # Errors
    ///
    /// A message when a controller is there but cannot be opened.
    fn connect(&mut self) -> Result<Option<OpenedDevice>, String>;
}

/// The real device source: `hidapi` enumeration plus the DS4 activation recipe.
pub struct HidSource {
    hid: Ds4Hid,
    filter: DeviceFilter,
}

impl HidSource {
    /// Initialises `hidapi`.
    ///
    /// # Errors
    ///
    /// Fails when `hidapi` cannot be initialised.
    pub fn new(extra: Vec<(u16, u16)>) -> Result<Self, ds4_hid::Error> {
        Ok(Self {
            hid: Ds4Hid::new()?,
            filter: DeviceFilter::new(extra),
        })
    }
}

impl DeviceSource for HidSource {
    fn set_allowed(&mut self, extra: &[(u16, u16)]) {
        self.filter = DeviceFilter::new(extra.to_vec());
    }

    fn connect(&mut self) -> Result<Option<OpenedDevice>, String> {
        self.hid.refresh().map_err(|e| e.to_string())?;
        let mut entries = self.hid.list(&self.filter, false);
        if entries.is_empty() {
            return Ok(None);
        }
        let entry = entries.swap_remove(0);
        let mut dev = self.hid.open(&entry).map_err(|e| {
            format!(
                "could not open the controller (is Steam, DS4Windows or HidHide in the way?): {e}"
            )
        })?;
        let transport = dev.resolve_transport(1000).map_err(|e| e.to_string())?;
        if transport == Transport::Bluetooth {
            let initial = OutputState {
                led: CONNECT_LED,
                ..OutputState::default()
            };
            let activation = dev
                .activate_bluetooth(&initial)
                .map_err(|e| e.to_string())?;
            for line in activation.summary() {
                tracing::debug!("bluetooth activation: {line}");
            }
            if activation.mode != Some(LinkMode::Full) {
                tracing::warn!("the controller did not enter full report mode; running degraded");
            }
        }
        Ok(Some(OpenedDevice {
            io: Box::new(dev),
            transport,
            name: display_name(entry.vid, entry.pid, entry.product.as_deref()),
            instance_id: instance_id(&entry),
        }))
    }
}

/// Sony's vendor ID and the DS4 product IDs (RESEARCH §6; AGENTS.md cheat sheet).
const SONY_VID: u16 = 0x054C;

/// Name for the menu and tooltip: the model for Sony IDs, the product string
/// for anything else (clones with their own VID/PID).
fn display_name(vid: u16, pid: u16, product: Option<&str>) -> String {
    match (vid, pid) {
        (SONY_VID, 0x05C4) => "DS4 v1".to_owned(),
        (SONY_VID, 0x09CC) => "DS4 v2".to_owned(),
        (SONY_VID, 0x0BA0) => "DS4 (wireless adapter)".to_owned(),
        _ => product.map_or_else(|| "DualShock 4".to_owned(), str::to_owned),
    }
}

#[cfg(windows)]
fn instance_id(entry: &ds4_hid::DeviceEntry) -> Option<String> {
    hidhide_client::instance_id_from_interface(&entry.interface_path())
        .inspect_err(|err| tracing::debug!("no device instance ID for HidHide: {err}"))
        .ok()
}

#[cfg(not(windows))]
fn instance_id(_entry: &ds4_hid::DeviceEntry) -> Option<String> {
    None
}

/// What the UI shows about the connected controller.
#[derive(Debug, Clone, PartialEq)]
pub struct ControllerStatus {
    /// Product name.
    pub name: String,
    /// USB or Bluetooth.
    pub transport: Transport,
    /// Battery and cable status, `None` until the first full report.
    pub battery: Option<Battery>,
    /// True when the controller only sends minimal reports (FR-03).
    pub degraded: bool,
}

/// Something that stops the app from working, for the error icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// `ViGEmBus` (or the chosen backend's driver) is not installed.
    DriverMissing,
    /// The backend failed for another reason.
    Backend(String),
    /// `hidapi` could not start, so no controller can be found.
    Hid(String),
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DriverMissing => f.write_str("ViGEmBus is not installed"),
            Self::Backend(msg) => write!(f, "virtual controller unavailable: {msg}"),
            Self::Hid(msg) => write!(f, "cannot look for controllers: {msg}"),
        }
    }
}

/// Everything the UI needs to draw the icon, tooltip and menu.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Status {
    /// The connected controller, if any.
    pub controller: Option<ControllerStatus>,
    /// The reason nothing works, if any.
    pub problem: Option<Problem>,
    /// Whether the physical controller is hidden from other programs.
    pub hide: HideState,
}

/// One-off things worth a notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// The backend driver is missing or broken (FR-14, US-6). Sent once per
    /// change of problem, not on every retry.
    BackendUnavailable(Problem),
    /// Hiding cannot work: `HidHide` is missing or switched off. Sent once per
    /// run for each of the two.
    Hide(HideState),
}

/// Messages from the manager to the UI.
#[derive(Debug, Clone, PartialEq)]
pub enum UiEvent {
    /// The state changed.
    Status(Status),
    /// Show a notification.
    Notice(Notice),
}

/// Messages from the UI to the manager.
#[derive(Debug)]
pub enum Command {
    /// A new config (profile switch, lightbar, reload). Applied to the running
    /// session at once; backend and device allow-list changes apply at the next connect.
    SetConfig(Box<Config>),
    /// Stop the session, unhide the controller, and end the manager thread.
    Shutdown,
}

/// How often the manager wakes up. Tests shorten it.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// Wake-up interval: reaps finished sessions and refreshes status.
    pub tick: Duration,
    /// Time between searches for a controller while none is connected (PLAN §3: 2 s).
    pub scan_interval: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            tick: Duration::from_millis(500),
            scan_interval: Duration::from_secs(2),
        }
    }
}

/// Everything [`ControllerManager::spawn`] needs.
pub struct ManagerParams {
    /// Virtual pad backend.
    pub backend: Box<dyn Backend>,
    /// Builds the device source on the manager thread (`hidapi` handles are
    /// not shared across threads). An error becomes [`Problem::Hid`].
    pub source: SourceFactory,
    /// The config at start.
    pub config: Config,
    /// Where status and notices go (`try_send`).
    pub events: Sender<UiEvent>,
    /// Called after an event was queued.
    pub wake: Waker,
    /// Wake-up intervals.
    pub timing: Timing,
    /// Where to publish `status.toml` for the settings window (`None`: nowhere).
    pub status_file: Option<PathBuf>,
    /// Hides the physical controller with `HidHide` (`None`: never hide).
    pub hider: Option<Hider>,
}

/// Creates the event channel the UI reads from.
#[must_use]
pub fn event_channel() -> (Sender<UiEvent>, Receiver<UiEvent>) {
    bounded(EVENT_QUEUE)
}

/// Handle to the manager thread. Dropping it stops the session cleanly: motors
/// off, lightbar back, virtual controller removed, thread joined.
pub struct ControllerManager {
    commands: Sender<Command>,
    handle: Option<JoinHandle<()>>,
}

impl ControllerManager {
    /// Starts the manager thread.
    ///
    /// # Errors
    ///
    /// Fails when the thread cannot be created.
    pub fn spawn(params: ManagerParams) -> io::Result<Self> {
        let (commands, command_rx) = unbounded();
        let handle = thread::Builder::new()
            .name("ds4-manager".to_owned())
            .spawn(move || Worker::new(params, command_rx).run())?;
        Ok(Self {
            commands,
            handle: Some(handle),
        })
    }

    /// Sends a command. Nothing happens once the thread has ended.
    pub fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }

    /// Stops everything and waits for the thread.
    pub fn shutdown(mut self) {
        self.stop();
    }

    fn stop(&mut self) {
        let _ = self.commands.send(Command::Shutdown);
        if let Some(handle) = self.handle.take()
            && handle.join().is_err()
        {
            tracing::error!("the controller manager thread panicked");
        }
    }
}

impl Drop for ControllerManager {
    fn drop(&mut self) {
        self.stop();
    }
}

type SessionHandle = JoinHandle<Result<SessionReport, SessionError>>;

struct Active {
    name: String,
    transport: Transport,
    controls: Arc<Controls>,
    handle: SessionHandle,
    /// What the lightbar was last set for, to avoid recomputing for nothing.
    led_key: Option<(Lightbar, Option<u8>)>,
    /// For hiding it with `HidHide`.
    instance_id: Option<String>,
}

struct Worker {
    backend: Box<dyn Backend>,
    source: Option<Box<dyn DeviceSource>>,
    config: Config,
    events: Sender<UiEvent>,
    wake: Waker,
    timing: Timing,
    commands: Receiver<Command>,
    active: Option<Active>,
    problem: Option<Problem>,
    last_scan: Option<Instant>,
    last_connect_error: Option<String>,
    /// The status the UI has, so that only changes are sent.
    sent: Option<Status>,
    init: Option<SourceFactory>,
    status_file: Option<PathBuf>,
    last_status_write: Option<Instant>,
    hider: Option<Hider>,
    last_hide_retry: Option<Instant>,
    /// Hide notices already shown this run.
    hide_noticed: Vec<HideState>,
}

impl Worker {
    fn new(params: ManagerParams, commands: Receiver<Command>) -> Self {
        Self {
            backend: params.backend,
            source: None,
            config: params.config,
            events: params.events,
            wake: params.wake,
            timing: params.timing,
            commands,
            active: None,
            problem: None,
            last_scan: None,
            last_connect_error: None,
            sent: None,
            init: Some(params.source),
            status_file: params.status_file,
            last_status_write: None,
            hider: params.hider,
            last_hide_retry: None,
            hide_noticed: Vec::new(),
        }
    }

    fn run(mut self) {
        match self.init.take().map(|make| make()) {
            Some(Ok(mut source)) => {
                source.set_allowed(&allowed(&self.config));
                self.source = Some(source);
            }
            Some(Err(message)) => {
                tracing::error!("cannot enumerate controllers: {message}");
                self.set_problem(Some(Problem::Hid(message)));
            }
            None => {}
        }
        if self.source.is_some() {
            self.check_backend();
        }
        if let Some(hider) = self.hider.as_mut() {
            hider.recover();
            if self.config.general.hide_physical {
                hider.enable();
            }
        }
        self.publish();

        loop {
            match self.commands.recv_timeout(self.timing.tick) {
                Ok(Command::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(Command::SetConfig(config)) => self.apply_config(*config),
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.tick();
        }
        self.stop_session();
        if let Some(hider) = self.hider.as_mut() {
            let _ = hider.unhide_all();
        }
        if let Some(path) = &self.status_file {
            let _ = std::fs::remove_file(path);
        }
    }

    fn tick(&mut self) {
        if self.active.as_ref().is_some_and(|a| a.handle.is_finished()) {
            self.finish_session();
        }
        if self
            .last_hide_retry
            .is_none_or(|t| t.elapsed() >= self.timing.scan_interval)
        {
            self.last_hide_retry = Some(Instant::now());
            if let Some(hider) = self.hider.as_mut() {
                hider.retry();
            }
        }
        if self.active.is_some() {
            self.refresh_lightbar();
        } else if self.source.is_some()
            && self
                .last_scan
                .is_none_or(|t| t.elapsed() >= self.timing.scan_interval)
        {
            self.last_scan = Some(Instant::now());
            self.try_connect();
        }
        self.publish();
    }

    fn apply_config(&mut self, mut config: Config) {
        config.sanitize();
        let hide_was = self.config.general.hide_physical;
        let hide_now = config.general.hide_physical;
        if let Some(source) = self.source.as_mut() {
            source.set_allowed(&allowed(&config));
        }
        self.config = config;
        if let Some(active) = self.active.as_mut() {
            active
                .controls
                .set_profile(self.config.active_profile().to_profile());
            active.led_key = None;
        }
        if hide_was != hide_now {
            self.apply_hide(hide_now);
        }
        self.refresh_lightbar();
        self.publish();
    }

    /// Switches hiding on (hide the connected controller) or off (unhide everything).
    fn apply_hide(&mut self, on: bool) {
        let id = self.active.as_ref().and_then(|a| a.instance_id.clone());
        let Some(hider) = self.hider.as_mut() else {
            return;
        };
        if on {
            hider.enable();
            if let Some(id) = id {
                hider.hide(&id);
            }
        } else {
            let _ = hider.unhide_all();
            // A new decision by the user: show the notices again if they apply.
            self.hide_noticed.clear();
        }
    }

    /// Probes the backend driver; sets or clears the problem and notifies once.
    fn check_backend(&mut self) {
        let found = match self.backend.probe() {
            Ok(()) => None,
            Err(VpadError::BusNotFound) => Some(Problem::DriverMissing),
            Err(other) => Some(Problem::Backend(other.to_string())),
        };
        self.set_problem(found);
    }

    fn set_problem(&mut self, problem: Option<Problem>) {
        if self.problem == problem {
            return;
        }
        if let Some(p) = &problem {
            tracing::warn!("problem: {p:?}");
            self.send(UiEvent::Notice(Notice::BackendUnavailable(p.clone())));
        } else {
            tracing::info!("the problem went away");
        }
        self.problem = problem;
    }

    fn try_connect(&mut self) {
        if self.problem.is_some() && !matches!(self.problem, Some(Problem::Hid(_))) {
            // Do not open and activate a controller we cannot present; look again at the driver.
            self.check_backend();
            if self.problem.is_some() {
                return;
            }
        }
        let Some(source) = self.source.as_mut() else {
            return;
        };
        match source.connect() {
            Ok(None) => self.last_connect_error = None,
            Err(message) => {
                // Same failure every 2 seconds would flood the log: say it once.
                if self.last_connect_error.as_deref() != Some(message.as_str()) {
                    tracing::warn!("{message}");
                    self.last_connect_error = Some(message);
                }
            }
            Ok(Some(device)) => {
                self.last_connect_error = None;
                self.start_session(device);
            }
        }
    }

    fn start_session(&mut self, device: OpenedDevice) {
        let OpenedDevice {
            mut io,
            transport,
            name,
            instance_id,
        } = device;
        let mailbox = FeedbackMailbox::new();
        let mut pad = match self.backend.connect_pad(mailbox.clone()) {
            Ok(pad) => pad,
            Err(err) => {
                // `io` drops here: the controller is released again.
                let problem = match err {
                    VpadError::BusNotFound => Problem::DriverMissing,
                    other => Problem::Backend(other.to_string()),
                };
                self.set_problem(Some(problem));
                return;
            }
        };

        let profile_config = self.config.active_profile();
        let profile = profile_config.to_profile();
        let led = profile_config.lightbar.color(None);
        let controls = Arc::new(Controls::new(led));
        controls.set_profile(profile);
        let cfg = SessionConfig {
            profile,
            ..SessionConfig::default()
        };
        let session_controls = Arc::clone(&controls);
        let spawned = thread::Builder::new()
            .name("ds4-session".to_owned())
            .spawn(move || {
                let result = session::run(
                    &mut io,
                    transport,
                    &mut *pad,
                    &mailbox,
                    &session_controls,
                    &cfg,
                );
                // PLAN §3 shutdown order: motors off and lightbar back happened in
                // `run`; now the virtual controller goes away.
                drop(pad);
                result
            });
        match spawned {
            Ok(handle) => {
                tracing::info!("controller connected: {name} ({transport:?})");
                if self.config.general.hide_physical
                    && let (Some(hider), Some(id)) = (self.hider.as_mut(), instance_id.as_deref())
                {
                    hider.hide(id);
                }
                self.active = Some(Active {
                    name,
                    transport,
                    controls,
                    handle,
                    led_key: None,
                    instance_id,
                });
            }
            Err(err) => tracing::error!("cannot start the session thread: {err}"),
        }
    }

    fn finish_session(&mut self) {
        let Some(active) = self.active.take() else {
            return;
        };
        match active.handle.join() {
            Ok(Ok(report)) => tracing::info!(
                "session ended: {} | submitted {}, pad errors {}, refused output reports {}",
                report.counters.summary(),
                report.submitted,
                report.pad_errors,
                report.write_errors
            ),
            Ok(Err(err)) => tracing::info!("session ended: {err}"),
            Err(_) => tracing::error!("the session thread panicked"),
        }
        // Look for the controller again right away (it may have just reconnected).
        self.last_scan = None;
    }

    fn stop_session(&mut self) {
        if let Some(active) = self.active.as_ref() {
            active.controls.request_stop();
        }
        self.finish_session();
        self.publish();
    }

    fn refresh_lightbar(&mut self) {
        let lightbar = self.config.active_profile().lightbar;
        let Some(active) = self.active.as_mut() else {
            return;
        };
        let percent = active.controls.battery().and_then(Battery::percent);
        let key = Some((lightbar, percent));
        if active.led_key != key {
            active.controls.set_led(lightbar.color(percent));
            active.led_key = key;
        }
    }

    fn status(&self) -> Status {
        Status {
            controller: self.active.as_ref().map(|a| ControllerStatus {
                name: a.name.clone(),
                transport: a.transport,
                battery: a.controls.battery(),
                degraded: a.controls.degraded(),
            }),
            problem: self.problem.clone(),
            hide: self
                .hider
                .as_ref()
                .map_or(HideState::Disabled, |h| h.state().clone()),
        }
    }

    fn publish(&mut self) {
        let status = self.status();
        if matches!(status.hide, HideState::NotInstalled | HideState::TurnedOff)
            && !self.hide_noticed.contains(&status.hide)
            && self.send(UiEvent::Notice(Notice::Hide(status.hide.clone())))
        {
            self.hide_noticed.push(status.hide.clone());
        }
        let changed = self.sent.as_ref() != Some(&status);
        if changed && self.send(UiEvent::Status(status.clone())) {
            self.sent = Some(status.clone());
        }
        self.write_status_file(&status, changed);
    }

    /// Keeps `status.toml` current: on every change, and as a heartbeat.
    fn write_status_file(&mut self, status: &Status, changed: bool) {
        let Some(path) = &self.status_file else {
            return;
        };
        let due = self
            .last_status_write
            .is_none_or(|t| t.elapsed() >= HEARTBEAT);
        if !(changed || due) {
            return;
        }
        let file = StatusFile::from_status(status, unix_now());
        if let Err(err) = file.write(path) {
            tracing::debug!("cannot write the status file: {err}");
        }
        self.last_status_write = Some(Instant::now());
    }

    /// `try_send`: the UI may be busy; a full queue drops the event.
    fn send(&self, event: UiEvent) -> bool {
        match self.events.try_send(event) {
            Ok(()) => {
                (self.wake)();
                true
            }
            Err(TrySendError::Full(_)) => {
                tracing::debug!("UI event queue full; the status is re-sent next tick");
                false
            }
            Err(TrySendError::Disconnected(_)) => false,
        }
    }
}

fn allowed(config: &Config) -> Vec<(u16, u16)> {
    config
        .devices
        .allow
        .iter()
        .map(|d| (d.vid, d.pid))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_product_id() {
        assert_eq!(
            display_name(0x054C, 0x05C4, Some("Wireless Controller")),
            "DS4 v1"
        );
        assert_eq!(display_name(0x054C, 0x09CC, None), "DS4 v2");
        assert_eq!(display_name(0x054C, 0x0BA0, None), "DS4 (wireless adapter)");
        assert_eq!(display_name(0x1234, 0x5678, Some("Clone Pad")), "Clone Pad");
        assert_eq!(display_name(0x1234, 0x5678, None), "DualShock 4");
    }
}
