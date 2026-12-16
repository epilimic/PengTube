//! The title of the video playing, under the search box: it rests at its start, then scrolls
//! across until its start comes round again, whatever its length.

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
    /// The title drawn once, white over nothing, then room up to the next time it comes round.
    strip: Art,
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
    let at = m.scrolled(now);
    if m.painted == Some(at) {
        return;
    }
    m.painted = Some(at);
    window(&m.strip, at, &mut m.window);
    let (x, y, width, height) = ui::TITLE;
    session.screens().paint_when(
        HANDLE.load(Ordering::Acquire),
        0,
        (x, y, width, height),
        &m.window,
        ScreenPaint::BLEND,
        &m.when,
        home::NEEDED,
    );
}

impl Marquee {
    /// How far it has scrolled at `now`.
    fn scrolled(&self, now: Instant) -> u32 {
        offset(now.saturating_duration_since(self.since), self.strip.width)
    }

    fn new(title: &str) -> Marquee {
        let (_, _, room, height) = ui::TITLE;
        let wide = draw::width(draw::regular(), SIZE, title).ceil() as u32;
        // A short one comes round as it leaves, so only one shows at a time.
        let width = (wide + GAP).max(room);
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

/// The part of `strip`, at least as wide as the window, that shows when it has scrolled `at`,
/// coming round past its end, into `out`: the edges faded, the left one only once it moved.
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
    fn a_title_rests_then_scrolls_round_to_its_start() {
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
    fn short_and_long_titles_alike_come_round_in_one_window() {
        let (_, _, room, height) = ui::TITLE;
        let cases = [
            ("a long title, from the start", room + 100, 0, [0, room - 1]),
            ("a long title, partway", room + 100, 30, [30, 30 + room - 1]),
            ("a long title, past its end", room + 100, 300, [300, 199]),
            ("a short title, from the start", room, 0, [0, room - 1]),
            ("a short title, past its end", room, 100, [100, 99]),
        ];
        let mut out = Vec::new();
        for (name, length, at, [left, right]) in cases {
            // Each column's red is its own index, to see which columns show.
            let mut strip = draw::canvas(length, height, [0, 0, 0, 255]);
            for row in 0..height {
                for column in 0..length {
                    strip.rgba[((row * length + column) * 4) as usize] = (column % 251) as u8;
                }
            }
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
        let short = Marquee::new("Hi");
        assert_eq!(short.strip.width, room, "a short title fills the window");
        let later = short.since + REST + Duration::from_secs(1);
        assert_eq!(
            short.scrolled(later),
            SPEED as u32,
            "and scrolls as a long one does"
        );
    }
}
