//! What the video's place shows while the video loads: PengTube's icon, with red wisps swirling
//! around it until the first picture comes.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::art::{self, Art};
use crate::ui::VIDEO;

/// How often the wisps move on.
pub const EVERY: Duration = Duration::from_millis(33);
/// The red of PengTube's icon.
const SWIRL: [u8; 3] = [255, 0, 51];
const BACKDROP: [u8; 4] = [15, 15, 15, 255];
/// Seconds the wisps take to fade in when loading starts.
const FADE_IN: f64 = 0.6;
/// How far out from the icon's edge a wisp can reach.
const REACH: f32 = 24.0;

/// One wisp of the swirl.
struct Wisp {
    /// How far out from the icon's edge it runs, and how far it wavers in and out of that.
    gap: f32,
    waver: f32,
    /// How many times it wavers in and out on the way around, and how fast the waves move.
    waves: f32,
    drift: f32,
    /// Where its head starts, as a share of the way around, and seconds per turn.
    start: f64,
    turn: f64,
    /// How much of the way around its tail reaches, how thick it is, and how bright it gets.
    tail: f64,
    width: f32,
    strength: f32,
}

#[rustfmt::skip]
const WISPS: [Wisp; 3] = [
    Wisp { gap: 11.0, waver: 2.5, waves: 3.0, drift: 1.7, start: 0.0, turn: 1.3, tail: 0.6, width: 2.2, strength: 1.0 },
    Wisp { gap: 15.0, waver: 3.5, waves: 2.0, drift: -1.1, start: 0.4, turn: 1.7, tail: 0.5, width: 1.6, strength: 0.75 },
    Wisp { gap: 8.0, waver: 2.0, waves: 4.0, drift: 2.3, start: 0.7, turn: 1.1, tail: 0.4, width: 1.3, strength: 0.6 },
];

impl Wisp {
    /// Where its head is, `seconds` in, as a share of the way around from the right, going
    /// clockwise.
    fn head(&self, seconds: f64) -> f64 {
        (self.start + seconds / self.turn).fract()
    }

    /// How far out from the icon's edge it runs at `around`, a share of the way around,
    /// `seconds` in.
    fn out(&self, around: f64, seconds: f64) -> f32 {
        let wave = around as f32 * std::f32::consts::TAU * self.waves + seconds as f32 * self.drift;
        self.gap + self.waver * wave.sin()
    }

    /// How bright it is `behind` its head, as a share of the way around: drawn in faint at the
    /// head, brightest a third of the way down, and fading out to the end of its tail.
    fn brightness(&self, behind: f64) -> f32 {
        if behind > self.tail {
            return 0.0;
        }
        let along = (behind / self.tail) as f32;
        let drawn_in = smooth((along / 0.35).min(1.0));
        let fading = 1.0 - smooth(((along - 0.35) / 0.65).max(0.0));
        self.strength * drawn_in * fading
    }
}

/// Eases 0 to 1 in and out.
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// The icon's half width and half height, which the wisps go around.
fn radii() -> (f32, f32) {
    (art::SIZE.0 as f32 / 2.0, art::SIZE.1 as f32 / 2.0)
}

/// The backdrop with the icon on it, which every picture starts from; made once.
fn still() -> &'static [u8] {
    static STILL: OnceLock<Vec<u8>> = OnceLock::new();
    STILL.get_or_init(|| {
        let backdrop = Art {
            width: VIDEO.0,
            height: VIDEO.1,
            rgba: BACKDROP.repeat((VIDEO.0 * VIDEO.1) as usize),
        };
        art::over(&art::icon(), &backdrop).rgba
    })
}

/// A pixel the wisps can reach: where it is in the picture, how far out from the icon's edge,
/// and where around it, as a share of the way around.
struct Spot {
    at: usize,
    beyond: f32,
    around: f64,
}

/// Every pixel the wisps can reach, worked out once.
fn reach() -> &'static [Spot] {
    static SPOTS: OnceLock<Vec<Spot>> = OnceLock::new();
    SPOTS.get_or_init(|| {
        let (width, height) = (VIDEO.0 as usize, VIDEO.1 as usize);
        let centre = (width as f32 / 2.0, height as f32 / 2.0);
        let (a, b) = radii();
        let far = a.max(b) + REACH;
        let top = (centre.1 - far).floor().max(0.0) as usize;
        let bottom = ((centre.1 + far).ceil() as usize).min(height);
        let left = (centre.0 - far).floor().max(0.0) as usize;
        let right = ((centre.0 + far).ceil() as usize).min(width);
        let mut spots = Vec::new();
        for y in top..bottom {
            for x in left..right {
                let (dx, dy) = (x as f32 + 0.5 - centre.0, y as f32 + 0.5 - centre.1);
                let (nx, ny) = (dx / a, dy / b);
                let beyond = ((nx * nx + ny * ny).sqrt() - 1.0) * (a + b) / 2.0;
                if (0.0..REACH).contains(&beyond) {
                    spots.push(Spot {
                        at: (y * width + x) * 4,
                        beyond,
                        around: f64::from(ny.atan2(nx)) / std::f64::consts::TAU,
                    });
                }
            }
        }
        spots
    })
}

/// The loading picture over time.
pub struct Spinner {
    begun: Instant,
    last: Option<Instant>,
    frame: Vec<u8>,
}

impl Spinner {
    pub fn new(now: Instant) -> Spinner {
        Spinner {
            begun: now,
            last: None,
            frame: Vec::new(),
        }
    }

