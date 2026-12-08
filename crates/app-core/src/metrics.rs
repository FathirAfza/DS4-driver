//! Latency statistics for the hot path, without allocating per sample.
//!
//! The measured interval is "HID read finished" to "state submitted to the
//! backend" (PRD §7). Radio, USB polling and the driver are not included.

use std::time::Duration;

/// Width of one histogram bucket in microseconds.
const BUCKET_US: u64 = 5;
/// Number of buckets: covers `0..10 ms`, anything slower lands in the last one.
const BUCKETS: usize = 2000;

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
    /// Creates an empty window.
    #[must_use]
    pub fn new() -> Self {
        Self {
            buckets: vec![0; BUCKETS].into_boxed_slice(),
            count: 0,
            min_us: u64::MAX,
            max_us: 0,
        }
    }

    /// Adds one sample. Does not allocate.
    pub fn record(&mut self, sample: Duration) {
        let us = u64::try_from(sample.as_micros()).unwrap_or(u64::MAX);
        let index = usize::try_from(us / BUCKET_US).map_or(BUCKETS - 1, |i| i.min(BUCKETS - 1));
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
                if i == BUCKETS - 1 {
                    return self.max_us;
                }
                let upper = (u64::try_from(i).unwrap_or(u64::MAX) + 1) * BUCKET_US;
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
}
