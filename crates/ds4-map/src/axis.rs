//! Stick and trigger conversion (PLAN §5).

/// Centre of a DS4 stick axis (`0..=255`).
const CENTRE: i32 = 128;
/// Largest distance from the centre on the positive side (255 - 128).
const SPAN: f32 = 127.0;
/// Deadzone upper bound. Keeps the rescale divisor away from zero.
const MAX_DEADZONE: f32 = 0.99;

/// Limits a deadzone fraction to `0.0..=MAX_DEADZONE`; NaN counts as no deadzone.
fn sanitise(deadzone: f32) -> f32 {
    if deadzone.is_nan() {
        0.0
    } else {
        deadzone.clamp(0.0, MAX_DEADZONE)
    }
}

/// Converts one DS4 axis value to the Xbox range. Without deadzone: `0` gives
/// `-32768`, `128` gives `0`, `255` gives `32767`. With `invert` the axis is
/// flipped, which the Y axes need (DS4 grows downwards, Xbox upwards): `0`
/// gives `32767`, `255` gives `-32767`.
#[must_use]
pub fn axis(v: u8, invert: bool) -> i16 {
    let mut d = i32::from(v) - CENTRE; // -128..=127
    if invert {
        d = -d;
    }
    // d * 32767 / 127 is at most 33023 in magnitude, so it fits `i32`.
    let scaled = (d * 32767 / 127).clamp(-32768, 32767);
    i16::try_from(scaled).unwrap_or(0) // in range after the clamp
}

/// Normalises one axis so that `127` steps from the centre is `1.0`. The lowest
/// raw value reads slightly below `-1.0` (`-128 / 127`), as in [`axis`].
fn normalise(v: u8, invert: bool) -> f32 {
    let mut d = i32::from(v) - CENTRE;
    if invert {
        d = -d;
    }
    // `d` is in -128..=128, exact in f32.
    #[allow(clippy::cast_precision_loss)]
    let d = d as f32;
    d / SPAN
}

