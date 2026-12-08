//! The `HidHide` control-device contract, without any OS call.
//!
//! Ported from `Shared/HidHideIoctlContract.h` (MIT, (c) Eric Korff de Gidts):
//! `CTL_CODE(32769, 2048..=2057, METHOD_BUFFERED, FILE_READ_DATA)`. Lists travel as
//! `MULTI_SZ`: UTF-16 strings, each ending in NUL, with one more NUL closing the list.

/// `IoControlDeviceType` in the `HidHide` header.
const DEVICE_TYPE: u32 = 32769;
/// `METHOD_BUFFERED` (winioctl.h).
const METHOD_BUFFERED: u32 = 0;
/// `FILE_READ_DATA` (winioctl.h); `HidHide` uses it for every code, setters included.
const FILE_READ_DATA: u32 = 1;

/// The `CTL_CODE` macro of winioctl.h for `HidHide`'s device type.
const fn ctl_code(function: u32) -> u32 {
    (DEVICE_TYPE << 16) | (FILE_READ_DATA << 14) | (function << 2) | METHOD_BUFFERED
}

/// Reads the whitelist (programs that still see hidden devices).
pub const IOCTL_GET_WHITELIST: u32 = ctl_code(2048);
/// Replaces the whitelist.
pub const IOCTL_SET_WHITELIST: u32 = ctl_code(2049);
/// Reads the persistent blacklist (hidden device instance IDs).
pub const IOCTL_GET_BLACKLIST: u32 = ctl_code(2050);
/// Replaces the persistent blacklist.
pub const IOCTL_SET_BLACKLIST: u32 = ctl_code(2051);
/// Reads the global switch (one byte, 1 = hiding active).
pub const IOCTL_GET_ACTIVE: u32 = ctl_code(2052);
/// Sets the global switch. DS4Tray never calls it (ADR-0005).
pub const IOCTL_SET_ACTIVE: u32 = ctl_code(2053);
/// Adds devices that stay hidden only while the calling process runs.
pub const IOCTL_ADD_SESSION_BLACKLIST: u32 = ctl_code(2056);
/// Removes the calling process's session entries (no input, no output).
pub const IOCTL_CLR_SESSION_BLACKLIST: u32 = ctl_code(2057);

/// Encodes a list as `MULTI_SZ` bytes (UTF-16 little endian). Empty strings are
/// left out: the driver stops reading at the first empty string.
#[must_use]
pub fn encode_multi_sz(items: &[String]) -> Vec<u8> {
    let mut units: Vec<u16> = Vec::new();
    for item in items.iter().filter(|s| !s.is_empty()) {
        units.extend(item.encode_utf16());
        units.push(0);
    }
    units.push(0);
    // An empty list is two NULs ("\0\0"), as the driver expects.
    if units.len() == 1 {
        units.push(0);
    }
    units.iter().flat_map(|u| u.to_le_bytes()).collect()
}

/// Decodes `MULTI_SZ` bytes. Stops at the first empty string; a trailing odd
/// byte is ignored.
#[must_use]
pub fn decode_multi_sz(bytes: &[u8]) -> Vec<String> {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    units
        .split(|u| *u == 0)
        .take_while(|s| !s.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

fn same(a: &str, b: &str) -> bool {
    // Windows paths and instance IDs compare without case; the driver compares
    // session entries case-insensitively too.
    a.to_lowercase() == b.to_lowercase()
}

/// `list` plus every entry of `add` it does not hold yet, or `None` when
/// nothing would change. Entries of other programs are kept as they are.
#[must_use]
pub fn with_entries(list: &[String], add: &[String]) -> Option<Vec<String>> {
    let mut out = list.to_vec();
    for entry in add {
        if !entry.is_empty() && !out.iter().any(|e| same(e, entry)) {
            out.push(entry.clone());
        }
    }
    (out.len() != list.len()).then_some(out)
}

/// `list` without the entries of `remove`, or `None` when nothing would change.
#[must_use]
pub fn without_entries(list: &[String], remove: &[String]) -> Option<Vec<String>> {
    let out: Vec<String> = list
        .iter()
        .filter(|e| !remove.iter().any(|r| same(e, r)))
        .cloned()
        .collect();
    (out.len() != list.len()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioctl_codes_match_the_winioctl_layout() {
        // Worked out by hand: 0x8001 << 16 | FILE_READ_DATA << 14 | function << 2.
        assert_eq!(IOCTL_GET_WHITELIST, 0x8001_6000);
        assert_eq!(IOCTL_SET_WHITELIST, 0x8001_6004);
        assert_eq!(IOCTL_GET_BLACKLIST, 0x8001_6008);
        assert_eq!(IOCTL_SET_BLACKLIST, 0x8001_600C);
        assert_eq!(IOCTL_GET_ACTIVE, 0x8001_6010);
        assert_eq!(IOCTL_SET_ACTIVE, 0x8001_6014);
        assert_eq!(IOCTL_ADD_SESSION_BLACKLIST, 0x8001_6020);
        assert_eq!(IOCTL_CLR_SESSION_BLACKLIST, 0x8001_6024);
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn multi_sz_layout() {
        let bytes = encode_multi_sz(&strings(&["AB", "c"]));
        assert_eq!(bytes, [b'A', 0, b'B', 0, 0, 0, b'c', 0, 0, 0, 0, 0]);
        assert_eq!(encode_multi_sz(&[]), [0, 0, 0, 0]);
        // Empty strings would end the list early, so they are dropped.
        assert_eq!(encode_multi_sz(&strings(&["", "x"])), [b'x', 0, 0, 0, 0, 0]);
    }

    #[test]
    fn multi_sz_round_trips_including_non_ascii() {
        let list = strings(&[
            r"HID\VID_054C&PID_09CC\7&1&0000",
            r"\Device\HarddiskVolume3\Apps\Café\ds4tray.exe",
        ]);
        assert_eq!(decode_multi_sz(&encode_multi_sz(&list)), list);
        assert_eq!(decode_multi_sz(&[0, 0, 0, 0]), Vec::<String>::new());
        assert_eq!(decode_multi_sz(&[]), Vec::<String>::new());
        // Missing final terminator and an odd trailing byte are tolerated.
        assert_eq!(decode_multi_sz(&[b'a', 0, 7]), ["a"]);
    }

    #[test]
    fn adding_keeps_other_entries_and_skips_duplicates() {
        let list = strings(&["other-app", r"HID\VID_054C&PID_09CC\X"]);
        assert_eq!(
            with_entries(&list, &strings(&[r"hid\vid_054c&pid_09cc\x"])),
            None
        );
        assert_eq!(
            with_entries(&list, &strings(&["new"])),
            Some(strings(&["other-app", r"HID\VID_054C&PID_09CC\X", "new"]))
        );
        assert_eq!(with_entries(&list, &strings(&[""])), None);
    }

    #[test]
    fn removing_only_touches_our_entries() {
        let list = strings(&["other-app", "ours-1", "OURS-2"]);
        assert_eq!(
            without_entries(&list, &strings(&["ours-1", "ours-2"])),
            Some(strings(&["other-app"]))
        );
        assert_eq!(without_entries(&list, &strings(&["missing"])), None);
    }
}
