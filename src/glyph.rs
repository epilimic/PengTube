//! The video controls' icons, drawn on the controls row and, for a moment after a press, over
//! the video.

use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Play,
    Pause,
    Back,
    Forward,
    Next,
}

/// A triangle as three corners, and a bar as its left, top, right and bottom, on a square from -1
/// to 1 across and down.
type Triangle = [(f32, f32); 3];
type Bar = (f32, f32, f32, f32);

impl Glyph {
    /// The shapes it is made of.
    fn shapes(self) -> (&'static [Triangle], &'static [Bar]) {
        match self {
            Glyph::Play => (&[[(-0.55, -0.8), (0.8, 0.0), (-0.55, 0.8)]], &[]),
            Glyph::Pause => (&[], &[(-0.6, -0.75, -0.18, 0.75), (0.18, -0.75, 0.6, 0.75)]),
            Glyph::Forward => (
                &[
                    [(-0.9, -0.65), (0.0, 0.0), (-0.9, 0.65)],
                    [(0.0, -0.65), (0.9, 0.0), (0.0, 0.65)],
                ],
                &[],
            ),
            Glyph::Back => (
                &[
                    [(0.9, -0.65), (0.0, 0.0), (0.9, 0.65)],
                    [(0.0, -0.65), (-0.9, 0.0), (0.0, 0.65)],
                ],
                &[],
            ),
            Glyph::Next => (
                &[[(-0.75, -0.7), (0.4, 0.0), (-0.75, 0.7)]],
                &[(0.45, -0.7, 0.7, 0.7)],
            ),
        }
    }

    /// Whether the point `(u, v)`, on the square from -1 to 1, is inside.
    fn covers(self, (u, v): (f32, f32)) -> bool {
        let (triangles, bars) = self.shapes();
        let side = |(ax, ay): (f32, f32), (bx, by): (f32, f32)| {
            (bx - ax) * (v - ay) - (by - ay) * (u - ax)
        };
        triangles.iter().any(|&[a, b, c]| {
            let (ab, bc, ca) = (side(a, b), side(b, c), side(c, a));
            (ab >= 0.0 && bc >= 0.0 && ca >= 0.0) || (ab <= 0.0 && bc <= 0.0 && ca <= 0.0)
        }) || bars
            .iter()
            .any(|&(l, t, r, b)| (l..=r).contains(&u) && (t..=b).contains(&v))
    }
}

/// Lays `colour` over the RGBA picture `rgba`, `width` pixels across, by `alpha`, where the glyph
/// covers a square `size` pixels across centred on `centre`. Its edges are smoothed.
pub fn draw(
    rgba: &mut [u8],
    width: usize,
    glyph: Glyph,
    centre: (f32, f32),
    size: f32,
    colour: [u8; 3],
    alpha: f32,
) {
    const SAMPLES: usize = 4;
    let height = rgba.len() / 4 / width.max(1);
    let half = size / 2.0;
    let left = (centre.0 - half).floor().max(0.0) as usize;
    let top = (centre.1 - half).floor().max(0.0) as usize;
    let right = ((centre.0 + half).ceil() as usize).min(width);
    let bottom = ((centre.1 + half).ceil() as usize).min(height);
    for y in top..bottom {
        for x in left..right {
            let mut inside = 0;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let px = x as f32 + (sx as f32 + 0.5) / SAMPLES as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / SAMPLES as f32;
                    inside +=
                        usize::from(glyph.covers(((px - centre.0) / half, (py - centre.1) / half)));
                }
            }
            let cover = inside as f32 / (SAMPLES * SAMPLES) as f32 * alpha;
            if cover > 0.0 {
                blend(&mut rgba[(y * width + x) * 4..][..3], colour, cover);
            }
        }
    }
}

/// Lays `colour` over a pixel's `rgb` by `cover`.
fn blend(rgb: &mut [u8], colour: [u8; 3], cover: f32) {
    for (c, &over) in rgb.iter_mut().zip(&colour) {
        *c = (f32::from(*c) + (f32::from(over) - f32::from(*c)) * cover).round() as u8;
    }
}

/// How long the glyph of a press shows over the video, and how much of that it takes to come in.
pub const FLASH: Duration = Duration::from_millis(700);
const FLASH_IN: f32 = 0.1;
/// How wide the dark disc behind it is, and the glyph on it, in pixels.
const DISC: f32 = 84.0;
const FLASH_GLYPH: f32 = 34.0;

/// The glyph of the last press and when it came.
static FLASHED: Mutex<Option<(Glyph, Instant)>> = Mutex::new(None);

/// Shows `glyph` over the video for a moment.
pub fn flash(glyph: Glyph) {
    *FLASHED.lock().unwrap_or_else(|e| e.into_inner()) = Some((glyph, Instant::now()));
}

