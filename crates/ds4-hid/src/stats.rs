//! Report counters and link mode (PRD FR-02, FR-03).

use ds4_proto::{ParseError, Parsed};

/// How much the controller tells us.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkMode {
    /// Full reports: sticks, buttons, battery, touch, IMU.
    Full,
    /// Minimal reports: sticks, buttons and triggers only (degraded mode).
    Minimal,
}

impl LinkMode {
    /// The mode a parsed report belongs to.
    #[must_use]
    pub fn of(parsed: &Parsed) -> Self {
        match parsed {
            Parsed::Full(_) => Self::Full,
            Parsed::Minimal(_) => Self::Minimal,
        }
    }
}

/// Tallies what the parser did with each input report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReportCounters {
    /// Full reports accepted.
    pub full: u64,
    /// Minimal reports accepted.
    pub minimal: u64,
    /// Bluetooth reports dropped for a CRC mismatch.
    pub bad_crc: u64,
    /// Bluetooth reports dropped for a missing HID-data flag.
    pub missing_hid_flag: u64,
    /// Any other rejection (too short, unknown ID).
    pub other_rejected: u64,
}

impl ReportCounters {
    /// Records one parse result.
    pub fn record(&mut self, result: &Result<Parsed, ParseError>) {
        match result {
            Ok(Parsed::Full(_)) => self.full += 1,
            Ok(Parsed::Minimal(_)) => self.minimal += 1,
            Err(ParseError::BadCrc { .. }) => self.bad_crc += 1,
            Err(ParseError::MissingHidFlag) => self.missing_hid_flag += 1,
            Err(ParseError::TooShort(_) | ParseError::UnknownReportId(_)) => {
                self.other_rejected += 1;
            }
        }
    }

    /// Reports the parser accepted.
    #[must_use]
    pub fn accepted(&self) -> u64 {
        self.full + self.minimal
    }

    /// Reports the parser rejected.
    #[must_use]
    pub fn rejected(&self) -> u64 {
        self.bad_crc + self.missing_hid_flag + self.other_rejected
    }

    /// Every report seen.
    #[must_use]
    pub fn total(&self) -> u64 {
        self.accepted() + self.rejected()
    }

    /// True when only minimal reports were ever accepted: the controller never
    /// left degraded mode.
    #[must_use]
    pub fn degraded(&self) -> bool {
        self.minimal > 0 && self.full == 0
    }

    /// One-line summary for logs and the CLI.
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "{} reports: full={} minimal={} rejected={} (bad_crc={} missing_hid_flag={} other={})",
            self.total(),
            self.full,
            self.minimal,
            self.rejected(),
            self.bad_crc,
            self.missing_hid_flag,
            self.other_rejected
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ds4_proto::{BasicState, InputState};

    fn full() -> Parsed {
        Parsed::Full(InputState::default())
    }

    fn minimal() -> Parsed {
        Parsed::Minimal(BasicState::default())
    }

    #[test]
    fn counts_each_outcome_separately() {
        let mut c = ReportCounters::default();
        c.record(&Ok(full()));
        c.record(&Ok(full()));
        c.record(&Ok(minimal()));
        c.record(&Err(ParseError::BadCrc {
            expected: 1,
            actual: 2,
        }));
        c.record(&Err(ParseError::MissingHidFlag));
        c.record(&Err(ParseError::TooShort(3)));
        c.record(&Err(ParseError::UnknownReportId(9)));
        assert_eq!((c.full, c.minimal), (2, 1));
        assert_eq!((c.bad_crc, c.missing_hid_flag, c.other_rejected), (1, 1, 2));
        assert_eq!((c.accepted(), c.rejected(), c.total()), (3, 4, 7));
    }

    #[test]
    fn degraded_means_minimal_without_any_full_report() {
        let mut c = ReportCounters::default();
        assert!(!c.degraded(), "no reports is not degraded");
        c.record(&Ok(minimal()));
        assert!(c.degraded());
        c.record(&Ok(full()));
        assert!(!c.degraded());
    }

    #[test]
    fn summary_mentions_every_counter() {
        let mut c = ReportCounters::default();
        c.record(&Err(ParseError::BadCrc {
            expected: 1,
            actual: 2,
        }));
        let text = c.summary();
        assert!(text.starts_with("1 reports"), "{text}");
        assert!(text.contains("bad_crc=1"), "{text}");
    }

    #[test]
    fn link_mode_follows_the_parsed_variant() {
        assert_eq!(
            LinkMode::of(&Parsed::Full(InputState::default())),
            LinkMode::Full
        );
        assert_eq!(
            LinkMode::of(&Parsed::Minimal(BasicState::default())),
            LinkMode::Minimal
        );
    }
}
