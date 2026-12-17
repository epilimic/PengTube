//! Moving between the title's icons and PengTube's: the title's carousel ends at the last icon of
//! its last row, and PengTube's icon becomes the next one; up is the only way back to the title's
//! icons, and accept opens PengTube, which then takes every press until it closes. Presses that move to, on or away from
//! PengTube's icon, and every press while it is open, are hidden from the title until they are let
//! go, so its own selection stays where it was.

use std::time::{Duration, Instant};

/// The presses PengTube looks at, from the pad or the keyboard.
pub const UP: u8 = 1;
pub const DOWN: u8 = 2;
pub const LEFT: u8 = 4;
pub const RIGHT: u8 = 8;
pub const ACCEPT: u8 = 16;
pub const BACK: u8 = 32;
/// The player's own: pause, and turn the video to fill the screen. Only PengTube's while it is
/// open.
pub const PAUSE: u8 = 64;
pub const TURN: u8 = 128;
const ALL: u8 = UP | DOWN | LEFT | RIGHT | ACCEPT;
const OPEN_ONLY: u8 = BACK | PAUSE | TURN;

/// Up or down held while PengTube is open presses again after [`HOLD_AFTER`], then every
/// [`HOLD_EVERY`], so a list scrolls without pressing each row. Left or right does too when it
/// was first pressed on a slider that took it.
pub const HOLD_AFTER: Duration = Duration::from_millis(400);
pub const HOLD_EVERY: Duration = Duration::from_millis(90);

/// The direction held, and when it presses again.
#[derive(Clone, Copy)]
pub struct Hold {
    press: u8,
    next: Option<Instant>,
}

impl Hold {
    pub const fn new() -> Self {
        Hold {
            press: 0,
            next: None,
        }
    }

    /// One poll at `now` with `down` held, `sideways` when left and right are on a slider: the
    /// direction to press again, or 0. Up or down goes before left or right; two opposite
    /// directions held together press neither again.
    pub fn poll(&mut self, down: u8, now: Instant, sideways: bool) -> u8 {
        let press = match down & (UP | DOWN) {
            0 => down & (LEFT | RIGHT),
            vertical => vertical,
        };
        if press != self.press {
            self.press = press;
            let again = matches!(press, UP | DOWN) || sideways && matches!(press, LEFT | RIGHT);
            self.next = again.then(|| now + HOLD_AFTER);
            return 0;
        }
        match self.next {
            Some(next) if now >= next => {
                self.next = Some(now + HOLD_EVERY);
                press
            }
            _ => 0,
        }
    }
}

/// The pad and the keyboard each hold their own presses.
pub const PAD: usize = 0;
pub const KEYBOARD: usize = 1;

#[derive(Clone, Copy, Default)]
struct Source {
    held: u8,
    hidden: u8,
}

/// What the player has selected on the phone's home screen.
pub struct Nav {
    /// Whether PengTube's icon is selected, in place of the title's, and whether PengTube is open.
    pub ours: bool,
    pub open: bool,
    sources: [Source; 2],
}

/// What a poll led to, besides the presses to hide.
#[derive(Debug, PartialEq, Eq)]
pub enum Moved {
    No,
    In,
    /// Away from PengTube's icon by up, or 0 when the home screen went.
    Out(u8),
    Opened,
    /// Presses made while PengTube is open, for it to act on.
    Pressed(u8),
}

impl Nav {
    pub const fn new() -> Self {
        let none = Source { held: 0, hidden: 0 };
        Nav {
            ours: false,
            open: false,
            sources: [none; 2],
        }
    }

    /// The home screen went: PengTube's icon is no longer selected and PengTube closes. Whether
    /// either was.
    pub fn leave(&mut self) -> bool {
        let was = self.ours || self.open;
        self.ours = false;
        self.open = false;
        was
    }

    /// One poll of `source` with `down` held. `title` is the title's selection as `(row, column)`
    /// and `last` its last icon; `home` whether the home screen shows. Returns the presses to hide
    /// from the title, and what changed.
    pub fn poll(
        &mut self,
        source: usize,
        down: u8,
        title: Option<(u8, u8)>,
        last: (u8, u8),
        home: bool,
    ) -> (u8, Moved) {
        let mut moved = Moved::No;
        if !home && self.leave() {
            moved = Moved::Out(0);
        }
        let s = &mut self.sources[source];
        let pressed = down & !s.held;
        s.held = down;
        for press in [UP, DOWN, LEFT, RIGHT, ACCEPT, BACK, PAUSE, TURN] {
            if pressed & press == 0 {
                continue;
            }
            if self.open {
                s.hidden |= press;
                moved = match moved {
                    Moved::Pressed(all) => Moved::Pressed(all | press),
                    _ => Moved::Pressed(press),
                };
            } else if self.ours && press & OPEN_ONLY == 0 {
                s.hidden |= press;
                if press == UP {
                    self.ours = false;
                    moved = Moved::Out(press);
                } else if press == ACCEPT {
                    self.open = true;
                    moved = Moved::Opened;
                }
            } else if home && enters(press, title, last) {
                self.ours = true;
                s.hidden |= press;
                moved = Moved::In;
            }
        }
        if self.open {
            s.hidden |= down & (ALL | OPEN_ONLY);
        } else if self.ours {
            s.hidden |= down & ALL;
        }
        s.hidden &= down;
        (s.hidden, moved)
    }
}

