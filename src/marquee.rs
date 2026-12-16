//! The title of the video playing, under the search box: when it is too long to fit it rests at
//! its start, then scrolls across until its start comes round again.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use pengvin_mod::Host;
use pengvin_mod::screens::{ScreenPaint, ScreenPoint};

use crate::art::Art;
use crate::{draw, home, ui};

/// The watcher that paints the title.
pub static HANDLE: AtomicU64 = AtomicU64::new(0);

const SIZE: f32 = 17.0;
/// How fast it scrolls, in pixels a second, and how long it rests at its start.
const SPEED: f64 = 40.0;
const REST: Duration = Duration::from_secs(2);
/// The room between its end and its start coming round again.
const GAP: u32 = 64;
/// While it scrolls its edges fade over this many pixels.
const FADE: u32 = 18;

struct Marquee {
    title: String,
    /// The title drawn once, white over nothing, with the gap after it when it scrolls.
    strip: Art,
    scrolls: bool,
    since: Instant,
    /// How far it had scrolled when last painted.
    painted: Option<u32>,
    window: Vec<u8>,
    when: Vec<ScreenPoint>,
}

static MARQUEE: Mutex<Option<Marquee>> = Mutex::new(None);

fn lock() -> std::sync::MutexGuard<'static, Option<Marquee>> {
    MARQUEE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Shows `title` under the search box from the next frame, or takes it away now.
pub fn show(session: &Host, title: Option<&str>) {
    let mut marquee = lock();
    match title {
        Some(title) if marquee.as_ref().is_some_and(|m| m.title == title) => {}
        Some(title) => *marquee = Some(Marquee::new(title)),
        None => {
            if marquee.take().is_some_and(|m| m.painted.is_some()) {
                let handle = HANDLE.load(Ordering::Acquire);
                session.screens().paint(handle, 0, (0, 0, 1, 1), &[]);
            }
        }
    }
}

/// A frame: the title is painted where it has scrolled to, if that changed.
pub fn tick(session: &Host, now: Instant) {
    let mut marquee = lock();
    let Some(m) = marquee.as_mut() else {
        return;
    };
    let at = if m.scrolls {
        offset(now.saturating_duration_since(m.since), m.strip.width)
    } else {
        0
    };
    if m.painted == Some(at) {
        return;
    }
    m.painted = Some(at);
    let rgba = if m.scrolls {
        window(&m.strip, at, &mut m.window);
        &m.window
    } else {
        &m.strip.rgba
    };
    let (x, y, width, height) = ui::TITLE;
    session.screens().paint_when(
        HANDLE.load(Ordering::Acquire),
        0,
        (x, y, width, height),
        rgba,
        ScreenPaint::BLEND,
        &m.when,
        home::NEEDED,
    );
}

impl Marquee {
    fn new(title: &str) -> Marquee {
        let (_, _, room, height) = ui::TITLE;
        let wide = draw::width(draw::regular(), SIZE, title).ceil() as u32;
        let scrolls = wide > room;
        let width = if scrolls { wide + GAP } else { room };
        // White everywhere, so the text's edges stay white as they fade into what is under them.
        let mut strip = draw::canvas(width, height, [249, 249, 249, 0]);
        let clip = (0, i64::from(height));
        let at = (0.0, height as f32 - 6.0);
        draw::text(
            &mut strip,
            draw::regular(),
            SIZE,
            title,
            at,
            [249, 249, 249, 255],
            clip,
        );
        Marquee {
            title: title.to_string(),
            strip,
            scrolls,
            since: Instant::now(),
            painted: None,
            window: Vec::new(),
            when: home::points(),
        }
    }
}

/// How far the title has scrolled `shown` after it showed, along `length` pixels that come round.
fn offset(shown: Duration, length: u32) -> u32 {
    let travel = f64::from(length) / SPEED;
    let at = shown.as_secs_f64() % (REST.as_secs_f64() + travel) - REST.as_secs_f64();
    if at <= 0.0 {
        return 0;
    }
    ((at * SPEED) as u32).min(length.saturating_sub(1))
}

/// The part of `strip` that shows when it has scrolled `at`, coming round past its end, into
/// `out`: the edges faded, the left one only once it moved.
fn window(strip: &Art, at: u32, out: &mut Vec<u8>) {
    let (_, _, room, height) = ui::TITLE;
    let (room, length) = (room as usize, strip.width as usize);
    let at = at as usize % length;
    out.clear();
    for row in 0..height as usize {
        let line = &strip.rgba[row * length * 4..(row + 1) * length * 4];
        let first = room.min(length - at);
        out.extend_from_slice(&line[at * 4..(at + first) * 4]);
        out.extend_from_slice(&line[..(room - first) * 4]);
        let start = out.len() - room * 4;
        for i in 0..(FADE as usize).min(room / 2) {
            let keep = (i as f32 + 0.5) / FADE as f32;
            let mut fade = |column: usize| {
                let alpha = &mut out[start + column * 4 + 3];
                *alpha = (f32::from(*alpha) * keep).round() as u8;
            };
            if at > 0 {
                fade(i);
            }
            fade(room - 1 - i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_title_rests_then_scrolls_round_to_its_start() {
        let length = 400;
        let rest = REST.as_secs_f64();
        let travel = f64::from(length) / SPEED;
        let cases = [
            ("at first", 0.0, 0),
            ("still resting", rest - 0.01, 0),
            ("a second on", rest + 1.0, SPEED as u32),
            ("nearly round", rest + travel - 0.01, length - 1),
            ("round again, resting", rest + travel + 0.5, 0),
            (
                "scrolling again",
                2.0 * rest + travel + 2.0,
                2 * SPEED as u32,
            ),
        ];
        for (name, seconds, want) in cases {
            let shown = Duration::from_secs_f64(seconds);
            assert_eq!(offset(shown, length), want, "{name}");
        }
    }

    #[test]
    fn the_window_comes_round_past_the_end_of_the_title() {
        let (_, _, room, height) = ui::TITLE;
        let length = room + 100;
        // Each column's red is its own index, to see which columns show.
        let mut strip = draw::canvas(length, height, [0, 0, 0, 255]);
        for row in 0..height {
            for column in 0..length {
                strip.rgba[((row * length + column) * 4) as usize] = (column % 251) as u8;
            }
        }
        let cases = [
            ("from the start", 0, [0, room - 1]),
            ("partway", 30, [30, 30 + room - 1]),
            ("past the end", 300, [300, (300 + room - 1) % length]),
        ];
        let mut out = Vec::new();
        for (name, at, [left, right]) in cases {
            window(&strip, at, &mut out);
            assert_eq!(
                out.len(),
                (room * height * 4) as usize,
                "{name}: one window"
            );
            let last = ((height - 1) * room) as usize * 4;
            let red = |column: u32| out[last + column as usize * 4];
            assert_eq!(red(0), (left % 251) as u8, "{name}: left edge");
            assert_eq!(red(room - 1), (right % 251) as u8, "{name}: right edge");
            let alpha = |column: u32| out[last + column as usize * 4 + 3];
            assert!(alpha(room - 1) < 255, "{name}: the right edge fades");
            assert_eq!(
                alpha(0) < 255,
                at > 0,
                "{name}: the left edge fades once moved"
            );
            assert_eq!(alpha(room / 2), 255, "{name}: the middle does not fade");
        }
    }
}