/// How strongly the last press's glyph shows at `now`, from 0 to 1: it comes in quickly, then
/// fades out; `None` once it is gone.
fn flash_at(since: Duration) -> Option<f32> {
    if since >= FLASH {
        return None;
    }
    let t = since.as_secs_f32() / FLASH.as_secs_f32();
    Some(if t < FLASH_IN {
        t / FLASH_IN
    } else {
        1.0 - (t - FLASH_IN) / (1.0 - FLASH_IN)
    })
}

/// Whether the last press's glyph still shows at `now`.
pub fn showing(now: Instant) -> bool {
    FLASHED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some_and(|(_, at)| flash_at(now.saturating_duration_since(at)).is_some())
}

/// Draws the last press's glyph over `frame`, a picture `size` pixels, as it shows at `now`: a
/// dark see-through disc with the glyph in white, in the middle. Whether anything was drawn.
pub fn draw_flash(frame: &mut [u8], size: (u32, u32), now: Instant) -> bool {
    let Some((glyph, at)) = *FLASHED.lock().unwrap_or_else(|e| e.into_inner()) else {
        return false;
    };
    let Some(strength) = flash_at(now.saturating_duration_since(at)) else {
        return false;
    };
    draw_shown(frame, size, glyph, strength);
    true
}

fn draw_shown(frame: &mut [u8], (width, height): (u32, u32), glyph: Glyph, strength: f32) {
    let centre = (width as f32 / 2.0, height as f32 / 2.0);
    let radius = DISC / 2.0;
    let (left, top) = (
        (centre.0 - radius).max(0.0) as u32,
        (centre.1 - radius).max(0.0) as u32,
    );
    let (right, bottom) = (
        ((centre.0 + radius).ceil() as u32).min(width),
        ((centre.1 + radius).ceil() as u32).min(height),
    );
    for y in top..bottom {
        for x in left..right {
            let (dx, dy) = (x as f32 + 0.5 - centre.0, y as f32 + 0.5 - centre.1);
            let edge = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            if edge > 0.0 {
                let i = ((y * width + x) * 4) as usize;
                blend(&mut frame[i..i + 3], [0, 0, 0], edge * 0.5 * strength);
            }
        }
    }
    draw(
        frame,
        width as usize,
        glyph,
        centre,
        FLASH_GLYPH,
        [255, 255, 255],
        0.9 * strength,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_glyph_covers_its_own_shape() {
        // (glyph, inside, outside)
        let cases = [
            (Glyph::Play, (0.0, 0.0), (0.0, -0.9)),
            (Glyph::Pause, (-0.4, 0.0), (0.0, 0.0)),
            (Glyph::Forward, (-0.6, 0.0), (-0.6, -0.6)),
            (Glyph::Back, (0.6, 0.0), (0.6, -0.6)),
            (Glyph::Next, (0.55, 0.6), (0.43, 0.6)),
        ];
        for (glyph, inside, outside) in cases {
            assert!(glyph.covers(inside), "{glyph:?} covers {inside:?}");
            assert!(!glyph.covers(outside), "{glyph:?} leaves {outside:?}");
        }
        assert!(Glyph::Forward.covers((0.5, 0.0)), "forward's second arrow");
        assert!(Glyph::Back.covers((-0.5, 0.0)), "back's second arrow");
    }

    #[test]
    fn a_press_flashes_in_quickly_then_fades_out() {
        let at = |ms: u64| flash_at(Duration::from_millis(ms));
        let start = at(0).unwrap();
        let full = at((FLASH.as_millis() as f32 * FLASH_IN) as u64).unwrap();
        let late = at(FLASH.as_millis() as u64 * 9 / 10).unwrap();
        assert!(start < 0.05, "comes in from nothing: {start}");
        assert!(full > 0.95, "soon fully shown: {full}");
        assert!(late < 0.2, "nearly gone near the end: {late}");
        assert_eq!(at(FLASH.as_millis() as u64), None, "gone after");
    }

    #[test]
    fn the_flash_darkens_the_middle_and_draws_the_glyph_white() {
        let (width, height) = (200u32, 160u32);
        let grey = [100u8, 100, 100, 255];
        let mut frame = grey.repeat((width * height) as usize);
        draw_shown(&mut frame, (width, height), Glyph::Pause, 1.0);
        let at = |x: u32, y: u32| {
            let i = ((y * width + x) * 4) as usize;
            [frame[i], frame[i + 1], frame[i + 2]]
        };
        let (cx, cy) = (width / 2, height / 2);
        let bar = cx - (FLASH_GLYPH * 0.4 / 2.0) as u32;
        assert!(at(bar, cy)[0] > 200, "the pause bar is white");
        assert!(at(cx, cy)[0] < 100, "between the bars the disc darkens");
        assert_eq!(at(2, 2), [100, 100, 100], "the corners are left alone");
    }
}
