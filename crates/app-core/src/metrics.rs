//! Latency statistics for the hot path, without allocating per sample.
//!
//! The measured interval is "HID read finished" to "state submitted to the
//! backend" (PRD §7). Radio, USB polling and the driver are not included.
//! [`OutputTiming`] adds what M4b needs: how long output writes take and how
//! the gaps between input reads look around them.

use std::time::{Duration, Instant};

/// Default bucket width in microseconds.
const BUCKET_US: u64 = 5;
/// Default number of buckets: covers `0..10 ms`, anything slower lands in the last one.
const BUCKETS: usize = 2000;
/// Bucket width for report gaps: `50 us` x 2000 covers `0..100 ms`.
const GAP_BUCKET_US: u64 = 50;

/// Summary of one measuring window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatencySummary {
    /// Samples in the window.
    pub count: u64,
    /// Fastest sample, in microseconds.
    pub min_us: u64,
    /// Median, in microseconds (bucket upper edge, 5 µs resolution).
    pub p50_us: u64,
    /// 99th percentile, in microseconds (bucket upper edge, 5 µs resolution).
    pub p99_us: u64,
    /// Slowest sample, in microseconds.
    pub max_us: u64,
}

/// Fixed-size latency histogram. The bucket array is allocated once in [`LatencyWindow::new`].
#[derive(Debug)]
pub struct LatencyWindow {
    buckets: Box<[u32]>,
    bucket_us: u64,
    count: u64,
    min_us: u64,
    max_us: u64,
}

impl Default for LatencyWindow {
    fn default() -> Self {
        Self::new()
    }
}

impl LatencyWindow {
    /// Creates an empty window with 5 us buckets covering `0..10 ms`.
    #[must_use]
    pub fn new() -> Self {
        Self::with_range(BUCKET_US, BUCKETS)
    }

    /// Creates an empty window with `buckets` buckets of `bucket_us` microseconds
    /// each. Slower samples land in the last bucket; the maximum stays exact.
    ///
    /// # Panics
    ///
    /// Panics if `bucket_us` or `buckets` is zero (a programming error).
    #[must_use]
    pub fn with_range(bucket_us: u64, buckets: usize) -> Self {
        assert!(bucket_us > 0 && buckets > 0, "empty histogram range");
        Self {
            buckets: vec![0; buckets].into_boxed_slice(),
            bucket_us,
            count: 0,
            min_us: u64::MAX,
            max_us: 0,
        }
    }

    /// Adds one sample. Does not allocate.
    pub fn record(&mut self, sample: Duration) {
        let us = u64::try_from(sample.as_micros()).unwrap_or(u64::MAX);
        let last = self.buckets.len() - 1;
        let index = usize::try_from(us / self.bucket_us).map_or(last, |i| i.min(last));
        self.buckets[index] = self.buckets[index].saturating_add(1);
        self.count += 1;
        self.min_us = self.min_us.min(us);
        self.max_us = self.max_us.max(us);
    }

    /// Number of samples since the last [`LatencyWindow::reset`].
    #[must_use]
    pub fn count(&self) -> u64 {
        self.count
    }

    /// Summary of the window, or `None` when it is empty.
    #[must_use]
    pub fn summary(&self) -> Option<LatencySummary> {
        if self.count == 0 {
            return None;
        }
        Some(LatencySummary {
            count: self.count,
            min_us: self.min_us,
            p50_us: self.percentile(50),
            p99_us: self.percentile(99),
            max_us: self.max_us,
        })
    }

    /// Smallest bucket upper edge that covers `percent` of the samples, never
    /// above the real maximum.
    fn percentile(&self, percent: u64) -> u64 {
        let rank = (self.count * percent).div_ceil(100).max(1);
        let mut seen = 0u64;
        for (i, &n) in self.buckets.iter().enumerate() {
            seen += u64::from(n);
            if seen >= rank {
                // The last bucket is open-ended: its only honest upper bound is the maximum.
                if i == self.buckets.len() - 1 {
                    return self.max_us;
                }
                let upper = (u64::try_from(i).unwrap_or(u64::MAX) + 1) * self.bucket_us;
                return upper.min(self.max_us).max(self.min_us);
            }
        }
        self.max_us
    }

