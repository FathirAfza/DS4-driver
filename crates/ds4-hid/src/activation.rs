//! What happened while switching a Bluetooth controller into full report mode.
//!
//! The recipe (RESEARCH §6, cross-checked with SDL): read feature report `0x02`
//! and `0x05`, send an output report `0x11`, then wait for `0x11` input
//! reports. Nothing here is guessed silently: every step's outcome is kept so
//! hardware runs show exactly which step the controller or Windows rejected.

use crate::stats::LinkMode;

/// A successful feature report read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeatureRead {
    /// Buffer length that Windows accepted (some drivers insist on a size).
    pub buffer_len: usize,
    /// Bytes returned, report ID included.
    pub bytes: usize,
}

/// How output reports reach the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMethod {
    /// `WriteFile` (hidapi `write`). The default.
    Write,
    /// `HidD_SetOutputReport` (hidapi `send_output_report`). Fallback for
    /// Bluetooth if `write` fails (PLAN risk table).
    SetOutputReport,
}

impl OutputMethod {
    fn name(self) -> &'static str {
        match self {
            Self::Write => "write",
            Self::SetOutputReport => "set_output_report",
        }
    }
}

/// Outcome of [`crate::Ds4Device::activate_bluetooth`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activation {
    /// Feature report `0x02` (the report that wakes full mode in some stacks).
    pub feature_0x02: Result<FeatureRead, String>,
    /// Feature report `0x05` (Bluetooth calibration).
    pub feature_0x05: Result<FeatureRead, String>,
    /// The initial output report `0x11`, and the method that carried it.
    pub output: Result<OutputMethod, String>,
    /// Best mode seen while waiting; `None` when no usable report arrived.
    pub mode: Option<LinkMode>,
    /// ID and length of the first input report after activation.
    pub first_report: Option<(u8, usize)>,
    /// Reports the parser rejected while waiting.
    pub rejected: u32,
    /// A read error that cut the wait short.
    pub read_error: Option<String>,
    /// Activation rounds used (a round is retried when full mode was not reached).
    pub rounds: u32,
}

impl Activation {
    pub(crate) fn empty() -> Self {
        Self {
            feature_0x02: Err("not attempted".to_owned()),
            feature_0x05: Err("not attempted".to_owned()),
            output: Err("not attempted".to_owned()),
            mode: None,
            first_report: None,
            rejected: 0,
            read_error: None,
            rounds: 1,
        }
    }

    /// Human-readable log lines, one per step.
    #[must_use]
    pub fn summary(&self) -> Vec<String> {
        let feature = |id: &str, r: &Result<FeatureRead, String>| match r {
            Ok(f) => format!(
                "feature {id}: ok ({} bytes, buffer {})",
                f.bytes, f.buffer_len
            ),
            Err(e) => format!("feature {id}: failed: {e}"),
        };
        let output = match &self.output {
            Ok(method) => format!("output 0x11: ok via {}", method.name()),
            Err(e) => format!("output 0x11: failed: {e}"),
        };
        let mode = match (self.mode, self.first_report) {
            (Some(LinkMode::Full), Some((id, len))) => {
                format!("mode: full (first report {id:#04x}, {len} bytes)")
            }
            (Some(LinkMode::Minimal), Some((id, len))) => format!(
                "mode: minimal, degraded (first report {id:#04x}, {len} bytes); \
                 only sticks, buttons and triggers are available"
            ),
            (Some(mode), None) => format!("mode: {mode:?}"),
            (None, Some((id, len))) => format!(
                "mode: none usable (first report {id:#04x}, {len} bytes, {} rejected)",
                self.rejected
            ),
            (None, None) => "mode: none (no input report arrived)".to_owned(),
        };
        let mut lines = vec![
            feature("0x02", &self.feature_0x02),
            feature("0x05", &self.feature_0x05),
            output,
            mode,
        ];
        if self.rounds > 1 {
            lines.push(format!("activation took {} rounds", self.rounds));
        }
        if let Some(e) = &self.read_error {
            lines.push(format!("read error while waiting: {e}"));
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Activation {
        Activation {
            feature_0x02: Ok(FeatureRead {
                buffer_len: 64,
                bytes: 37,
            }),
            feature_0x05: Err("hid error: timeout".to_owned()),
            output: Ok(OutputMethod::SetOutputReport),
            mode: Some(LinkMode::Full),
            first_report: Some((0x11, 78)),
            rejected: 0,
            read_error: None,
            rounds: 1,
        }
    }

    #[test]
    fn summary_reports_every_step() {
        let lines = sample().summary();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0], "feature 0x02: ok (37 bytes, buffer 64)");
        assert_eq!(lines[1], "feature 0x05: failed: hid error: timeout");
        assert_eq!(lines[2], "output 0x11: ok via set_output_report");
        assert_eq!(lines[3], "mode: full (first report 0x11, 78 bytes)");
    }

    #[test]
    fn summary_flags_degraded_mode_and_read_errors() {
        let mut a = sample();
        a.mode = Some(LinkMode::Minimal);
        a.first_report = Some((0x01, 10));
        a.read_error = Some("device gone".to_owned());
        let lines = a.summary();
        assert!(lines[3].starts_with("mode: minimal, degraded"), "{lines:?}");
        assert!(lines[3].contains("0x01, 10 bytes"), "{lines:?}");
        assert_eq!(lines[4], "read error while waiting: device gone");
    }

    #[test]
    fn summary_handles_silence_and_unusable_reports() {
        let mut a = Activation::empty();
        assert_eq!(
            a.summary()[3],
            "mode: none (no input report arrived)".to_owned()
        );
        a.first_report = Some((0x07, 20));
        a.rejected = 3;
        assert!(a.summary()[3].contains("3 rejected"), "{:?}", a.summary());
    }
}
