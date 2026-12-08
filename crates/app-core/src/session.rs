//! One controller session: read, parse, map, submit, and rumble back.

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use ds4_hid::ReportCounters;
use ds4_map::{FeedbackMailbox, Profile, map, rumble_to_output};
use ds4_proto::{Battery, OutputState, Parsed, Rgb, Transport, parse_input};
use vpad::VirtualPad;

use crate::io::{IoError, ReportIo};
use crate::metrics::{LatencyWindow, OutputTiming};

/// Pad updates that may fail in a row before the session gives up (about a
/// second of reports): the backend is gone, not hiccuping.
const MAX_CONSECUTIVE_PAD_ERRORS: u32 = 250;
/// Bigger than any DS4 input report (Windows pads Bluetooth reports to 128 bytes).
const READ_BUF_LEN: usize = 128;

/// Label for the latency log lines: what the tester is doing during the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    /// Nothing but input.
    Idle,
    /// A game is rumbling the controller continuously.
    Rumble,
    /// The lightbar colour keeps changing.
    Lightbar,
    /// Worst case for output writes: rumble and lightbar change as fast as the
    /// rate limit allows (`ds4ctl run --scenario stress`).
    Stress,
}

impl Scenario {
    /// Name used in logs and on the command line.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Rumble => "rumble",
            Self::Lightbar => "lightbar",
            Self::Stress => "stress",
        }
    }
}

impl fmt::Display for Scenario {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Settings of a session.
#[derive(Debug, Clone)]
pub struct SessionConfig {
    /// Mapping settings.
    pub profile: Profile,
    /// How long one read waits for a report.
    pub read_timeout_ms: i32,
    /// Shortest time between two output reports (PLAN §3: one per 5 ms).
    pub min_write_interval: Duration,
    /// No report for this long ends the session (controller switched off or out of range).
    pub silence_limit: Duration,
    /// How often latency statistics are logged.
    pub latency_interval: Duration,
    /// Label put on the latency log lines.
    pub scenario: Scenario,
    /// Lightbar colour restored when the session ends.
    pub shutdown_led: Rgb,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            profile: Profile::default(),
            read_timeout_ms: 100,
            min_write_interval: Duration::from_millis(5),
            silence_limit: Duration::from_secs(5),
            latency_interval: Duration::from_secs(10),
            scenario: Scenario::Idle,
            shutdown_led: Rgb { r: 0, g: 0, b: 64 },
        }
    }
}

/// Bit of [`Controls::link`] set once a full report brought battery data.
const LINK_BATTERY_KNOWN: u32 = 1 << 8;
/// Bit of [`Controls::link`] set once a minimal (degraded) report was seen.
const LINK_DEGRADED: u32 = 1 << 9;

/// Values other threads change while the session runs, and the few values the
/// session shares back. Share it with an `Arc`.
///
/// The profile lives behind a mutex, but the session only takes it when the
/// version counter changed (a profile switch or config reload), so the hot path
/// stays lock-free.
#[derive(Debug)]
pub struct Controls {
    stop: AtomicBool,
    led: AtomicU32,
    profile: Mutex<Profile>,
    profile_version: AtomicU32,
    /// Battery nibble (bits 0..4), cable (bit 4), [`LINK_BATTERY_KNOWN`], [`LINK_DEGRADED`].
    link: AtomicU32,
}

impl Controls {
    /// Creates controls with the lightbar colour the session starts with.
    #[must_use]
    pub fn new(led: Rgb) -> Self {
        Self {
            stop: AtomicBool::new(false),
            led: AtomicU32::new(pack_rgb(led)),
            profile: Mutex::new(Profile::default()),
            profile_version: AtomicU32::new(0),
            link: AtomicU32::new(0),
        }
    }

