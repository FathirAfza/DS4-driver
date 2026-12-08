//! CRC32 used by Bluetooth reports.

/// CRC-32 (IEEE) over `[seed] + data`.
///
/// Bluetooth reports checksum the HID transaction header byte (`0xA1` input,
/// `0xA2` output, `0xA3` feature) followed by the report without its last four
/// bytes. RESEARCH §6, "CRC32 Bluetooth".
#[must_use]
pub fn crc32_with_seed(seed: u8, data: &[u8]) -> u32 {
    let mut hasher = crc32fast::Hasher::new();
    hasher.update(&[seed]);
    hasher.update(data);
    hasher.finalize()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consts::{CRC_SEED_FEATURE, CRC_SEED_INPUT, CRC_SEED_OUTPUT};

    /// Independent bitwise CRC-32 (reflected polynomial `0xEDB8_8320`), written
    /// separately from `crc32fast` so the two can check each other.
    fn crc32_reference(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFF_u32;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    #[test]
    fn reference_matches_standard_check_value() {
        // The canonical CRC-32 check value for "123456789".
        assert_eq!(crc32_reference(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn seeds_match_cheat_sheet() {
        assert_eq!(CRC_SEED_INPUT, 0xA1);
        assert_eq!(CRC_SEED_OUTPUT, 0xA2);
        assert_eq!(CRC_SEED_FEATURE, 0xA3);
    }

    #[test]
    fn seeded_crc_matches_reference() {
        let payload: Vec<u8> = (0..74u8)
            .map(|i| i.wrapping_mul(37).wrapping_add(11))
            .collect();
        for seed in [CRC_SEED_INPUT, CRC_SEED_OUTPUT, CRC_SEED_FEATURE] {
            let mut prefixed = vec![seed];
            prefixed.extend_from_slice(&payload);
            assert_eq!(crc32_with_seed(seed, &payload), crc32_reference(&prefixed));
        }
        assert_eq!(crc32_with_seed(0xA1, &[]), crc32_reference(&[0xA1]));
    }

    #[test]
    fn different_seeds_give_different_crc() {
        let data = [1u8, 2, 3, 4];
        assert_ne!(crc32_with_seed(0xA1, &data), crc32_with_seed(0xA2, &data));
    }
}
