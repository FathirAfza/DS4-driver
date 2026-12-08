//! `ds4ctl rate`: does the Bluetooth report interval in `hw_control` change
//! how fast the controller sends reports? (PLAN M4b, PRD D7.)
//!
//! SDL sets `hw_control = 0xC0 | interval` with interval 1, 2 or 4. That is
//! all we know; this command measures the effect on a real controller. It
//! sends the chosen interval with every output report (once a second, so a
//! later report cannot reset it), counts reports, and prints the gaps between
//! them plus the controller's own sensor timestamp deltas, which do not depend
//! on Windows or the radio. Nothing else in DS4Tray uses the interval.

use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use ds4_hid::{DeviceFilter, ReportCounters};
use ds4_proto::consts::BT_INTERVALS;
use ds4_proto::{OutputState, Parsed, Transport, parse_input};

use crate::commands::{idle_output, open, prepare};

/// How often the interval is sent again.
const RESEND_EVERY: Duration = Duration::from_secs(1);
/// No report for this many read timeouts aborts the run.
const MAX_SILENT_READS: u32 = 20;
/// Read timeout.
const READ_MS: i32 = 250;

/// Min, median, 99th percentile and max of `values` (sorted in place), or `None` when empty.
fn spread(values: &mut [u64]) -> Option<[u64; 4]> {
    if values.is_empty() {
        return None;
    }
    values.sort_unstable();
    let at = |percent: usize| values[(values.len() * percent / 100).min(values.len() - 1)];
    Some([values[0], at(50), at(99), values[values.len() - 1]])
}

fn line(label: &str, values: &mut [u64]) -> String {
    match spread(values) {
        Some([min, p50, p99, max]) => format!(
            "{label}: n={} min={min} p50={p50} p99={p99} max={max}",
            values.len()
        ),
        None => format!("{label}: no samples"),
    }
}

/// Reports per second. The count is a few thousand at most, far below the
/// 2^52 where `f64` stops being exact.
#[allow(clippy::cast_precision_loss)]
fn reports_per_second(count: u64, seconds: f64) -> f64 {
    count as f64 / seconds
}

/// Reports the controller dropped on the way, from the 6-bit frame counter:
/// consecutive reports normally differ by 1.
fn counter_skips(previous: u8, current: u8) -> u64 {
    u64::from(current.wrapping_sub(previous) & 0x3F).saturating_sub(1)
}

pub fn rate(filter: &DeviceFilter, index: usize, interval: u8, secs: u64) -> Result<()> {
    if !BT_INTERVALS.contains(&interval) {
        bail!("interval must be one of {BT_INTERVALS:?}");
    }
    let (mut dev, _) = open(filter, index)?;
    if dev.resolve_transport(1000)? != Transport::Bluetooth {
        bail!("this experiment needs the controller on Bluetooth (unplug the cable and press PS)");
    }
    let wanted = OutputState {
        bt_interval: interval,
        ..idle_output()
    };
    eprintln!("interval {interval}: activating, then measuring for {secs} s");
    prepare(&mut dev, wanted)?;

    let mut buf = [0u8; 128];
    let mut counters = ReportCounters::default();
    let mut gaps: Vec<u64> = Vec::new();
    let mut ts_deltas: Vec<u64> = Vec::new();
    let mut skipped = 0u64;
    let mut last_at: Option<Instant> = None;
    let mut last_full: Option<(u16, u8)> = None;
    let (mut silent, mut resend_failures) = (0u32, 0u32);

    let started = Instant::now();
    let mut last_send = started;
    while started.elapsed() < Duration::from_secs(secs) {
        if last_send.elapsed() >= RESEND_EVERY {
            if dev.send_output(&wanted).is_err() {
                resend_failures += 1;
            }
            last_send = Instant::now();
        }
        let n = dev.read_input(&mut buf, READ_MS)?;
        if n == 0 {
            silent += 1;
            if silent >= MAX_SILENT_READS {
                bail!("no report for {MAX_SILENT_READS} reads; is the controller still connected?");
            }
            last_at = None;
            last_full = None;
            continue;
        }
        silent = 0;
        let now = Instant::now();
        let parsed = parse_input(&buf[..n], Transport::Bluetooth);
        counters.record(&parsed);
        if let Ok(Parsed::Full(state)) = parsed {
            if let Some(previous) = last_at {
                gaps.push(u64::try_from(now.duration_since(previous).as_micros())?);
            }
            if let Some((timestamp, counter)) = last_full {
                ts_deltas.push(u64::from(state.timestamp.wrapping_sub(timestamp)));
                skipped += counter_skips(counter, state.basic.counter);
            }
            last_at = Some(now);
            last_full = Some((state.timestamp, state.basic.counter));
        }
    }
    let elapsed = started.elapsed().as_secs_f64();

    // Put the controller back on the default interval.
    let restored = dev.send_output(&idle_output()).is_ok();

    println!(
        "interval={interval} secs={elapsed:.1} reports={} rate={:.1}/s | {}",
        counters.accepted(),
        reports_per_second(counters.accepted(), elapsed),
        counters.summary()
    );
    println!("{}", line("read gap (us)", &mut gaps));
    println!(
        "{}",
        line("sensor timestamp delta (raw u16 units)", &mut ts_deltas)
    );
    println!("frame counter skips (reports lost before us): {skipped}");
    if resend_failures > 0 {
        println!("warning: {resend_failures} output resends failed");
    }
    if !restored {
        println!("warning: could not restore interval 0; switch the controller off and on");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spread_of_known_values() {
        let mut v: Vec<u64> = (1..=100).collect();
        assert_eq!(spread(&mut v), Some([1, 51, 100, 100]));
        let mut one = vec![7];
        assert_eq!(spread(&mut one), Some([7, 7, 7, 7]));
        assert_eq!(spread(&mut []), None);
    }

    #[test]
    fn rate_is_count_over_time() {
        assert!((reports_per_second(1840, 10.0) - 184.0).abs() < 1e-9);
    }

    #[test]
    fn spread_sorts_unordered_input() {
        let mut v = vec![9, 1, 5];
        assert_eq!(spread(&mut v).map(|s| (s[0], s[3])), Some((1, 9)));
    }

    #[test]
    fn counter_skips_handle_wraparound_and_gaps() {
        assert_eq!(counter_skips(10, 11), 0, "normal step");
        assert_eq!(counter_skips(63, 0), 0, "wraps at 64");
        assert_eq!(counter_skips(10, 13), 2, "two reports lost");
        assert_eq!(counter_skips(62, 1), 2);
        assert_eq!(counter_skips(5, 5), 0, "a repeat is not a loss");
    }
}
