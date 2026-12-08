//! `ControllerManager` with a fake controller and a null backend: no hardware,
//! no driver (PLAN §8, "Pipeline").

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use app_core::hide::{HidHideApi, HidHideError, HideState, Hider};
use app_core::statusfile::StatusFile;
use app_core::{
    Command, Config, ControllerManager, DeviceSource, IoError, Lightbar, ManagerParams, Notice,
    OpenedDevice, Problem, ReportIo, Status, Timing, UiEvent, event_channel,
};
use crossbeam_channel::Receiver;
use ds4_map::FeedbackMailbox;
use ds4_proto::{OutputState, Rgb, Transport};
use vpad::{Backend, NullBackend, NullLog, VirtualPad, VpadError};

const WAIT: Duration = Duration::from_secs(10);
const FAKE_ID: &str = r"HID\VID_054C&PID_09CC\FAKE";

fn load(name: &str) -> Vec<Vec<u8>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let line = line.trim();
            (0..line.len())
                .step_by(2)
                .map(|i| {
                    u8::from_str_radix(&line[i..i + 2], 16)
                        .unwrap_or_else(|e| panic!("bad hex in {name}: {e}"))
                })
                .collect()
        })
        .collect()
}

#[derive(Debug, thiserror::Error)]
#[error("device removed")]
struct Removed;

/// A controller that plays a capture in a loop until it is "unplugged".
struct FakeController {
    reports: Vec<Vec<u8>>,
    next: usize,
    unplugged: Arc<AtomicBool>,
    writes: Arc<Mutex<Vec<OutputState>>>,
}

impl ReportIo for FakeController {
    fn read(&mut self, buf: &mut [u8], _timeout_ms: i32) -> Result<usize, IoError> {
        if self.unplugged.load(Ordering::Acquire) {
            return Err(IoError::new(Removed));
        }
        thread::sleep(Duration::from_millis(2));
        let report = &self.reports[self.next % self.reports.len()];
        self.next += 1;
        buf[..report.len()].copy_from_slice(report);
        Ok(report.len())
    }

    fn write_output(&mut self, out: &OutputState) -> Result<(), IoError> {
        self.writes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(*out);
        Ok(())
    }
}

/// What the test controls and inspects about the fake world.
#[derive(Clone, Default)]
struct World {
    present: Arc<AtomicBool>,
    unplugged: Arc<Mutex<Arc<AtomicBool>>>,
    writes: Arc<Mutex<Vec<OutputState>>>,
    connects: Arc<AtomicUsize>,
}

impl World {
    fn plug_in(&self) {
        *self
            .unplugged
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Arc::new(AtomicBool::new(false));
        self.present.store(true, Ordering::Release);
    }

    fn unplug(&self) {
        self.present.store(false, Ordering::Release);
        self.unplugged
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .store(true, Ordering::Release);
    }

