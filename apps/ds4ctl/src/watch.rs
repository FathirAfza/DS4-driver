//! `ds4ctl watch`: reconnect test (PLAN M3, "20x reconnect").
//!
//! Turn the controller off and on repeatedly while this runs. Each time the
//! controller shows up, it is opened, activated if it is on Bluetooth, and
//! timed until the first usable report.

use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use ds4_hid::{DeviceFilter, Ds4Hid, LinkMode, ReportCounters};
use ds4_proto::{Transport, parse_input};

use crate::commands;
use crate::render;

/// How long to wait for the first usable report after opening.
const FIRST_REPORT_WAIT: Duration = Duration::from_secs(8);
/// Consecutive silent seconds that count as a lost connection.
const SILENT_SECONDS_LOST: u32 = 5;
/// Pause between enumeration attempts.
const RETRY_PAUSE: Duration = Duration::from_secs(1);

/// Running totals for a watch run.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct WatchStats {
    /// Sessions that reached a usable report.
    pub sessions: u32,
    /// Sessions that ended up in full mode.
    pub full: u32,
    /// Sessions that stayed in minimal (degraded) mode.
    pub minimal: u32,
    /// Attempts that failed to open or never produced a usable report.
    pub failed_attempts: u32,
    total_connect_ms: u64,
    slowest_connect_ms: u64,
}

impl WatchStats {
    /// Records a session that produced a usable report after `ms` milliseconds.
    pub fn record_session(&mut self, mode: LinkMode, ms: u64) {
        self.sessions += 1;
        match mode {
            LinkMode::Full => self.full += 1,
            LinkMode::Minimal => self.minimal += 1,
        }
        self.total_connect_ms += ms;
        self.slowest_connect_ms = self.slowest_connect_ms.max(ms);
    }

    /// Records a failed attempt.
    pub fn record_failure(&mut self) {
        self.failed_attempts += 1;
    }

    /// Multi-line summary printed at the end.
    pub fn summary(&self) -> String {
        let average = self
            .total_connect_ms
            .checked_div(u64::from(self.sessions))
            .unwrap_or(0);
        format!(
            "sessions: {} (full {}, minimal {}), failed attempts: {}\n\
             time to first report: average {average} ms, slowest {} ms",
            self.sessions, self.full, self.minimal, self.failed_attempts, self.slowest_connect_ms
        )
    }
}

pub fn watch(filter: &DeviceFilter, index: usize, cycles: u32, timeout_secs: u64) -> Result<()> {
    let mut hid = Ds4Hid::new()?;
    let mut stats = WatchStats::default();
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    println!("watching for {cycles} connections; switch the controller off and on between them");

    while stats.sessions < cycles {
        if Instant::now() >= deadline {
            println!("{}", stats.summary());
            bail!(
                "timed out after {timeout_secs} s with {} of {cycles} sessions",
                stats.sessions
            );
        }
        hid.refresh()?;
        if hid.list(filter, false).len() <= index {
            thread::sleep(RETRY_PAUSE);
            continue;
        }
        match session(&hid, filter, index, &mut stats, cycles, deadline) {
            Ok(()) => {}
            Err(err) => {
                stats.record_failure();
                println!("attempt failed: {err:#}");
            }
        }
        thread::sleep(RETRY_PAUSE);
    }
    println!("{}", stats.summary());
    Ok(())
}

fn session(
    hid: &Ds4Hid,
    filter: &DeviceFilter,
    index: usize,
    stats: &mut WatchStats,
    cycles: u32,
    deadline: Instant,
) -> Result<()> {
    let started = Instant::now();
    let (mut dev, _) = commands::open_from(hid, filter, index)?;
    commands::prepare(&mut dev, commands::idle_output())?;
    let transport = dev.transport().unwrap_or(Transport::Usb);

    let mut buf = [0u8; 128];
    let mut counters = ReportCounters::default();
    let mut mode = None;
    while mode.is_none() && started.elapsed() < FIRST_REPORT_WAIT {
        let n = dev.read_input(&mut buf, 250)?;
        if n > 0 {
            let parsed = parse_input(&buf[..n], transport);
            counters.record(&parsed);
            mode = parsed.as_ref().ok().map(LinkMode::of);
        }
    }
    let Some(mode) = mode else {
        bail!(
            "no usable report within {} s ({})",
            FIRST_REPORT_WAIT.as_secs(),
            counters.summary()
        );
    };
    let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    stats.record_session(mode, ms);
    println!(
        "connect #{}: bus={} mode={mode:?} first report after {ms} ms",
        stats.sessions,
        render::transport_name(transport)
    );
    if mode == LinkMode::Minimal {
        println!("  {}", render::DEGRADED_WARNING);
    }

    // The last requested connection is proven; no need to wait for it to drop.
    if stats.sessions >= cycles {
        return Ok(());
    }

    // Stay until the controller goes away.
    let connected = Instant::now();
    let mut silent = 0u32;
    let reason = loop {
        if Instant::now() >= deadline {
            break "overall timeout reached".to_owned();
        }
        match dev.read_input(&mut buf, 1000) {
            Ok(0) => {
                silent += 1;
                if silent >= SILENT_SECONDS_LOST {
                    break format!("no reports for {SILENT_SECONDS_LOST} s");
                }
            }
            Ok(n) => {
                silent = 0;
                counters.record(&parse_input(&buf[..n], transport));
            }
            Err(err) => break err.to_string(),
        }
    };
    println!(
        "lost after {:.1} s ({reason}); {}",
        connected.elapsed().as_secs_f32(),
        counters.summary()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_track_modes_and_timing() {
        let mut s = WatchStats::default();
        s.record_session(LinkMode::Full, 300);
        s.record_session(LinkMode::Full, 900);
        s.record_session(LinkMode::Minimal, 600);
        s.record_failure();
        assert_eq!(
            (s.sessions, s.full, s.minimal, s.failed_attempts),
            (3, 2, 1, 1)
        );
        let text = s.summary();
        assert!(
            text.contains("sessions: 3 (full 2, minimal 1), failed attempts: 1"),
            "{text}"
        );
        assert!(text.contains("average 600 ms, slowest 900 ms"), "{text}");
    }

    #[test]
    fn empty_stats_do_not_divide_by_zero() {
        let text = WatchStats::default().summary();
        assert!(text.contains("average 0 ms, slowest 0 ms"), "{text}");
    }
}