/// Converts a normalised value to `i16`, saturating at both ends.
fn to_i16(f: f32) -> i16 {
    // Clamped to the `i16` range first; a NaN would cast to 0.
    #[allow(clippy::cast_possible_truncation)]
    let v = (f * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
    v
}

/// Converts a DS4 stick (`x`, `y` in `0..=255`, Y down) to Xbox `(x, y)` (Y up)
/// with a radial deadzone: vectors shorter than `deadzone` (a fraction of full
/// deflection, `0.0..1.0`) give `(0, 0)`; longer ones are rescaled so the
/// output rises smoothly from `0` at the deadzone edge to full at the rim.
#[must_use]
pub fn stick(x: u8, y: u8, deadzone: f32) -> (i16, i16) {
    let dz = sanitise(deadzone);
    let nx = normalise(x, false);
    let ny = normalise(y, true);
    let mag = nx.hypot(ny);
    if mag <= dz || mag == 0.0 {
        return (0, 0);
    }
    // `mag` may exceed 1.0 in the corners; the components saturate, the length is not clamped.
    let scale = (mag - dz) / (1.0 - dz) / mag;
    (to_i16(nx * scale), to_i16(ny * scale))
}

/// Converts a DS4 trigger (`0..=255`) with a linear deadzone (a fraction,
/// `0.0..1.0`): at or below the deadzone gives `0`, then rises linearly to `255`.
#[must_use]
pub fn trigger(v: u8, deadzone: f32) -> u8 {
    let dz = sanitise(deadzone);
    let t = f32::from(v) / 255.0;
    if t <= dz {
        return 0;
    }
    let out = ((t - dz) / (1.0 - dz) * 255.0).round().clamp(0.0, 255.0);
    // `out` is in 0.0..=255.0 after the clamp.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let out = out as u8;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_endpoints_follow_plan() {
        // PLAN §5: 0 -> -32768, 128 -> 0, 255 -> 32767.
        assert_eq!(axis(0, false), -32768);
        assert_eq!(axis(128, false), 0);
        assert_eq!(axis(255, false), 32767);
        // Y is flipped: 0 -> 32767, 255 -> -32767.
        assert_eq!(axis(0, true), 32767);
        assert_eq!(axis(128, true), 0);
        assert_eq!(axis(255, true), -32767);
    }

    #[test]
    fn axis_is_monotonic() {
        let plain: Vec<i16> = (0..=255).map(|v| axis(v, false)).collect();
        assert!(plain.windows(2).all(|w| w[0] <= w[1]));
        let flipped: Vec<i16> = (0..=255).map(|v| axis(v, true)).collect();
        assert!(flipped.windows(2).all(|w| w[0] >= w[1]));
    }

    #[test]
    fn stick_without_deadzone_matches_axis() {
        // The float path may differ from the integer reference by one step (rounding).
        for v in 0..=255u8 {
            let (x, _) = stick(v, 128, 0.0);
            assert!(
                (i32::from(x) - i32::from(axis(v, false))).abs() <= 1,
                "x {v}: {x} vs {}",
                axis(v, false)
            );
            let (_, y) = stick(128, v, 0.0);
            assert!(
                (i32::from(y) - i32::from(axis(v, true))).abs() <= 1,
                "y {v}: {y} vs {}",
                axis(v, true)
            );
        }
        assert_eq!(stick(0, 128, 0.0).0, -32768);
        assert_eq!(stick(255, 128, 0.0).0, 32767);
        assert_eq!(stick(128, 0, 0.0).1, 32767, "up is positive");
        assert_eq!(stick(128, 255, 0.0).1, -32767, "down is negative");
        assert_eq!(stick(128, 128, 0.0), (0, 0));
    }

    #[test]
    fn deadzone_is_radial_not_per_axis() {
        // 8% of 127 is about 10 steps. A small push on both axes stays inside a
        // radial zone (length ~ 0.083) although each axis alone is below 0.08.
        assert_eq!(stick(128, 128, 0.08), (0, 0));
        assert_eq!(stick(138, 128, 0.08), (0, 0), "10 steps = 0.0787, inside");
        assert_eq!(stick(134, 122, 0.08), (0, 0), "diagonal, length 0.067");
        let (x, _) = stick(142, 128, 0.08);
        assert!(x > 0, "14 steps is outside the zone");
    }

    #[test]
    fn rescale_has_no_jump_at_the_edge() {
        // Just outside the zone the output is close to zero, not 8% of full scale.
        let (x, _) = stick(139, 128, 0.08); // 11 steps = 0.0866
        assert!(x > 0 && x < 1000, "expected a small value, got {x}");
        // Full deflection stays full.
        assert_eq!(stick(255, 128, 0.08).0, 32767);
        assert_eq!(stick(0, 128, 0.08).0, -32768);
        assert_eq!(stick(128, 0, 0.08).1, 32767);
    }

    #[test]
    fn deadzone_keeps_direction() {
        let (x, y) = stick(128 + 80, 128 - 80, 0.08); // right and up
        assert!(x > 0 && y > 0);
        assert!(
            (i32::from(x) - i32::from(y)).abs() <= 1,
            "45 degrees stays 45"
        );
        let (x, y) = stick(128 - 80, 128 + 80, 0.08); // left and down
        assert!(x < 0 && y < 0);
    }

    #[test]
    fn corners_reach_full_scale() {
        assert_eq!(stick(255, 0, 0.08), (32767, 32767));
        assert_eq!(stick(0, 255, 0.08), (-32768, -32768));
    }

    #[test]
    fn absurd_deadzone_does_not_divide_by_zero() {
        for dz in [-1.0, 0.0, 0.99, 1.0, 5.0, f32::NAN, f32::INFINITY] {
            let (x, y) = stick(255, 0, dz);
            assert!(x > 0 && y > 0, "dz {dz}: ({x}, {y})");
            assert!(trigger(255, dz) > 0, "dz {dz}");
        }
        // NaN behaves like no deadzone.
        assert_eq!(stick(200, 128, f32::NAN), stick(200, 128, 0.0));
    }

    #[test]
    fn trigger_deadzone_is_linear() {
        assert_eq!(trigger(0, 0.0), 0);
        assert_eq!(trigger(255, 0.0), 255);
        assert_eq!(trigger(100, 0.0), 100);
        // 2% of 255 = 5.1: values up to 5 are dead.
        for v in 0..=5 {
            assert_eq!(trigger(v, 0.02), 0, "v = {v}");
        }
        assert!(trigger(6, 0.02) > 0);
        assert_eq!(trigger(255, 0.02), 255);
        let levels: Vec<u8> = (0..=255).map(|v| trigger(v, 0.02)).collect();
        assert!(levels.windows(2).all(|w| w[0] <= w[1]), "monotonic");
    }
}
