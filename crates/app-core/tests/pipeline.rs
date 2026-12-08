//! The session against real Bluetooth captures, with a null backend: no
//! controller and no driver needed (PLAN §8, "Pipeline").

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use app_core::{Controls, IoError, ReportIo, SessionConfig, SessionError, run};
use ds4_map::{Feedback, FeedbackMailbox, Profile, XButtons};
use ds4_proto::{OutputState, Rgb, Transport};
use vpad::{Backend, NullBackend, VirtualPad, VpadError};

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

/// Plays reports back, then asks the session to stop (or fails with a read error).
struct ReplayIo {
    reports: Vec<Vec<u8>>,
    next: usize,
    controls: Arc<Controls>,
    fail_at: Option<usize>,
    /// Runs before report `index` is handed out (to post rumble mid-run).
    before: Option<(usize, Box<dyn FnMut() + Send>)>,
    writes: Vec<OutputState>,
    refuse_writes: bool,
}

impl ReplayIo {
    fn new(reports: Vec<Vec<u8>>, controls: &Arc<Controls>) -> Self {
        Self {
            reports,
            next: 0,
            controls: Arc::clone(controls),
            fail_at: None,
            before: None,
            writes: Vec::new(),
            refuse_writes: false,
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct Fake(&'static str);

impl ReportIo for ReplayIo {
    fn read(&mut self, buf: &mut [u8], _timeout_ms: i32) -> Result<usize, IoError> {
        if self.fail_at == Some(self.next) {
            return Err(IoError::new(Fake("device removed")));
        }
        if let Some((at, action)) = self.before.as_mut()
            && *at == self.next
        {
            action();
        }
        let Some(report) = self.reports.get(self.next) else {
            self.controls.request_stop();
            return Ok(0);
        };
        self.next += 1;
        buf[..report.len()].copy_from_slice(report);
        Ok(report.len())
    }

    fn write_output(&mut self, out: &OutputState) -> Result<(), IoError> {
        if self.refuse_writes {
            return Err(IoError::new(Fake("write refused")));
        }
        self.writes.push(*out);
        Ok(())
    }
}

fn config() -> SessionConfig {
    SessionConfig {
        profile: Profile::default(),
        ..SessionConfig::default()
    }
}

struct Rig {
    backend: NullBackend,
    pad: Box<dyn VirtualPad>,
    mailbox: FeedbackMailbox,
    controls: Arc<Controls>,
}

fn rig() -> Rig {
    let backend = NullBackend::recording();
    let mailbox = FeedbackMailbox::new();
    let pad = backend
        .connect_pad(mailbox.clone())
        .unwrap_or_else(|e| panic!("null backend refused a pad: {e}"));
    Rig {
        backend,
        pad,
        mailbox,
        controls: Arc::new(Controls::new(Rgb { r: 9, g: 8, b: 7 })),
    }
}

#[test]
fn every_accepted_report_reaches_the_pad() {
    let mut r = rig();
    let mut io = ReplayIo::new(load("bt_buttons.hex"), &r.controls);
    let report = run(
        &mut io,
        Transport::Bluetooth,
        &mut *r.pad,
        &r.mailbox,
        &r.controls,
        &config(),
    )
    .unwrap();

    assert!(report.counters.full > 2900, "{}", report.counters.summary());
    assert!(report.counters.rejected() <= 2);
    assert_eq!(report.submitted, report.counters.accepted());
    assert_eq!(report.pad_errors, 0);

    let log = r.backend.log();
    assert_eq!(log.submitted(), report.submitted);
    let states = log.states();
    assert!(states.iter().any(|s| s.buttons.contains(XButtons::A)));
    assert!(states.iter().any(|s| s.buttons.contains(XButtons::GUIDE)));
    assert!(states.iter().any(|s| s.buttons.contains(XButtons::UP)));
}

#[test]
fn sticks_and_triggers_travel_through_the_whole_pipeline() {
    let mut r = rig();
    let mut reports = load("bt_sticks.hex");
    reports.extend(load("bt_triggers.hex"));
    let mut io = ReplayIo::new(reports, &r.controls);
    run(
        &mut io,
        Transport::Bluetooth,
        &mut *r.pad,
        &r.mailbox,
        &r.controls,
        &config(),
    )
    .unwrap();
    let states = r.backend.log().states();
    assert!(states.iter().any(|s| s.lx < -30000));
    assert!(states.iter().any(|s| s.ly > 30000));
    assert!(states.iter().any(|s| s.lt == 255));
    assert!(states.iter().any(|s| s.rt == 255));
}

#[test]
fn rumble_from_the_game_becomes_an_output_report() {
    let mut r = rig();
    let log = r.backend.log();
    let mut io = ReplayIo::new(load("bt_idle.hex"), &r.controls);
    // The game starts rumbling before the first report; half strength profile.
    log.post_feedback(Feedback {
        large_motor: 255,
        small_motor: 100,
    });
    let mut cfg = config();
    cfg.profile.rumble_strength = 0.5;
    run(
        &mut io,
        Transport::Bluetooth,
        &mut *r.pad,
        &r.mailbox,
        &r.controls,
        &cfg,
    )
    .unwrap();

    let first = io.writes.first().expect("an output report went out");
    assert_eq!((first.motor_large, first.motor_small), (128, 50));
    assert_eq!(first.led, Rgb { r: 9, g: 8, b: 7 });
    // Shutdown always silences the motors and restores the lightbar.
    let last = io.writes.last().unwrap();
    assert_eq!((last.motor_large, last.motor_small), (0, 0));
    assert_eq!(last.led, cfg.shutdown_led);
}

#[test]
fn output_is_rate_limited_and_only_sent_on_change() {
    let mut r = rig();
    let log = r.backend.log();
    let mut io = ReplayIo::new(load("bt_idle.hex"), &r.controls);
    let poster = log.clone();
    io.before = Some((
        50,
        Box::new(move || {
            poster.post_feedback(Feedback {
                large_motor: 200,
                small_motor: 0,
            });
        }),
    ));
    // A very long interval: the initial report goes out, the rumble change is held back.
    let mut cfg = config();
    cfg.min_write_interval = Duration::from_secs(3600);
    run(
        &mut io,
        Transport::Bluetooth,
        &mut *r.pad,
        &r.mailbox,
        &r.controls,
        &cfg,
    )
    .unwrap();
    assert_eq!(io.writes.len(), 2, "initial + shutdown: {:?}", io.writes);

    // With no limit the change is sent, and unchanged state is not repeated.
    let mut r = rig();
    let log = r.backend.log();
    let mut io = ReplayIo::new(load("bt_idle.hex"), &r.controls);
    io.before = Some((
        50,
        Box::new(move || {
            log.post_feedback(Feedback {
                large_motor: 200,
                small_motor: 0,
            });
        }),
    ));
    let mut cfg = config();
    cfg.min_write_interval = Duration::ZERO;
    run(
        &mut io,
        Transport::Bluetooth,
        &mut *r.pad,
        &r.mailbox,
        &r.controls,
        &cfg,
    )
    .unwrap();
    let motors: Vec<u8> = io.writes.iter().map(|w| w.motor_large).collect();
    assert_eq!(motors, vec![0, 200, 0], "start, rumble, shutdown");
}

#[test]
fn lightbar_changes_from_the_controls_are_sent() {
    let mut r = rig();
    let mut io = ReplayIo::new(load("bt_idle.hex"), &r.controls);
    let controls = Arc::clone(&r.controls);
    io.before = Some((
        20,
        Box::new(move || controls.set_led(Rgb { r: 255, g: 0, b: 0 })),
    ));
    let mut cfg = config();
    cfg.min_write_interval = Duration::ZERO;
    run(
        &mut io,
        Transport::Bluetooth,
        &mut *r.pad,
        &r.mailbox,
        &r.controls,
        &cfg,
    )
    .unwrap();
    assert!(
        io.writes
            .iter()
            .any(|w| w.led == Rgb { r: 255, g: 0, b: 0 })
    );
}

#[test]
fn garbage_reports_are_counted_and_not_submitted() {
    let mut r = rig();
    let mut reports = vec![vec![0xFF; 10], vec![0x11; 3], vec![]];
    reports.extend(load("bt_idle.hex").into_iter().take(10));
    let mut io = ReplayIo::new(reports, &r.controls);
    let report = run(
        &mut io,
        Transport::Bluetooth,
        &mut *r.pad,
        &r.mailbox,
        &r.controls,
        &config(),
    )
    .unwrap();
    assert!(report.counters.rejected() >= 2);
    assert_eq!(report.submitted, report.counters.accepted());
    assert_eq!(r.backend.log().submitted(), report.submitted);
}

#[test]
fn a_read_error_ends_the_session_but_still_restores_the_controller() {
    let mut r = rig();
    let mut io = ReplayIo::new(load("bt_idle.hex"), &r.controls);
    io.fail_at = Some(30);
    let err = run(
        &mut io,
        Transport::Bluetooth,
        &mut *r.pad,
        &r.mailbox,
        &r.controls,
        &config(),
    )
    .unwrap_err();
    assert!(matches!(err, SessionError::Read(_)), "{err}");
    assert!(r.backend.log().submitted() > 20);
    let last = io.writes.last().unwrap();
    assert_eq!((last.motor_large, last.motor_small), (0, 0));
}

#[test]
fn a_stop_request_before_the_first_read_does_nothing_but_restore() {
    let mut r = rig();
    r.controls.request_stop();
    let mut io = ReplayIo::new(load("bt_idle.hex"), &r.controls);
    let report = run(
        &mut io,
        Transport::Bluetooth,
        &mut *r.pad,
        &r.mailbox,
        &r.controls,
        &config(),
    )
    .unwrap();
    assert_eq!(report.submitted, 0);
    assert_eq!(io.next, 0, "no report was read");
    assert_eq!(io.writes.len(), 1, "only the shutdown report");
}

#[test]
fn refused_output_writes_are_counted_and_do_not_stop_input() {
    let mut r = rig();
    let mut io = ReplayIo::new(load("bt_idle.hex"), &r.controls);
    io.refuse_writes = true;
    let mut cfg = config();
    cfg.min_write_interval = Duration::ZERO;
    let report = run(
        &mut io,
        Transport::Bluetooth,
        &mut *r.pad,
        &r.mailbox,
        &r.controls,
        &cfg,
    )
    .unwrap();
    assert!(report.write_errors > 0);
    assert!(report.submitted > 190, "input kept flowing");
}

/// A controller that never sends anything: every read times out.
struct Silent;

impl ReportIo for Silent {
    fn read(&mut self, _: &mut [u8], _: i32) -> Result<usize, IoError> {
        std::thread::sleep(Duration::from_millis(2));
        Ok(0)
    }

    fn write_output(&mut self, _: &OutputState) -> Result<(), IoError> {
        Ok(())
    }
}

/// A pad that always refuses, like a driver that went away.
struct DeadPad;

impl VirtualPad for DeadPad {
    fn update(&mut self, _: &ds4_map::XState) -> Result<(), VpadError> {
        Err(VpadError::Update("gone".to_owned()))
    }
}

#[test]
fn a_dead_virtual_pad_ends_the_session() {
    let r = rig();
    let mut io = ReplayIo::new(load("bt_buttons.hex"), &r.controls);
    let err = run(
        &mut io,
        Transport::Bluetooth,
        &mut DeadPad,
        &r.mailbox,
        &r.controls,
        &config(),
    )
    .unwrap_err();
    assert!(matches!(err, SessionError::Pad(n, _) if n >= 250), "{err}");
}

#[test]
fn silence_ends_the_session() {
    let r = rig();
    // No reports at all: every read times out.
    let mut cfg = config();
    cfg.silence_limit = Duration::from_millis(30);
    let mut pad = DeadPad;
    let err = run(
        &mut Silent,
        Transport::Bluetooth,
        &mut pad,
        &r.mailbox,
        &r.controls,
        &cfg,
    )
    .unwrap_err();
    assert!(matches!(err, SessionError::Silent(_)), "{err}");
}