    fn writes(&self) -> Vec<OutputState> {
        self.writes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

struct FakeSource(World);

impl DeviceSource for FakeSource {
    fn set_allowed(&mut self, _extra: &[(u16, u16)]) {}

    fn connect(&mut self) -> Result<Option<OpenedDevice>, String> {
        self.0.connects.fetch_add(1, Ordering::AcqRel);
        if !self.0.present.load(Ordering::Acquire) {
            return Ok(None);
        }
        let unplugged = Arc::clone(
            &self
                .0
                .unplugged
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        Ok(Some(OpenedDevice {
            io: Box::new(FakeController {
                reports: load("bt_idle.hex"),
                next: 0,
                unplugged,
                writes: Arc::clone(&self.0.writes),
            }),
            transport: Transport::Bluetooth,
            name: "Fake DS4".to_owned(),
            instance_id: Some(FAKE_ID.to_owned()),
        }))
    }
}

/// A null backend whose driver can be "uninstalled".
struct FlakyBackend {
    inner: NullBackend,
    driver_missing: Arc<AtomicBool>,
}

impl Backend for FlakyBackend {
    fn name(&self) -> &'static str {
        "flaky"
    }

    fn probe(&self) -> Result<(), VpadError> {
        if self.driver_missing.load(Ordering::Acquire) {
            Err(VpadError::BusNotFound)
        } else {
            Ok(())
        }
    }

    fn connect_pad(&self, feedback: FeedbackMailbox) -> Result<Box<dyn VirtualPad>, VpadError> {
        self.probe()?;
        self.inner.connect_pad(feedback)
    }
}

struct Rig {
    manager: ControllerManager,
    events: Receiver<UiEvent>,
    world: World,
    log: NullLog,
    driver_missing: Arc<AtomicBool>,
    seen: Vec<UiEvent>,
}

fn rig(driver_missing: bool, config: Config) -> Rig {
    rig_with_status(driver_missing, config, None)
}

fn rig_with_status(
    driver_missing: bool,
    config: Config,
    status_file: Option<std::path::PathBuf>,
) -> Rig {
    rig_full(driver_missing, config, status_file, None)
}

fn rig_full(
    driver_missing: bool,
    config: Config,
    status_file: Option<std::path::PathBuf>,
    hider: Option<Hider>,
) -> Rig {
    let world = World::default();
    let backend = NullBackend::new();
    let log = backend.log();
    let missing = Arc::new(AtomicBool::new(driver_missing));
    let (tx, events) = event_channel();
    let source_world = world.clone();
    let manager = ControllerManager::spawn(ManagerParams {
        backend: Box::new(FlakyBackend {
            inner: backend,
            driver_missing: Arc::clone(&missing),
        }),
        source: Box::new(move || Ok(Box::new(FakeSource(source_world)) as Box<dyn DeviceSource>)),
        config,
        events: tx,
        wake: Arc::new(|| {}),
        timing: Timing {
            tick: Duration::from_millis(10),
            scan_interval: Duration::from_millis(20),
        },
        status_file,
        hider,
    })
    .unwrap_or_else(|e| panic!("cannot start the manager: {e}"));
    Rig {
        manager,
        events,
        world,
        log,
        driver_missing: missing,
        seen: Vec::new(),
    }
}

impl Rig {
    /// Waits for a status that satisfies `want`, remembering every event on the way.
    fn wait_status(&mut self, what: &str, want: impl Fn(&Status) -> bool) -> Status {
        let deadline = Instant::now() + WAIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.events.recv_timeout(left) {
                Ok(event) => {
                    self.seen.push(event.clone());
                    if let UiEvent::Status(s) = event
                        && want(&s)
                    {
                        return s;
                    }
                }
                Err(e) => panic!("timed out waiting for {what}: {e}; saw {:?}", self.seen),
            }
        }
    }
}

fn wait_until(what: &str, cond: impl Fn() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !cond() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_controller_that_appears_gets_a_virtual_pad_and_a_status() {
    let mut r = rig(false, Config::default());
    r.world.plug_in();
    let status = r.wait_status("a connected status", |s| s.controller.is_some());
    let c = status.controller.unwrap();
    assert_eq!(c.name, "Fake DS4");
    assert_eq!(c.transport, Transport::Bluetooth);
    assert!(status.problem.is_none());

    wait_until("reports reach the pad", || r.log.submitted() > 5);
    // Once a full report arrived the battery is known.
    r.wait_status("battery known", |s| {
        s.controller.as_ref().is_some_and(|c| c.battery.is_some())
    });
}

#[test]
fn unplugging_ends_the_session_and_replugging_starts_a_new_one() {
    let mut r = rig(false, Config::default());
    r.world.plug_in();
    r.wait_status("connected", |s| s.controller.is_some());

    r.world.unplug();
    r.wait_status("disconnected", |s| s.controller.is_none());
    // The shutdown output (motors off, lightbar back) was written on the way out.
    let last = *r.world.writes().last().unwrap();
    assert_eq!((last.motor_large, last.motor_small), (0, 0));

    r.world.plug_in();
    r.wait_status("connected again", |s| s.controller.is_some());
}

#[test]
fn a_missing_driver_is_reported_once_and_no_controller_is_opened() {
    let mut r = rig(true, Config::default());
    r.world.plug_in();
    r.wait_status("driver missing", |s| {
        s.problem == Some(Problem::DriverMissing)
    });
    thread::sleep(Duration::from_millis(150));
    assert_eq!(
        r.world.connects.load(Ordering::Acquire),
        0,
        "must not open and activate a controller while the driver is missing"
    );

    r.driver_missing.store(false, Ordering::Release);
    let status = r.wait_status("connected after the driver appeared", |s| {
        s.controller.is_some()
    });
    assert!(status.problem.is_none());

    // Drain what is left, then count the notices over the whole run.
    while let Ok(event) = r.events.try_recv() {
        r.seen.push(event);
    }
    let notices = r
        .seen
        .iter()
        .filter(|e| matches!(e, UiEvent::Notice(Notice::BackendUnavailable(_))))
        .count();
    assert_eq!(notices, 1, "the notice must not repeat on every retry");
}

#[test]
fn a_new_config_changes_the_lightbar_of_the_running_session() {
    let mut r = rig(false, Config::default());
    r.world.plug_in();
    r.wait_status("connected", |s| s.controller.is_some());

    let mut config = Config::default();
    config.active_profile_mut().lightbar = Lightbar::Color(Rgb { r: 1, g: 2, b: 3 });
    r.manager.send(Command::SetConfig(Box::new(config)));

    wait_until("the new colour is written", || {
        r.world
            .writes()
            .iter()
            .any(|w| w.led == Rgb { r: 1, g: 2, b: 3 })
    });
}

#[test]
fn shutdown_stops_the_session_and_restores_the_controller() {
    let mut r = rig(false, Config::default());
    r.world.plug_in();
    r.wait_status("connected", |s| s.controller.is_some());
    let world = r.world.clone();
    r.manager.shutdown();

    let last = *world.writes().last().unwrap();
    assert_eq!((last.motor_large, last.motor_small), (0, 0));
    assert_eq!(
        last.led,
        Rgb { r: 0, g: 0, b: 64 },
        "lightbar back to default"
    );
}

#[test]
fn the_status_file_follows_the_controller_and_goes_away_at_shutdown() {
    let dir = std::env::temp_dir().join(format!("ds4tray-manager-status-{}", std::process::id()));
    let path = dir.join("status.toml");
    let mut r = rig_with_status(false, Config::default(), Some(path.clone()));
    wait_until("the idle status file", || {
        StatusFile::read(&path).is_some_and(|f| f.controller.is_none())
    });

    r.world.plug_in();
    r.wait_status("connected", |s| s.controller.is_some());
    wait_until("the connected status file", || {
        StatusFile::read(&path).is_some_and(|f| {
            f.controller
                .is_some_and(|c| c.name == "Fake DS4" && c.connection == "Bluetooth")
        })
    });

    r.manager.shutdown();
    assert!(!path.exists(), "the file must go with the tray");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `HidHide` with session support whose hidden list the test can read.
#[derive(Clone, Default)]
struct FakeHidHide(Arc<Mutex<Vec<String>>>);

impl FakeHidHide {
    fn hidden(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl HidHideApi for FakeHidHide {
    fn active(&mut self) -> Result<bool, HidHideError> {
        Ok(true)
    }
    fn whitelist_add(&mut self, _image: &str) -> Result<(), HidHideError> {
        Ok(())
    }
    fn session_add(&mut self, ids: &[String]) -> Result<(), HidHideError> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(ids);
        Ok(())
    }
    fn session_clear(&mut self) -> Result<(), HidHideError> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        Ok(())
    }
    fn blacklist(&mut self) -> Result<Vec<String>, HidHideError> {
        Ok(Vec::new())
    }
    fn blacklist_add(&mut self, _ids: &[String]) -> Result<(), HidHideError> {
        Ok(())
    }
    fn blacklist_remove(&mut self, _ids: &[String]) -> Result<(), HidHideError> {
        Ok(())
    }
}

#[test]
fn the_controller_is_hidden_while_connected_and_unhidden_on_toggle_and_exit() {
    let fake = FakeHidHide::default();
    let hider = Hider::new(Box::new(fake.clone()), None, Some("image".to_owned()));
    let mut r = rig_full(false, Config::default(), None, Some(hider));
    r.world.plug_in();
    r.wait_status("hidden", |s| {
        s.controller.is_some() && s.hide == HideState::Hidden
    });
    assert_eq!(fake.hidden(), [FAKE_ID]);

    let mut off = Config::default();
    off.general.hide_physical = false;
    r.manager.send(Command::SetConfig(Box::new(off)));
    r.wait_status("hiding off", |s| s.hide == HideState::Disabled);
    assert_eq!(fake.hidden(), Vec::<String>::new());

    r.manager.send(Command::SetConfig(Box::default()));
    r.wait_status("hidden again", |s| s.hide == HideState::Hidden);
    r.manager.shutdown();
    assert_eq!(fake.hidden(), Vec::<String>::new(), "exit unhides");
}