    /// Empties the window for the next interval.
    pub fn reset(&mut self) {
        self.buckets.fill(0);
        self.count = 0;
        self.min_us = u64::MAX;
        self.max_us = 0;
    }
}

/// Output write durations and the gaps between input reads, split by whether
/// the iteration before the gap sent an output report.
///
/// Reading how to use it: while a write blocks the session thread, the next
/// input report waits, so the write duration is the extra delay that report can
/// suffer. A blocked read loop also shows as bursts: the gap after a write gets
/// shorter than usual (reports queued up) before the next one is back to normal.
/// Gaps across read timeouts are not recorded.
#[derive(Debug)]
pub struct OutputTiming {
    write: LatencyWindow,
    gap_plain: LatencyWindow,
    gap_after_write: LatencyWindow,
    last_read: Option<Instant>,
    wrote_since_read: bool,
}

/// What [`OutputTiming::summaries`] returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimingSummaries {
    /// Duration of output writes.
    pub write: Option<LatencySummary>,
    /// Gaps between reads where no write happened in between.
    pub gap_plain: Option<LatencySummary>,
    /// Gaps between reads that follow an iteration which wrote.
    pub gap_after_write: Option<LatencySummary>,
}

impl Default for OutputTiming {
    fn default() -> Self {
        Self::new()
    }
}

impl OutputTiming {
    /// Creates empty windows (the buffers are allocated here, once).
    #[must_use]
    pub fn new() -> Self {
        Self {
            write: LatencyWindow::new(),
            gap_plain: LatencyWindow::with_range(GAP_BUCKET_US, BUCKETS),
            gap_after_write: LatencyWindow::with_range(GAP_BUCKET_US, BUCKETS),
            last_read: None,
            wrote_since_read: false,
        }
    }

    /// Records how long an output write took and remembers that the next gap follows a write.
    pub fn record_write(&mut self, took: Duration) {
        self.write.record(took);
        self.wrote_since_read = true;
    }

    /// Records a successful read that finished at `at`.
    pub fn record_read(&mut self, at: Instant) {
        if let Some(previous) = self.last_read {
            let gap = at.saturating_duration_since(previous);
            if self.wrote_since_read {
                self.gap_after_write.record(gap);
            } else {
                self.gap_plain.record(gap);
            }
        }
        self.last_read = Some(at);
        self.wrote_since_read = false;
    }

    /// Call after a read timeout: the next gap would span the silence, so it is skipped.
    pub fn skip_next_gap(&mut self) {
        self.last_read = None;
        self.wrote_since_read = false;
    }

    /// Statistics so far.
    #[must_use]
    pub fn summaries(&self) -> TimingSummaries {
        TimingSummaries {
            write: self.write.summary(),
            gap_plain: self.gap_plain.summary(),
            gap_after_write: self.gap_after_write.summary(),
        }
    }

