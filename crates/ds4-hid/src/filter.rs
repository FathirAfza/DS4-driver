//! VID/PID matching (PRD FR-01).

/// Sony vendor ID. RESEARCH §6, "Identidade device".
pub const SONY_VID: u16 = 0x054C;
/// DualShock 4 v1.
pub const PID_DS4_V1: u16 = 0x05C4;
/// DualShock 4 v2.
pub const PID_DS4_V2: u16 = 0x09CC;
/// Sony wireless adapter (dongle).
pub const PID_SONY_DONGLE: u16 = 0x0BA0;

const KNOWN_PIDS: [u16; 3] = [PID_DS4_V1, PID_DS4_V2, PID_SONY_DONGLE];

/// Decides which HID devices count as a DS4: the Sony IDs above plus an
/// allowlist of extra `(vid, pid)` pairs for clones.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceFilter {
    extra: Vec<(u16, u16)>,
}

impl DeviceFilter {
    /// Builds a filter with extra `(vid, pid)` pairs.
    #[must_use]
    pub fn new(extra: Vec<(u16, u16)>) -> Self {
        Self { extra }
    }

    /// True when the pair is a known DS4 or on the allowlist.
    #[must_use]
    pub fn matches(&self, vid: u16, pid: u16) -> bool {
        (vid == SONY_VID && KNOWN_PIDS.contains(&pid)) || self.extra.contains(&(vid, pid))
    }
}

/// Parses `VID:PID` in hex, for example `054c:09cc` or `0x054C:0x09CC`.
#[must_use]
pub fn parse_vid_pid(text: &str) -> Option<(u16, u16)> {
    let (vid, pid) = text.split_once(':')?;
    let hex = |part: &str| {
        let digits = part
            .strip_prefix("0x")
            .or_else(|| part.strip_prefix("0X"))
            .unwrap_or(part);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u16::from_str_radix(digits, 16).ok()
    };
    Some((hex(vid)?, hex(pid)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_sony_ids_match() {
        let filter = DeviceFilter::default();
        assert!(filter.matches(0x054C, 0x05C4));
        assert!(filter.matches(0x054C, 0x09CC));
        assert!(filter.matches(0x054C, 0x0BA0));
    }

    #[test]
    fn other_devices_do_not_match() {
        let filter = DeviceFilter::default();
        assert!(!filter.matches(0x054C, 0x0CE6), "DualSense is not a DS4");
        assert!(!filter.matches(0x045E, 0x05C4), "right PID, wrong vendor");
        assert!(!filter.matches(0x1234, 0x5678));
    }

    #[test]
    fn allowlist_extends_the_filter() {
        let filter = DeviceFilter::new(vec![(0x1234, 0x5678)]);
        assert!(filter.matches(0x1234, 0x5678));
        assert!(!filter.matches(0x1234, 0x5679));
        assert!(filter.matches(0x054C, 0x09CC), "built-in IDs still match");
    }

    #[test]
    fn vid_pid_parsing() {
        assert_eq!(parse_vid_pid("054c:09cc"), Some((0x054C, 0x09CC)));
        assert_eq!(parse_vid_pid("0x054C:0X09cc"), Some((0x054C, 0x09CC)));
        assert_eq!(parse_vid_pid("1:2"), Some((1, 2)));
        for bad in [
            "",
            ":",
            "054c",
            "054c:",
            ":09cc",
            "zz:09cc",
            "10000:1",
            "054c:09cc:1",
            "+1:2",
        ] {
            assert_eq!(parse_vid_pid(bad), None, "{bad:?}");
        }
    }
}