    /// The picture to show at `now`, the video's size; `None` when the last one shown is too
    /// recent to move on from.
    pub fn next(&mut self, now: Instant) -> Option<&[u8]> {
        if self
            .last
            .is_some_and(|last| now.duration_since(last) < EVERY)
        {
            return None;
        }
        self.last = Some(now);
        let seconds = now.duration_since(self.begun).as_secs_f64();
        draw(still(), seconds, &mut self.frame);
        Some(&self.frame)
    }
}

/// `still` with the wisps `seconds` in drawn over it, into `out`.
fn draw(still: &[u8], seconds: f64, out: &mut Vec<u8>) {
    out.clear();
    out.extend_from_slice(still);
    let shown = smooth((seconds / FADE_IN).min(1.0) as f32);
    if shown <= 0.0 {
        return;
    }
    let heads = WISPS.map(|wisp| wisp.head(seconds));
    for spot in reach() {
        let mut cover = 0.0f32;
        for (wisp, head) in WISPS.iter().zip(heads) {
            let bright = wisp.brightness((head - spot.around).rem_euclid(1.0));
            if bright <= 0.0 {
                continue;
            }
            // Soft at the edges, as smoke is.
            let off = (spot.beyond - wisp.out(spot.around, seconds)) / wisp.width;
            cover += bright * (-off * off).exp();
        }
        let cover = cover.min(1.0) * shown;
        if cover < 0.004 {
            continue;
        }
        for (c, &swirl) in out[spot.at..spot.at + 3].iter_mut().zip(&SWIRL) {
            *c = (f32::from(*c) + (f32::from(swirl) - f32::from(*c)) * cover).round() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(frame: &[u8], (x, y): (f32, f32)) -> [u8; 4] {
        let i = (y as usize * VIDEO.0 as usize + x as usize) * 4;
        [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
    }

    /// The point on `wisp`'s path a `share` of the way around from the right, clockwise,
    /// `seconds` in.
    fn on_path(wisp: &Wisp, share: f64, seconds: f64) -> (f32, f32) {
        let share = share.rem_euclid(1.0);
        let angle = (share * std::f64::consts::TAU) as f32;
        let (a, b) = radii();
        let scale = 1.0 + wisp.out(share, seconds) / ((a + b) / 2.0);
        (
            VIDEO.0 as f32 / 2.0 + a * scale * angle.cos(),
            VIDEO.1 as f32 / 2.0 + b * scale * angle.sin(),
        )
    }

    /// How far a pixel's red stands out from the backdrop.
    fn redness(frame: &[u8], point: (f32, f32)) -> i32 {
        let [r, g, _, _] = at(frame, point);
        i32::from(r) - i32::from(g) - i32::from(BACKDROP[0])
    }

    #[test]
    fn a_wisp_is_drawn_in_faint_at_its_head_brightest_down_its_tail_and_gone_past_it() {
        let now = Instant::now();
        let mut spinner = Spinner::new(now);
        let seconds = 2.0;
        let frame = spinner
            .next(now + Duration::from_secs_f64(seconds))
            .unwrap()
            .to_vec();
        let wisp = &WISPS[0];
        let head = wisp.head(seconds);
        let red = |share: f64| redness(&frame, on_path(wisp, share, seconds));
        let at_head = red(head - 0.005);
        let brightest = red(head - wisp.tail * 0.35);
        let near_end = red(head - wisp.tail * 0.9);
        assert!(
            brightest > 150,
            "a third down its tail it is bright: {brightest}"
        );
        assert!(
            at_head < brightest / 3,
            "at its head it is only drawn in: {at_head}"
        );
        assert!(
            near_end < brightest / 2,
            "towards its end it fades: {near_end}"
        );
        for wisp in &WISPS {
            assert_eq!(wisp.brightness(0.0), 0.0, "nothing at the very head");
            assert!(
                wisp.brightness(wisp.tail * 0.35) > 0.5,
                "bright down its tail"
            );
            assert_eq!(
                wisp.brightness(wisp.tail + 0.01),
                0.0,
                "nothing past its tail"
            );
        }
        let middle = (VIDEO.0 as f32 / 2.0, VIDEO.1 as f32 / 2.0);
        assert_ne!(at(&frame, middle), BACKDROP, "the icon is in the middle");
        assert_eq!(
            at(&frame, (2.0, 2.0)),
            BACKDROP,
            "the corners are the backdrop"
        );
    }

    #[test]
    fn the_wisps_fade_in_as_loading_starts_and_go_round() {
        let still = still();
        let mut frame = Vec::new();
        draw(still, 0.0, &mut frame);
        assert_eq!(frame, still, "nothing swirls the moment loading starts");
        let wisp = &WISPS[0];
        let mut brightest = |seconds: f64| {
            draw(still, seconds, &mut frame);
            let share = wisp.head(seconds) - wisp.tail * 0.35;
            redness(&frame, on_path(wisp, share, seconds))
        };
        let early = brightest(FADE_IN / 4.0);
        let full = brightest(FADE_IN * 2.0);
        assert!(early < full / 2, "faint early on: {early} against {full}");
        assert!(
            (wisp.head(wisp.turn) - wisp.head(0.0)).abs() < 1e-9,
            "a turn in, back where it began"
        );
    }

    #[test]
    fn the_picture_moves_on_only_once_enough_time_has_passed() {
        let now = Instant::now() + Duration::from_secs(1);
        let mut spinner = Spinner::new(now - Duration::from_secs(1));
        let first = spinner.next(now).map(<[u8]>::to_vec);
        assert!(first.is_some(), "the first picture comes at once");
        assert!(
            spinner.next(now + EVERY / 2).is_none(),
            "not again too soon"
        );
        let later = spinner.next(now + EVERY).map(<[u8]>::to_vec);
        assert!(later.is_some(), "again once enough time passed");
        assert_ne!(first, later, "the wisps moved");
    }
}