/// Whether `press` moves from the title's selection to PengTube's icon: down from the last row, or
/// right from the last icon.
fn enters(press: u8, title: Option<(u8, u8)>, last: (u8, u8)) -> bool {
    title.is_some_and(|spot| match press {
        DOWN => spot.0 == last.0,
        RIGHT => spot == last,
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAST: (u8, u8) = (2, 3);

    /// Presses and lets go of `press` on the pad; what was hidden while it was down.
    fn tap(nav: &mut Nav, press: u8, title: Option<(u8, u8)>) -> (u8, Moved) {
        let pressed = nav.poll(PAD, press, title, LAST, true);
        let (after, _) = nav.poll(PAD, 0, title, LAST, true);
        assert_eq!(after, 0, "nothing stays hidden once let go");
        pressed
    }

    #[test]
    fn presses_move_to_and_from_pengtube_s_icon_like_the_title_s_carousel() {
        let cases: [(&str, bool, u8, Option<(u8, u8)>, (u8, Moved), bool); 11] = [
            (
                "down from the last row",
                false,
                DOWN,
                Some((2, 1)),
                (DOWN, Moved::In),
                true,
            ),
            (
                "right from the last icon",
                false,
                RIGHT,
                Some(LAST),
                (RIGHT, Moved::In),
                true,
            ),
            (
                "right inside the last row",
                false,
                RIGHT,
                Some((2, 2)),
                (0, Moved::No),
                false,
            ),
            (
                "down from a row above",
                false,
                DOWN,
                Some((1, 3)),
                (0, Moved::No),
                false,
            ),
            (
                "down with no selection seen",
                false,
                DOWN,
                None,
                (0, Moved::No),
                false,
            ),
            (
                "accept on the title's icon",
                false,
                ACCEPT,
                Some(LAST),
                (0, Moved::No),
                false,
            ),
            (
                "up from PengTube's icon",
                true,
                UP,
                Some((2, 1)),
                (UP, Moved::Out(UP)),
                false,
            ),
            (
                "left on PengTube's icon",
                true,
                LEFT,
                Some(LAST),
                (LEFT, Moved::No),
                true,
            ),
            (
                "down on PengTube's icon",
                true,
                DOWN,
                Some(LAST),
                (DOWN, Moved::No),
                true,
            ),
            (
                "right on PengTube's icon",
                true,
                RIGHT,
                Some(LAST),
                (RIGHT, Moved::No),
                true,
            ),
            (
                "accept on PengTube's icon",
                true,
                ACCEPT,
                Some(LAST),
                (ACCEPT, Moved::Opened),
                true,
            ),
        ];
        for (name, ours, press, title, want, after) in cases {
            let mut nav = Nav { ours, ..Nav::new() };
            assert_eq!(tap(&mut nav, press, title), want, "{name}");
            assert_eq!(nav.ours, after, "{name}: selected after");
        }
    }

    #[test]
    fn a_press_held_on_pengtube_s_icon_stays_hidden_after_moving_away() {
        let mut nav = Nav {
            ours: true,
            ..Nav::new()
        };
        assert_eq!(
            nav.poll(PAD, UP, Some(LAST), LAST, true),
            (UP, Moved::Out(UP))
        );
        assert_eq!(
            nav.poll(PAD, UP | LEFT, Some(LAST), LAST, true),
            (UP, Moved::No),
            "up is still held; left is the title's again"
        );
        assert_eq!(nav.poll(PAD, 0, Some(LAST), LAST, true), (0, Moved::No));
    }

    #[test]
    fn while_pengtube_is_open_every_press_is_its_own() {
        let cases = [
            ("up", UP),
            ("down", DOWN),
            ("left", LEFT),
            ("accept", ACCEPT),
            ("back", BACK),
            ("pause", PAUSE),
            ("turn", TURN),
        ];
        for (name, press) in cases {
            let mut nav = Nav::new();
            nav.ours = true;
            nav.open = true;
            let want = (press, Moved::Pressed(press));
            assert_eq!(tap(&mut nav, press, Some(LAST)), want, "{name}");
            assert!(nav.open, "{name}: PengTube decides when it closes");
            assert!(nav.ours, "{name}: PengTube's icon stays selected");
        }
        let mut nav = Nav::new();
        nav.ours = true;
        nav.open = true;
        assert_eq!(
            nav.poll(PAD, UP | ACCEPT, Some(LAST), LAST, true),
            (UP | ACCEPT, Moved::Pressed(UP | ACCEPT)),
            "presses together come together"
        );
        for (name, press) in [("back", BACK), ("pause", PAUSE), ("turn", TURN)] {
            let mut nav = Nav::new();
            nav.ours = true;
            assert_eq!(
                tap(&mut nav, press, Some(LAST)),
                (0, Moved::No),
                "{name} on the icon is the title's"
            );
        }
    }

    #[test]
    fn a_press_held_as_pengtube_opens_becomes_its_own() {
        for (name, press) in [("back", BACK), ("pause", PAUSE), ("turn", TURN)] {
            let mut nav = Nav::new();
            nav.ours = true;
            let before = nav.poll(PAD, press, Some(LAST), LAST, true);
            assert_eq!(before, (0, Moved::No), "{name}: the title's before");
            nav.open = true;
            let after = nav.poll(PAD, press, Some(LAST), LAST, true);
            assert_eq!(after, (press, Moved::No), "{name}: PengTube's once open");
        }
    }

    #[test]
    fn a_direction_held_presses_again_until_let_go_and_sideways_only_on_a_slider() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let (after, every) = (HOLD_AFTER.as_millis() as u64, HOLD_EVERY.as_millis() as u64);
        // (name, held, ms, on a slider, pressed again)
        let steps = [
            ("down pressed", DOWN, 0, false, 0),
            ("held, not yet", DOWN, after - 1, false, 0),
            ("held long enough", DOWN, after, false, DOWN),
            ("again too soon", DOWN, after + every - 1, false, 0),
            ("again", DOWN, after + every, false, DOWN),
            (
                "up in its place starts over",
                UP,
                after + every + 1,
                false,
                0,
            ),
            ("up held long enough", UP, 2 * after + every + 1, false, UP),
            ("both held", UP | DOWN, 3 * after, false, 0),
            ("both held long", UP | DOWN, 5 * after, false, 0),
            ("let go", 0, 6 * after, false, 0),
            ("left held off a slider", LEFT, 7 * after, false, 0),
            ("onto a slider, still not", LEFT, 9 * after, true, 0),
            ("let go again", 0, 10 * after, true, 0),
            ("right pressed on a slider", RIGHT, 11 * after, true, 0),
            ("right held long enough", RIGHT, 12 * after, true, RIGHT),
            ("left and right held", LEFT | RIGHT, 13 * after, true, 0),
            (
                "left and right held long",
                LEFT | RIGHT,
                15 * after,
                true,
                0,
            ),
            (
                "down with right goes on as down",
                DOWN | RIGHT,
                16 * after,
                false,
                0,
            ),
            (
                "down with right held long",
                DOWN | RIGHT,
                17 * after,
                false,
                DOWN,
            ),
        ];
        let mut hold = Hold::new();
        for (name, down, ms, sideways, want) in steps {
            assert_eq!(hold.poll(down, at(ms), sideways), want, "{name}");
        }
    }

    #[test]
    fn leaving_the_home_screen_gives_the_selection_back() {
        let mut nav = Nav {
            ours: true,
            ..Nav::new()
        };
        assert_eq!(
            nav.poll(PAD, DOWN, Some(LAST), LAST, false),
            (0, Moved::Out(0)),
            "off the home screen presses are the title's"
        );
        assert!(!nav.ours);
        let mut open = Nav::new();
        open.ours = true;
        open.open = true;
        assert_eq!(
            open.poll(PAD, 0, Some(LAST), LAST, false),
            (0, Moved::Out(0))
        );
        assert!(!open.open, "the home screen going closes PengTube");
        assert_eq!(
            nav.poll(KEYBOARD, DOWN, Some(LAST), LAST, false),
            (0, Moved::No),
            "no way in off the home screen"
        );
    }

    #[test]
    fn once_the_home_screen_went_no_press_stays_pengtube_s() {
        let cases = [
            ("up", UP),
            ("down", DOWN),
            ("left", LEFT),
            ("accept", ACCEPT),
        ];
        for (name, press) in cases {
            let mut nav = Nav::new();
            nav.ours = true;
            nav.open = true;
            assert!(nav.leave(), "{name}: PengTube was open");
            assert_eq!(
                tap(&mut nav, press, Some((0, 0))),
                (0, Moved::No),
                "{name}: the title's again"
            );
            assert!(!nav.open, "{name}: closed");
        }
        assert!(!Nav::new().leave(), "nothing to leave");
    }

    #[test]
    fn the_pad_and_the_keyboard_hold_their_own_presses() {
        let mut nav = Nav::new();
        assert_eq!(
            nav.poll(KEYBOARD, DOWN, Some(LAST), LAST, true),
            (DOWN, Moved::In)
        );
        assert_eq!(
            nav.poll(PAD, DOWN, Some(LAST), LAST, true),
            (DOWN, Moved::No),
            "the pad's down is hidden while PengTube's icon is selected"
        );
        assert_eq!(
            nav.poll(KEYBOARD, DOWN, Some(LAST), LAST, true),
            (DOWN, Moved::No)
        );
    }
}