    /// Starts a new window. Keeps the last read time so the first gap of the
    /// new window is still measured.
    pub fn reset(&mut self) {
        self.write.reset();
        self.gap_plain.reset();
        self.gap_after_write.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn us(n: u64) -> Duration {
        Duration::from_micros(n)
    }

    #[test]
    fn empty_window_has_no_summary() {
        assert_eq!(LatencyWindow::new().summary(), None);
    }

    #[test]
    fn single_sample_is_every_statistic() {
        let mut w = LatencyWindow::new();
        w.record(us(123));
        let s = w.summary().unwrap();
        assert_eq!((s.count, s.min_us, s.max_us), (1, 123, 123));
        assert_eq!(
            (s.p50_us, s.p99_us),
            (123, 123),
            "clamped to the real extremes"
        );
    }

    #[test]
    fn percentiles_of_a_known_distribution() {
        let mut w = LatencyWindow::new();
        // 1..=100 microseconds, one sample each.
        for n in 1..=100 {
            w.record(us(n));
        }
        let s = w.summary().unwrap();
        assert_eq!((s.count, s.min_us, s.max_us), (100, 1, 100));
        // Upper bucket edges at 5 us resolution: the 50th sample (50 us) sits in
        // bucket 10 (50..55), the 99th (99 us) in bucket 19 (95..100).
        assert_eq!(s.p50_us, 55);
        assert_eq!(s.p99_us, 100);
    }

    #[test]
    fn one_slow_outlier_moves_max_but_not_p50() {
        let mut w = LatencyWindow::new();
        for _ in 0..999 {
            w.record(us(40));
        }
        w.record(us(8_000));
        let s = w.summary().unwrap();
        assert!(s.p50_us <= 45);
        assert!(s.p99_us <= 45, "1 in 1000 is above the 99th percentile");
        assert_eq!(s.max_us, 8_000);
    }

    #[test]
    fn slow_samples_beyond_the_range_are_counted_not_lost() {
        let mut w = LatencyWindow::new();
        w.record(Duration::from_secs(2));
        w.record(us(10));
        let s = w.summary().unwrap();
        assert_eq!(s.count, 2);
        assert_eq!(s.max_us, 2_000_000);
        assert_eq!(s.p99_us, 2_000_000);
    }

    #[test]
    fn reset_starts_a_fresh_window() {
        let mut w = LatencyWindow::new();
        w.record(us(500));
        w.reset();
        assert_eq!(w.count(), 0);
        assert_eq!(w.summary(), None);
        w.record(us(7));
        assert_eq!(w.summary().unwrap().max_us, 7);
    }

    #[test]
    fn custom_range_window_reports_its_own_resolution() {
        let mut w = LatencyWindow::with_range(50, 2000);
        w.record(us(5_400));
        w.record(us(5_450));
        let s = w.summary().unwrap();
        assert_eq!((s.min_us, s.max_us), (5_400, 5_450));
        assert!(s.p50_us >= 5_400 && s.p50_us <= 5_450, "{s:?}");
        // 100 ms and beyond land in the open-ended last bucket.
        w.record(Duration::from_secs(1));
        assert_eq!(w.summary().unwrap().max_us, 1_000_000);
    }

    #[test]
    fn gaps_are_split_by_whether_a_write_happened() {
        let base = Instant::now();
        let at = |ms: u64| base + Duration::from_millis(ms);
        let mut t = OutputTiming::new();
        t.record_read(at(0)); // first read: no gap yet
        t.record_read(at(5)); // plain gap 5 ms
        t.record_write(Duration::from_micros(300));
        t.record_read(at(6)); // gap after write: 1 ms (reports had queued up)
        t.record_read(at(11)); // plain again
        let s = t.summaries();
        assert_eq!(s.write.unwrap().count, 1);
        assert_eq!(s.write.unwrap().max_us, 300);
        assert_eq!(s.gap_plain.unwrap().count, 2);
        assert_eq!(s.gap_after_write.unwrap().count, 1);
        assert_eq!(s.gap_after_write.unwrap().max_us, 1_000);
    }

    #[test]
    fn a_timeout_skips_the_gap_that_would_span_it() {
        let base = Instant::now();
        let mut t = OutputTiming::new();
        t.record_read(base);
        t.skip_next_gap();
        t.record_read(base + Duration::from_secs(5));
        assert_eq!(t.summaries().gap_plain, None);
        t.record_read(base + Duration::from_secs(5) + Duration::from_millis(5));
        assert_eq!(t.summaries().gap_plain.unwrap().count, 1);
    }

    #[test]
    fn reset_clears_counts_but_keeps_the_last_read() {
        let base = Instant::now();
        let mut t = OutputTiming::new();
        t.record_read(base);
        t.record_write(Duration::from_micros(10));
        t.reset();
        assert_eq!(t.summaries().write, None);
        t.record_read(base + Duration::from_millis(5));
        // The write flag is still set, so this gap counts as "after write".
        assert_eq!(t.summaries().gap_after_write.unwrap().count, 1);
    }
}