    /// Asks the session to finish. Safe to call from a signal handler thread.
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    /// True once [`Controls::request_stop`] was called.
    #[must_use]
    pub fn stop_requested(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    /// Sets the lightbar colour. The newest value wins.
    pub fn set_led(&self, led: Rgb) {
        self.led.store(pack_rgb(led), Ordering::Release);
    }

    /// The lightbar colour the session should show.
    #[must_use]
    pub fn led(&self) -> Rgb {
        let [b, g, r, _] = self.led.load(Ordering::Acquire).to_le_bytes();
        Rgb { r, g, b }
    }

    /// Replaces the mapping profile; the session picks it up at its next report.
    pub fn set_profile(&self, profile: Profile) {
        *self.profile.lock().unwrap_or_else(PoisonError::into_inner) = profile;
        self.profile_version.fetch_add(1, Ordering::Release);
    }

    /// The current mapping profile.
    #[must_use]
    pub fn profile(&self) -> Profile {
        *self.profile.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn profile_version(&self) -> u32 {
        self.profile_version.load(Ordering::Acquire)
    }

    /// Battery and cable status from the last full report, `None` before one arrived.
    #[must_use]
    pub fn battery(&self) -> Option<Battery> {
        let link = self.link.load(Ordering::Acquire);
        (link & LINK_BATTERY_KNOWN != 0).then(|| Battery {
            level: u8::try_from(link & 0x0F).unwrap_or(0),
            cable: link & 0x10 != 0,
        })
    }

    /// True once the controller sent a minimal report (no battery, no extras).
    #[must_use]
    pub fn degraded(&self) -> bool {
        self.link.load(Ordering::Acquire) & LINK_DEGRADED != 0
    }

    fn publish_battery(&self, battery: Battery) {
        let bits =
            LINK_BATTERY_KNOWN | u32::from(battery.level & 0x0F) | (u32::from(battery.cable) << 4);
        let current = self.link.load(Ordering::Relaxed);
        // Skip the store when nothing changed: it would only bounce the cache line.
        if current & !LINK_DEGRADED != bits {
            self.link
                .store((current & LINK_DEGRADED) | bits, Ordering::Release);
        }
    }

    fn mark_degraded(&self) {
        self.link.fetch_or(LINK_DEGRADED, Ordering::AcqRel);
    }
}

fn pack_rgb(c: Rgb) -> u32 {
    u32::from(c.b) | (u32::from(c.g) << 8) | (u32::from(c.r) << 16)
}

/// Why a session ended with an error. The shutdown output (motors off,
/// lightbar back) is still attempted in every case.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// Reading from the controller failed, usually because it disconnected.
    #[error("reading from the controller failed: {0}")]
    Read(#[source] IoError),
    /// The controller sent nothing for too long.
    #[error("no report for {0:?}; the controller is off or out of range")]
    Silent(Duration),
    /// The virtual controller kept rejecting updates.
    #[error("the virtual controller rejected {0} updates in a row: {1}")]
    Pad(u32, String),
}

/// What happened during a session that ended normally.
#[derive(Debug, Clone, Default)]
pub struct SessionReport {
    /// What the parser did with each report.
    pub counters: ReportCounters,
    /// States submitted to the virtual controller.
    pub submitted: u64,
    /// Updates the virtual controller rejected.
    pub pad_errors: u64,
    /// Output reports the controller refused.
    pub write_errors: u64,
}

/// Decides when an output report goes out: only when something changed, and
/// not more often than `min_interval`.
struct OutputSync {
    min_interval: Duration,
    last_sent: Option<OutputState>,
    last_write: Option<Instant>,
    failing: bool,
    errors: u64,
}

impl OutputSync {
    fn new(min_interval: Duration) -> Self {
        Self {
            min_interval,
            last_sent: None,
            last_write: None,
            failing: false,
            errors: 0,
        }
    }

    /// Sends `desired` if it changed and the rate limit allows. Returns how long
    /// the write took when one was attempted (successful or not).
    fn sync(
        &mut self,
        io: &mut impl ReportIo,
        desired: OutputState,
        now: Instant,
    ) -> Option<Duration> {
        if self.last_sent == Some(desired) {
            return None;
        }
        if let Some(t) = self.last_write
            && now.duration_since(t) < self.min_interval
        {
            return None;
        }
        self.last_write = Some(now);
        let result = io.write_output(&desired);
        let took = now.elapsed();
        match result {
            Ok(()) => {
                self.last_sent = Some(desired);
                if self.failing {
                    self.failing = false;
                    tracing::info!("output reports are going through again");
                }
            }
            Err(err) => {
                self.errors += 1;
                // Log the first failure of a streak only; the rest would flood the log.
                if !self.failing {
                    self.failing = true;
                    tracing::warn!("output report failed: {err}");
                }
                // Try again at the next opportunity.
                self.last_sent = None;
            }
        }
        Some(took)
    }
}

/// Runs a session until [`Controls::request_stop`], a read failure, silence, or
/// a dead virtual controller.
///
/// Each loop: read a report, parse it, map it, submit it, then send an output
/// report if the game's rumble or the lightbar colour changed. At the end the
/// motors are stopped and the lightbar restored. The caller drops `pad`
/// afterwards, which removes the virtual controller (PLAN §3 shutdown order).
///
/// The caller must have activated Bluetooth mode and resolved `transport`
/// already.
///
/// # Errors
///
/// See [`SessionError`].
pub fn run<IO: ReportIo>(
    io: &mut IO,
    transport: Transport,
    pad: &mut dyn VirtualPad,
    feedback: &FeedbackMailbox,
    controls: &Controls,
    cfg: &SessionConfig,
) -> Result<SessionReport, SessionError> {
    let mut report = SessionReport::default();
    let mut buf = [0u8; READ_BUF_LEN];
    let mut latency = LatencyWindow::new();
    let mut timing = OutputTiming::new();
    let mut window_start = Instant::now();
    let mut output = OutputSync::new(cfg.min_write_interval);
    let mut last_report_at = Instant::now();
    let mut pad_failures = 0u32;
    let mut profile = cfg.profile;
    let mut profile_version = controls.profile_version();

    let ended = loop {
        if controls.stop_requested() {
            break Ok(());
        }
        let version = controls.profile_version();
        if version != profile_version {
            profile = controls.profile();
            profile_version = version;
        }
        let n = match io.read(&mut buf, cfg.read_timeout_ms) {
            Ok(n) => n,
            Err(err) => break Err(SessionError::Read(err)),
        };
        // Latency starts here: the HID read has finished (PRD §7).
        let read_done = Instant::now();

        if n == 0 {
            timing.skip_next_gap();
            if read_done.duration_since(last_report_at) >= cfg.silence_limit {
                break Err(SessionError::Silent(cfg.silence_limit));
            }
        } else {
            timing.record_read(read_done);
            last_report_at = read_done;
            let parsed = parse_input(&buf[..n], transport);
            report.counters.record(&parsed);
            if let Ok(parsed) = parsed {
                let basic = match parsed {
                    Parsed::Full(state) => {
                        controls.publish_battery(state.battery);
                        state.basic
                    }
                    Parsed::Minimal(basic) => {
                        controls.mark_degraded();
                        basic
                    }
                };
                let xstate = map(&basic, &profile);
                match pad.update(&xstate) {
                    Ok(()) => {
                        pad_failures = 0;
                        report.submitted += 1;
                        let submitted_at = Instant::now();
                        latency.record(submitted_at.duration_since(read_done));
                        if submitted_at.duration_since(window_start) >= cfg.latency_interval {
                            log_latency(&mut latency, cfg.scenario, transport);
                            log_output_timing(&mut timing, cfg.scenario, transport);
                            window_start = submitted_at;
                        }
                    }
                    Err(err) => {
                        report.pad_errors += 1;
                        pad_failures += 1;
                        if pad_failures == 1 {
                            tracing::warn!("virtual controller update failed: {err}");
                        }
                        if pad_failures >= MAX_CONSECUTIVE_PAD_ERRORS {
                            break Err(SessionError::Pad(pad_failures, err.to_string()));
                        }
                    }
                }
            }
        }

        let motors = rumble_to_output(feedback.latest(), &profile);
        let desired = OutputState {
            motor_large: motors.large,
            motor_small: motors.small,
            led: controls.led(),
            blink_on: 0,
            blink_off: 0,
            bt_interval: 0,
        };
        if let Some(took) = output.sync(io, desired, Instant::now()) {
            timing.record_write(took);
        }
    };

    log_latency(&mut latency, cfg.scenario, transport);
    log_output_timing(&mut timing, cfg.scenario, transport);

    // Motors off and lightbar back, whatever the reason for ending.
    let off = OutputState {
        led: cfg.shutdown_led,
        ..OutputState::default()
    };
    if let Err(err) = io.write_output(&off) {
        output.errors += 1;
        tracing::warn!("could not restore the controller on shutdown: {err}");
    }

    report.write_errors = output.errors;
    ended.map(|()| report)
}

/// Logs and clears the window if it holds samples.
fn log_latency(window: &mut LatencyWindow, scenario: Scenario, transport: Transport) {
    if let Some(s) = window.summary() {
        tracing::debug!(
            scenario = scenario.as_str(),
            transport = transport_name(transport),
            count = s.count,
            min_us = s.min_us,
            p50_us = s.p50_us,
            p99_us = s.p99_us,
            max_us = s.max_us,
            "latency (HID read done -> submitted to backend)"
        );
    }
    window.reset();
}

/// Logs and clears the output timing windows if they hold samples.
fn log_output_timing(timing: &mut OutputTiming, scenario: Scenario, transport: Transport) {
    let s = timing.summaries();
    if let Some(w) = s.write {
        tracing::debug!(
            scenario = scenario.as_str(),
            transport = transport_name(transport),
            writes = w.count,
            write_min_us = w.min_us,
            write_p50_us = w.p50_us,
            write_p99_us = w.p99_us,
            write_max_us = w.max_us,
            "output writes (duration of write_output)"
        );
    }
    for (kind, gap) in [("plain", s.gap_plain), ("after_write", s.gap_after_write)] {
        if let Some(g) = gap {
            tracing::debug!(
                scenario = scenario.as_str(),
                transport = transport_name(transport),
                kind,
                gaps = g.count,
                gap_min_us = g.min_us,
                gap_p50_us = g.p50_us,
                gap_p99_us = g.p99_us,
                gap_max_us = g.max_us,
                "gaps between input reads (50 us resolution)"
            );
        }
    }
    timing.reset();
}

fn transport_name(transport: Transport) -> &'static str {
    match transport {
        Transport::Usb => "usb",
        Transport::Bluetooth => "bluetooth",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn led_round_trips_through_the_atomic() {
        let c = Controls::new(Rgb { r: 1, g: 2, b: 3 });
        assert_eq!(c.led(), Rgb { r: 1, g: 2, b: 3 });
        c.set_led(Rgb {
            r: 255,
            g: 0,
            b: 128,
        });
        assert_eq!(
            c.led(),
            Rgb {
                r: 255,
                g: 0,
                b: 128
            }
        );
    }

    #[test]
    fn battery_and_degraded_flags_share_one_word() {
        let c = Controls::new(Rgb::default());
        assert_eq!(c.battery(), None);
        assert!(!c.degraded());
        c.publish_battery(Battery {
            level: 7,
            cable: true,
        });
        assert_eq!(
            c.battery(),
            Some(Battery {
                level: 7,
                cable: true
            })
        );
        c.mark_degraded();
        c.publish_battery(Battery {
            level: 3,
            cable: false,
        });
        assert_eq!(
            c.battery(),
            Some(Battery {
                level: 3,
                cable: false
            })
        );
        assert!(
            c.degraded(),
            "a battery update must not clear the degraded flag"
        );
    }

    #[test]
    fn profile_changes_bump_the_version() {
        let c = Controls::new(Rgb::default());
        let v0 = c.profile_version();
        let p = Profile {
            rumble_strength: 0.5,
            ..Profile::default()
        };
        c.set_profile(p);
        assert_ne!(c.profile_version(), v0);
        assert_eq!(c.profile(), p);
    }

    #[test]
    fn stop_flag_starts_clear() {
        let c = Controls::new(Rgb::default());
        assert!(!c.stop_requested());
        c.request_stop();
        assert!(c.stop_requested());
    }

    #[test]
    fn scenario_names() {
        assert_eq!(Scenario::Idle.to_string(), "idle");
        assert_eq!(Scenario::Rumble.as_str(), "rumble");
        assert_eq!(Scenario::Lightbar.as_str(), "lightbar");
        assert_eq!(Scenario::Stress.as_str(), "stress");
    }

    /// A fake that counts writes.
    struct CountingIo {
        writes: u32,
    }

    impl ReportIo for CountingIo {
        fn read(&mut self, _: &mut [u8], _: i32) -> Result<usize, IoError> {
            Ok(0)
        }

        fn write_output(&mut self, _: &OutputState) -> Result<(), IoError> {
            self.writes += 1;
            Ok(())
        }
    }

    #[test]
    fn output_sync_reports_the_duration_only_when_it_wrote() {
        let mut io = CountingIo { writes: 0 };
        let mut sync = OutputSync::new(Duration::from_secs(3600));
        let a = OutputState::default();
        let b = OutputState {
            motor_large: 9,
            ..a
        };
        let now = Instant::now();
        assert!(sync.sync(&mut io, a, now).is_some(), "first state is sent");
        assert!(sync.sync(&mut io, a, now).is_none(), "unchanged: no write");
        assert!(sync.sync(&mut io, b, now).is_none(), "rate limited");
        assert_eq!(io.writes, 1);
        let mut free = OutputSync::new(Duration::ZERO);
        assert!(free.sync(&mut io, a, now).is_some());
        assert!(free.sync(&mut io, b, now).is_some());
        assert_eq!(io.writes, 3);
    }
}
