//! Placeholder tray icons drawn in code (PRD §8, five states).
//!
//! These stand in until the figcraft design is exported to `assets/` (PLAN M5,
//! design prerequisite). Each state has its own badge shape, so states stay
//! distinguishable without colour.

use crate::view::IconKind;

/// Icon size in pixels. Windows scales it for the tray's DPI.
pub const SIZE: u32 = 32;
/// [`SIZE`] as the integer type the pixel loops use.
const SIZE16: u16 = 32;

type Rgba = [f32; 4];

const OUTLINE: Rgba = [0.10, 0.10, 0.12, 1.0];
const FILL: Rgba = [0.93, 0.93, 0.95, 1.0];
const IDLE_GREY: Rgba = [0.55, 0.55, 0.58, 1.0];
const BLUE: Rgba = [0.18, 0.45, 0.95, 1.0];
const YELLOW: Rgba = [0.98, 0.78, 0.10, 1.0];
const RED: Rgba = [0.90, 0.18, 0.18, 1.0];

/// Signed distance to a circle.
fn circle(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> f32 {
    (x - cx).hypot(y - cy) - r
}

/// Signed distance to a rounded rectangle.
fn rrect(x: f32, y: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (x - cx).abs() - (hw - r);
    let qy = (y - cy).abs() - (hh - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

/// Signed distance to the controller silhouette: a body and two grips.
fn pad(x: f32, y: f32) -> f32 {
    rrect(x, y, 16.0, 13.0, 12.0, 5.5, 4.0)
        .min(circle(x, y, 8.5, 18.0, 6.0))
        .min(circle(x, y, 23.5, 18.0, 6.0))
}

/// Pixel coverage for a distance: 1 inside, 0 outside, a one pixel blend at the edge.
fn cover(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

fn paint(px: &mut Rgba, color: Rgba, coverage: f32) {
    let a = color[3] * coverage;
    let dst_a = px[3];
    let out_a = a + dst_a * (1.0 - a);
    if out_a <= 0.0 {
        return;
    }
    for (dst, src) in px.iter_mut().zip(color).take(3) {
        *dst = (src * a + *dst * dst_a * (1.0 - a)) / out_a;
    }
    px[3] = out_a;
}

/// Distance to a triangle with an exclamation mark cut out is overkill at this
/// size; this is a plain upward triangle (inside test via edge functions).
fn triangle(x: f32, y: f32, cx: f32, top: f32, bottom: f32, half: f32) -> f32 {
    // Left and right edges as lines; positive outside.
    let h = bottom - top;
    let t = ((y - top) / h).clamp(0.0, 1.0);
    let edge = (x - cx).abs() - half * t;
    let vertical = (top - y).max(y - bottom);
    edge.max(vertical)
}

/// The accent shown on the lightbar stripe.
fn accent(kind: IconKind) -> Rgba {
    match kind {
        IconKind::Idle => IDLE_GREY,
        IconKind::Usb | IconKind::Bluetooth => BLUE,
        IconKind::LowBattery => YELLOW,
        IconKind::Error => RED,
    }
}

fn badge(px: &mut Rgba, kind: IconKind, x: f32, y: f32) {
    // A light halo behind every badge keeps it readable on dark and light taskbars.
    let halo = circle(x, y, 24.0, 24.0, 8.0);
    if matches!(kind, IconKind::Idle) {
        return;
    }
    paint(px, FILL, cover(halo));
    match kind {
        IconKind::Idle => {}
        // Plug: a block with two prongs.
        IconKind::Usb => {
            paint(px, OUTLINE, cover(rrect(x, y, 24.0, 25.5, 4.0, 3.0, 1.0)));
            paint(px, OUTLINE, cover(rrect(x, y, 22.0, 20.5, 0.9, 2.0, 0.3)));
            paint(px, OUTLINE, cover(rrect(x, y, 26.0, 20.5, 0.9, 2.0, 0.3)));
        }
        // Rune holder: a filled circle with a light vertical stroke.
        IconKind::Bluetooth => {
            paint(px, BLUE, cover(circle(x, y, 24.0, 24.0, 6.0)));
            paint(px, FILL, cover(rrect(x, y, 24.0, 24.0, 0.8, 3.5, 0.3)));
        }
        // Hollow battery with a single sliver left.
        IconKind::LowBattery => {
            let body = rrect(x, y, 23.5, 24.0, 5.5, 3.5, 1.0);
            paint(px, OUTLINE, cover(body));
            paint(px, FILL, cover(body + 1.4));
            paint(px, OUTLINE, cover(rrect(x, y, 29.4, 24.0, 0.8, 1.5, 0.3)));
            paint(px, RED, cover(rrect(x, y, 19.8, 24.0, 1.1, 1.6, 0.3)));
        }
        // Warning triangle with a bar and a dot.
        IconKind::Error => {
            paint(px, OUTLINE, cover(triangle(x, y, 24.0, 17.0, 31.0, 7.5)));
            paint(px, RED, cover(triangle(x, y, 24.0, 18.6, 29.8, 6.0)));
            paint(px, FILL, cover(rrect(x, y, 24.0, 24.2, 0.7, 2.2, 0.3)));
            paint(px, FILL, cover(circle(x, y, 24.0, 28.0, 0.9)));
        }
    }
}

/// Renders the icon for `kind` as `SIZE × SIZE` RGBA bytes.
#[must_use]
pub fn render(kind: IconKind) -> Vec<u8> {
    let mut out = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for row in 0..SIZE16 {
        for col in 0..SIZE16 {
            let (x, y) = (f32::from(col) + 0.5, f32::from(row) + 0.5);
            let mut px: Rgba = [0.0; 4];
            let d = pad(x, y);
            let connected = !matches!(kind, IconKind::Idle);
            if connected {
                paint(&mut px, FILL, cover(d));
                // Lightbar stripe across the top of the body.
                paint(
                    &mut px,
                    accent(kind),
                    cover(d + 1.0).min(cover(rrect(x, y, 16.0, 10.5, 8.0, 1.2, 0.6))),
                );
            }
            // Outline ring; the idle icon is the ring alone.
            let ring = cover(d.abs() - 0.9);
            paint(&mut px, if connected { OUTLINE } else { IDLE_GREY }, ring);
            badge(&mut px, kind, x, y);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            // Clamped to 0..=1 first, so the value is in 0..=255.
            out.extend(px.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [IconKind; 5] = [
        IconKind::Idle,
        IconKind::Usb,
        IconKind::Bluetooth,
        IconKind::LowBattery,
        IconKind::Error,
    ];

    #[test]
    fn the_two_size_constants_agree() {
        assert_eq!(u32::from(SIZE16), SIZE);
    }

    #[test]
    fn every_icon_has_the_right_length_and_some_ink() {
        for kind in ALL {
            let rgba = render(kind);
            assert_eq!(rgba.len(), (SIZE * SIZE * 4) as usize, "{kind:?}");
            assert!(
                rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 200),
                "{kind:?} is invisible"
            );
        }
    }

    #[test]
    fn states_differ_without_colour() {
        // Grey-scale view (alpha and brightness): what a colour-blind user sees.
        let grey = |kind: IconKind| -> Vec<(u8, u16)> {
            render(kind)
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| {
                    let luma = u16::from(p[0]) * 3 + u16::from(p[1]) * 6 + u16::from(p[2]);
                    (p[3], luma / 10)
                })
                .collect()
        };
        let views: Vec<_> = ALL.iter().map(|k| grey(*k)).collect();
        for i in 0..views.len() {
            for j in (i + 1)..views.len() {
                assert_ne!(views[i], views[j], "{:?} vs {:?}", ALL[i], ALL[j]);
            }
        }
    }
}
