//! Fixture line format: one report per line, lowercase hex, report ID first.

use std::fmt::Write;

/// Encodes a report as one lowercase hex line (no separators).
pub fn encode(report: &[u8]) -> String {
    let mut line = String::with_capacity(report.len() * 2);
    for byte in report {
        // Writing to a `String` cannot fail.
        let _ = write!(line, "{byte:02x}");
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_lowercase_with_padding() {
        assert_eq!(encode(&[0x01, 0x0A, 0xFF, 0x00]), "010aff00");
        assert_eq!(encode(&[]), "");
    }
}
