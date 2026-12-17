//! PengTube's screen while it is open: its name pill at the top, switches for playing on once
//! PengTube is closed and for playing the next video, a search box, the title of the video
//! playing, the video, and a feed of what the search found.
//! The arrows move the highlight, accept chooses, and the keyboard types into the search box.

use std::time::{Duration, Instant};

use crate::art::Art;
use crate::draw::{self, Rect};
use crate::feed;
use crate::glyph::{self, Glyph};
use crate::nav;

/// The phone's screen.
pub const SCREEN: (u32, u32) = (512, 1024);
/// The name pill's room at the top.
const HEADER: Rect = Rect {
    x: 10.0,
    y: 8.0,
    width: 492.0,
    height: 52.0,
};
/// The switches and the volume, side by side under the name pill: play on once closed, play the
/// next, and how loud.
const BACKGROUND_SWITCH: Rect = Rect {
    x: 16.0,
    y: 66.0,
    width: 152.0,
    height: 30.0,
};
const AUTOPLAY_SWITCH: Rect = Rect {
    x: 180.0,
    y: 66.0,
    width: 152.0,
    height: 30.0,
};
const VOLUME_SLIDER: Rect = Rect {
    x: 344.0,
    y: 66.0,
    width: 152.0,
    height: 30.0,
};
/// The volume's steps, from silent to full, 5% each.
pub const LOUDEST: u8 = 20;
/// The volume until another is chosen: 75%.
pub const FIRST_VOLUME: u8 = 15;
const SEARCH: Rect = Rect {
    x: 16.0,
    y: 100.0,
    width: 480.0,
    height: 46.0,
};
/// The penguin button, at the search box's left: PengTube's icon, round on the phone.
pub const BUTTON: Rect = Rect {
    x: 24.0,
    y: 102.0,
    width: 42.0 * draw::SQUEEZE,
    height: 42.0,
};
/// Where the title of the video playing shows, under the search box, as `(x, y, width,
/// height)`. It cannot be selected.
pub const TITLE: (u32, u32, u32, u32) = (16, 148, 480, 22);
/// The video, under the title, 16:9 as the phone shows it.
pub const VIDEO: (u32, u32) = (512, 326);
pub const VIDEO_AT: (u32, u32) = (0, 172);
/// The feed starts under the title, or under the video and its controls while one plays.
const FEED_TOP: f32 = 172.0;
/// The video's controls, in a row under it: play or pause, back, forward, and the next video.
const CONTROLS: Rect = Rect {
    x: 16.0,
    y: (VIDEO_AT.1 + VIDEO.1) as f32 + 6.0,
    width: 480.0,
    height: 24.0,
};
const CONTROL_GAP: f32 = 12.0;
/// How far back and forward a skip goes, in seconds.
pub const SKIP: i32 = 10;
const ROW: f32 = 124.0;
/// The feed asks for more once the highlight or the video playing is this many rows from its end.
const NEAR: usize = 5;
/// A thumbnail's size on the screen: 16:9 as the phone shows it.
pub const THUMB: (u32, u32) = (176, 112);
/// The longest search, in characters: room for any YouTube link, with its tracking fields.
pub const LONGEST: usize = 500;

const WHITE: [u8; 4] = [249, 249, 249, 255];
const GREY: [u8; 4] = [170, 170, 170, 255];
pub const RED: [u8; 4] = [230, 33, 23, 255];
const FIELD: [u8; 4] = [40, 40, 40, 255];

/// A video the search found.
pub struct Entry {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub length: String,
    /// How long it is, if YouTube says.
    pub seconds: Option<f64>,
    pub thumb: Option<Art>,
}

/// What the screen asks of PengTube after a press.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    None,
    /// Something on the screen changed.
    Redraw,
    Search(String),
    /// Play the feed's entry at this index.
    Play(usize),
    Close,
    Pause,
    /// Search for penguins, a search picked at random.
    Penguins,
    /// The video turned to fill the screen, or back.
    Turn,
    /// Whether to play on once PengTube is closed, switched.
    Background(bool),
    /// Whether the next video plays when one ends, switched.
    Autoplay(bool),
    /// The volume, turned to this step.
    Volume(u8),
    /// Skip this many seconds on, or back if below 0.
    Skip(i32),
    /// Play the feed's entry at this index, the one after the video playing.
    Next(usize),
    /// Paste what the clipboard holds into the search box.
    Paste,
}

/// The video's controls, in the order they sit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    PlayPause,
    Back,
    Forward,
    Next,
}

pub const CONTROL_ORDER: [Control; 4] = [
    Control::PlayPause,
    Control::Back,
    Control::Forward,
    Control::Next,
];

/// Where the highlight can be: the two switches and the volume side by side, the penguin button
/// and the search box side by side, or a row of the feed.
const BACKGROUND_SPOT: usize = 0;
const AUTOPLAY_SPOT: usize = 1;
const VOLUME_SPOT: usize = 2;
const PENGUIN_SPOT: usize = 3;
const SEARCH_SPOT: usize = 4;
/// The video's controls, while one plays.
const CONTROLS_SPOT: usize = 5;
const FIRST_ROW: usize = 6;

pub struct App {
    pub query: String,
    /// The search being typed, while it is.
    pub typing: Option<String>,
    pub spot: usize,
    /// The first row of the feed shown.
    top: usize,
    pub entries: Vec<Entry>,
    /// Shown in the feed's place: that a search is under way, or found nothing.
    pub note: Option<String>,
    /// What the feed's videos were searched for.
    pub searched: String,
    /// How many videos the feed's search has asked for.
    asked: usize,
    /// More videos are being fetched; a row under the feed says so.
    pub loading: bool,
    /// The search has no more to show.
    ended: bool,
    /// The id and title of the video playing, or paused.
    pub playing: Option<String>,
    pub title: Option<String>,
    pub paused: bool,
    /// Whether the video is turned to fill the screen.
    pub turned: bool,
    pub background: bool,
    pub autoplay: bool,
    /// How loud, from 0, silent, to [`LOUDEST`].
    pub volume: u8,
    /// Accept on the volume took it: left and right turn it until accept or back lets it go.
    pub slide: bool,
    /// Which of the video's controls is highlighted, in [`CONTROL_ORDER`].
    pub control: usize,
}

impl App {
    pub fn new(query: String, background: bool, autoplay: bool, volume: u8) -> App {
        App {
            query,
            typing: None,
            spot: SEARCH_SPOT,
            top: 0,
            entries: Vec::new(),
            note: None,
            searched: String::new(),
            asked: 0,
            loading: false,
            ended: true,
            playing: None,
            title: None,
            paused: false,
            turned: false,
            background,
            autoplay,
            volume: volume.min(LOUDEST),
            slide: false,
            control: 0,
        }
    }

    /// Rows of the feed that fit on the screen.
    fn rows_shown(&self) -> usize {
        ((SCREEN.1 as f32 - self.feed_top()) / ROW).floor().max(1.0) as usize
    }

    fn feed_top(&self) -> f32 {
        if self.playing.is_some() {
            CONTROLS.y + CONTROLS.height + 8.0
        } else {
            FEED_TOP
        }
    }

    /// Moves the feed so the highlighted row shows.
    fn follow(&mut self) {
        if self.spot < FIRST_ROW {
            self.top = 0;
            return;
        }
        let row = self.spot - FIRST_ROW;
        let shown = self.rows_shown();
        if row < self.top {
            self.top = row;
        } else if row >= self.top + shown {
            self.top = row + 1 - shown;
        }
    }

    /// A new search's results: the highlight goes to the first.
    pub fn found(&mut self, entries: Vec<Entry>) {
        self.note = entries.is_empty().then(|| "Nothing found".to_string());
        self.asked = feed::PAGE;
        self.loading = false;
        self.ended = entries.len() < feed::PAGE;
        self.entries = entries;
        self.top = 0;
        // The penguin button keeps the highlight, so it can be pressed again for another search,
        // and so do the video's controls.
        self.spot = if self.spot == PENGUIN_SPOT || self.spot == CONTROLS_SPOT {
            self.spot
        } else if self.entries.is_empty() {
            SEARCH_SPOT
        } else {
            FIRST_ROW
        };
    }

    /// How many videos to ask the search for, when the highlight or the video playing is near the
    /// feed's end and it has more: the feed then says it is loading until [`App::more`].
    pub fn ask_more(&mut self) -> Option<usize> {
        let near = |row: usize| row + NEAR >= self.entries.len();
        let highlighted = self.spot.checked_sub(FIRST_ROW);
        let playing = self
            .playing
            .as_ref()
            .and_then(|id| self.entries.iter().position(|e| &e.id == id));
        let wanted = highlighted.is_some_and(near) || playing.is_some_and(near);
        if !wanted || self.loading || self.ended || self.note.is_some() {
            return None;
        }
        self.loading = true;
        self.asked += feed::PAGE;
        Some(self.asked)
    }

    /// The videos a search found when asked for more: those not in the feed yet go under it, and
    /// the highlight and what shows stay. The feed's indexes of the new ones.
    pub fn more(&mut self, found: Vec<Entry>) -> std::ops::Range<usize> {
        let start = self.entries.len();
        let had: std::collections::HashSet<String> =
            self.entries.iter().map(|e| e.id.clone()).collect();
        self.entries
            .extend(found.into_iter().filter(|e| !had.contains(&e.id)));
        self.loading = false;
        self.ended = self.entries.len() == start || self.asked >= feed::most(&self.searched);
        start..self.entries.len()
    }

    /// Asking for more failed: the feed stays as it is, and stops asking.
    pub fn no_more(&mut self) {
        self.loading = false;
        self.ended = true;
    }

    /// The video at the feed's `index` plays.
    pub fn play(&mut self, index: usize) {
        let entry = self.entries.get(index);
        self.playing = entry.map(|e| e.id.clone());
        self.title = entry.map(|e| e.title.clone());
        self.paused = false;
        self.follow();
    }

    /// The feed's video after `id`, to play when `id` ends: none unless autoplay is on, `id` is
    /// the one playing and is still in the feed.
    pub fn after(&self, id: &str) -> Option<usize> {
        if !self.autoplay || self.playing.as_deref() != Some(id) {
            return None;
        }
        self.next()
    }

    /// The feed's video after the one playing, if there is one.
    fn next(&self) -> Option<usize> {
        let playing = self.playing.as_deref()?;
        let at = self.entries.iter().position(|e| e.id == playing)?;
        (at + 1 < self.entries.len()).then_some(at + 1)
    }

    /// Carries out the highlighted control.
    fn use_control(&mut self) -> Action {
        match CONTROL_ORDER[self.control.min(CONTROL_ORDER.len() - 1)] {
            Control::PlayPause => {
                self.paused = !self.paused;
                Action::Pause
            }
            Control::Back => Action::Skip(-SKIP),
            Control::Forward => Action::Skip(SKIP),
            Control::Next => self.next().map_or(Action::None, Action::Next),
        }
    }

    /// Left turns the volume down a step and right up one, as far as it goes.
    fn turn_volume(&mut self, press: u8) -> Action {
        let turned = if press == nav::LEFT {
            self.volume.saturating_sub(1)
        } else {
            (self.volume + 1).min(LOUDEST)
        };
        if turned == self.volume {
            return Action::None;
        }
        self.volume = turned;
        Action::Volume(turned)
    }

    /// Whether left and right turn the volume.
    pub fn sliding(&self) -> bool {
        self.slide && self.typing.is_none() && !self.turned && self.spot == VOLUME_SPOT
    }

    /// Pause or turn what plays, from the keyboard or the controller; `None` for any other press,
    /// or with nothing playing.
    fn control(&mut self, press: u8) -> Option<Action> {
        self.playing.as_ref()?;
        match press {
            nav::PAUSE => {
                self.paused = !self.paused;
                Some(Action::Pause)
            }
            nav::TURN => {
                self.turned = !self.turned;
                Some(Action::Turn)
            }
            _ => None,
        }
    }

    /// One press of the arrows, accept, back, pause or turn, as `nav` bits.
    pub fn press(&mut self, press: u8) -> Action {
        // While typing, accept sends the search and back leaves the box, as Enter and Esc do.
        if self.typing.is_some() {
            return match press {
                nav::ACCEPT => self.key(VK_ENTER, false),
                nav::BACK => self.key(VK_ESCAPE, false),
                _ => Action::None,
            };
        }
        if let Some(action) = self.control(press) {
            return action;
        }
        // While the video fills the screen, back turns it back and nothing else moves; pause and
        // turn came first.
        if self.turned {
            if press == nav::BACK {
                self.turned = false;
                return Action::Turn;
            }
            return Action::None;
        }
        // While the volume is taken, left and right turn it, and accept or back lets it go.
        if self.sliding() {
            return match press {
                nav::LEFT | nav::RIGHT => self.turn_volume(press),
                nav::ACCEPT | nav::BACK => {
                    self.slide = false;
                    Action::Redraw
                }
                _ => Action::None,
            };
        }
        let last = FIRST_ROW + self.entries.len();
        let playing = self.playing.is_some();
        match press {
            // Up goes to the switch above: the penguin button is under the first, the search box
            // reaches under the second.
            nav::UP if self.spot == PENGUIN_SPOT => self.spot = BACKGROUND_SPOT,
            nav::UP if self.spot == SEARCH_SPOT => self.spot = AUTOPLAY_SPOT,
            // While a video plays, its controls sit between the search box and the feed.
            nav::UP if self.spot == FIRST_ROW && playing => self.spot = CONTROLS_SPOT,
            nav::UP if self.spot == FIRST_ROW || self.spot == CONTROLS_SPOT => {
                self.spot = SEARCH_SPOT;
            }
            nav::UP if self.spot > FIRST_ROW => self.spot -= 1,
            nav::DOWN if self.spot < PENGUIN_SPOT => self.spot = SEARCH_SPOT,
            nav::DOWN if self.spot < CONTROLS_SPOT && playing => self.spot = CONTROLS_SPOT,
            nav::DOWN if self.spot < FIRST_ROW && FIRST_ROW < last => self.spot = FIRST_ROW,
            nav::LEFT if self.spot == CONTROLS_SPOT && self.control > 0 => self.control -= 1,
            nav::RIGHT if self.spot == CONTROLS_SPOT && self.control + 1 < CONTROL_ORDER.len() => {
                self.control += 1;
            }
            nav::DOWN if self.spot >= FIRST_ROW && self.spot + 1 < last => self.spot += 1,
            nav::LEFT if self.spot == AUTOPLAY_SPOT => self.spot = BACKGROUND_SPOT,
            nav::LEFT if self.spot == SEARCH_SPOT => self.spot = PENGUIN_SPOT,
            nav::RIGHT if self.spot == BACKGROUND_SPOT => self.spot = AUTOPLAY_SPOT,
            nav::RIGHT if self.spot == AUTOPLAY_SPOT => self.spot = VOLUME_SPOT,
            nav::LEFT if self.spot == VOLUME_SPOT => self.spot = AUTOPLAY_SPOT,
            nav::RIGHT if self.spot == PENGUIN_SPOT => self.spot = SEARCH_SPOT,
            nav::ACCEPT => {
                return match self.spot {
                    PENGUIN_SPOT => Action::Penguins,
                    SEARCH_SPOT => {
                        self.typing = Some(self.query.clone());
                        Action::Redraw
                    }
                    BACKGROUND_SPOT => {
                        self.background = !self.background;
                        Action::Background(self.background)
                    }
                    AUTOPLAY_SPOT => {
                        self.autoplay = !self.autoplay;
                        Action::Autoplay(self.autoplay)
                    }
                    VOLUME_SPOT => {
                        self.slide = true;
                        Action::Redraw
                    }
                    CONTROLS_SPOT => self.use_control(),
                    row => Action::Play(row - FIRST_ROW),
                };
            }
            nav::BACK => return Action::Close,
            _ => return Action::None,
        }
        self.follow();
        Action::Redraw
    }

    /// A key pressed with Ctrl held, while the search box takes typing: V pastes, Backspace clears
    /// the box.
    pub fn chord(&mut self, vk: u8) -> Action {
        let Some(typing) = self.typing.as_mut() else {
            return Action::None;
        };
        match vk {
            VK_V => Action::Paste,
            VK_BACKSPACE if !typing.is_empty() => {
                typing.clear();
                Action::Redraw
            }
            _ => Action::None,
        }
    }

    /// Puts `text`, pasted, at the end of the search being typed, as one line and no longer than
    /// [`LONGEST`] in all. Whether the box changed.
    pub fn paste(&mut self, text: &str) -> bool {
        let Some(typing) = self.typing.as_mut() else {
            return false;
        };
        let text = crate::link::clean(text);
        let room = LONGEST.saturating_sub(typing.chars().count());
        let before = typing.len();
        typing.extend(text.chars().take(room));
        typing.len() != before
    }

    /// A key pressed on the keyboard while nothing is typed: space pauses, R turns the video to
    /// fill the screen and back.
    pub fn key(&mut self, vk: u8, shift: bool) -> Action {
        let Some(typing) = self.typing.as_mut() else {
            let press = match vk {
                VK_SPACE => nav::PAUSE,
                VK_R => nav::TURN,
                _ => 0,
            };
            return self.control(press).unwrap_or(Action::None);
        };
        match vk {
            VK_ENTER => {
                let query = typing.trim().to_string();
                self.typing = None;
                if query.is_empty() {
                    return Action::Redraw;
                }
                self.query = query.clone();
                Action::Search(query)
            }
            VK_ESCAPE => {
                self.typing = None;
                Action::Redraw
            }
            VK_BACKSPACE => {
                typing.pop();
                Action::Redraw
            }
            _ => match typed(vk, shift) {
                Some(c) if typing.chars().count() < LONGEST => {
                    typing.push(c);
                    Action::Redraw
                }
                _ => Action::None,
            },
        }
    }

    /// The screen as it is now, over `backdrop`, with the player's name pill at the top and
    /// PengTube's icon as the penguin button.
    pub fn draw(&self, backdrop: &Art, pill: Option<&Art>, icon: Option<&Art>) -> Art {
        let (width, height) = SCREEN;
        let mut canvas = draw::canvas(width, height, [15, 15, 15, 255]);
        let all = (0, i64::from(height));
        draw::picture(&mut canvas, backdrop, 0, 0, all);
        match pill {
            Some(pill) => {
                let x = HEADER.x as i64 + (HEADER.width as i64 - i64::from(pill.width)) / 2;
                let y = HEADER.y as i64 + (HEADER.height as i64 - i64::from(pill.height)) / 2;
                draw::picture(&mut canvas, pill, x, y, all);
            }
            None => {
                let size = 34.0;
                let name = "PengTube";
                let x = (width as f32 - draw::width(draw::bold(), size, name)) / 2.0;
                draw::text(&mut canvas, draw::bold(), size, name, (x, 46.0), WHITE, all);
            }
        }
        self.draw_switches(&mut canvas);
        self.draw_search(&mut canvas, icon);
        if self.playing.is_some() {
            self.draw_controls(&mut canvas);
        }
        self.draw_feed(&mut canvas);
        canvas
    }

    fn draw_search(&self, canvas: &mut Art, icon: Option<&Art>) {
        let all = (0, i64::from(SCREEN.1));
        let radius = SEARCH.height / 2.0;
        draw::fill(canvas, SEARCH, radius, FIELD);
        if let Some(icon) = icon {
            let x = BUTTON.x + (BUTTON.width - icon.width as f32) / 2.0;
            let y = BUTTON.y + (BUTTON.height - icon.height as f32) / 2.0;
            draw::picture(canvas, icon, x.round() as i64, y.round() as i64, all);
        }
        if self.spot == PENGUIN_SPOT {
            let ring = Rect {
                x: BUTTON.x - 3.0,
                y: BUTTON.y - 3.0,
                width: BUTTON.width + 6.0,
                height: BUTTON.height + 6.0,
            };
            draw::outline(canvas, ring, ring.height / 2.0, 2.5, WHITE);
        }
        let size = SEARCH_TEXT;
        let (left, room) = search_text();
        let (shown, colour) = match &self.typing {
            // The end of what is typed shows, then the cursor.
            Some(typing) => (tail(size, &format!("{typing}|"), room), WHITE),
            None if self.query.is_empty() => ("Search".to_string(), GREY),
            None => {
                let shown = short_link(&self.query);
                let lines = draw::wrap(draw::regular(), size, shown, room, 1);
                (lines.into_iter().next().unwrap_or_default(), WHITE)
            }
        };
        let baseline = SEARCH.y + SEARCH.height / 2.0 + 8.0;
        let at = (left, baseline);
        draw::text(canvas, draw::regular(), size, &shown, at, colour, all);
        if self.typing.is_some() {
            draw::outline(canvas, SEARCH, radius, 2.5, RED);
        } else if self.spot == SEARCH_SPOT {
            draw::outline(canvas, SEARCH, radius, 2.5, WHITE);
        }
    }

    fn draw_switches(&self, canvas: &mut Art) {
        let spots = [
            (
                BACKGROUND_SWITCH,
                "Play in BG",
                self.background,
                BACKGROUND_SPOT,
            ),
            (AUTOPLAY_SWITCH, "Autoplay", self.autoplay, AUTOPLAY_SPOT),
        ];
        for (rect, words, on, spot) in spots {
            draw_switch(canvas, rect, words, on, self.spot == spot);
        }
        draw_slider(
            canvas,
            VOLUME_SLIDER,
            "Volume",
            self.volume,
            self.spot == VOLUME_SPOT,
            self.sliding(),
        );
    }

    /// The video's controls, each an icon in its share of the row, the skips with how far they
    /// go beside them; the one highlighted outlined.
    fn draw_controls(&self, canvas: &mut Art) {
        let all = (0, i64::from(SCREEN.1));
        let count = CONTROL_ORDER.len() as f32;
        let wide = (CONTROLS.width - CONTROL_GAP * (count - 1.0)) / count;
        let seconds = SKIP.to_string();
        let size = 14.0;
        for (n, control) in CONTROL_ORDER.into_iter().enumerate() {
            let rect = Rect {
                x: CONTROLS.x + n as f32 * (wide + CONTROL_GAP),
                width: wide,
                ..CONTROLS
            };
            draw::fill(canvas, rect, rect.height / 2.0, FIELD);
            let glyph = match control {
                Control::PlayPause if self.paused => Glyph::Play,
                Control::PlayPause => Glyph::Pause,
                Control::Back => Glyph::Back,
                Control::Forward => Glyph::Forward,
                Control::Next => Glyph::Next,
            };
            let words = matches!(control, Control::Back | Control::Forward);
            let text = draw::width(draw::regular(), size, &seconds);
            let glyph_size = 13.0;
            let gap = 5.0;
            let span = glyph_size + if words { gap + text } else { 0.0 };
            let left = rect.x + (rect.width - span) / 2.0;
            let middle = rect.y + rect.height / 2.0;
            let [r, g, b, _] = WHITE;
            let width = canvas.width as usize;
            glyph::draw(
                &mut canvas.rgba,
                width,
                glyph,
                (left + glyph_size / 2.0, middle),
                glyph_size,
                [r, g, b],
                1.0,
            );
            if words {
                let at = (left + glyph_size + gap, middle + size * 0.35);
                draw::text(canvas, draw::regular(), size, &seconds, at, WHITE, all);
            }
            if self.spot == CONTROLS_SPOT && self.control == n {
                draw::outline(canvas, rect, rect.height / 2.0, 2.5, WHITE);
            }
        }
    }

    fn draw_feed(&self, canvas: &mut Art) {
        let top = self.feed_top();
        let clip = (top as i64, i64::from(SCREEN.1));
        if let Some(note) = &self.note {
            let size = 22.0;
            let x = (SCREEN.0 as f32 - draw::width(draw::regular(), size, note)) / 2.0;
            draw::text(
                canvas,
                draw::regular(),
                size,
                note,
                (x, top + 60.0),
                GREY,
                clip,
            );
            return;
        }
        for (row, entry) in self.entries.iter().enumerate().skip(self.top) {
            let y = top + (row - self.top) as f32 * ROW;
            if y >= SCREEN.1 as f32 {
                break;
            }
            let thumb_at = (12, y as i64 + 6);
            match &entry.thumb {
                Some(thumb) => draw::picture(canvas, thumb, thumb_at.0, thumb_at.1, clip),
                None => {
                    let rect = Rect {
                        x: thumb_at.0 as f32,
                        y: thumb_at.1 as f32,
                        width: THUMB.0 as f32,
                        height: THUMB.1 as f32,
                    };
                    draw::fill(canvas, rect, 0.0, FIELD);
                }
            }
            if !entry.length.is_empty() {
                let size = 14.0;
                let w = draw::width(draw::bold(), size, &entry.length);
                let tag = Rect {
                    x: 12.0 + THUMB.0 as f32 - w - 12.0,
                    y: y + 6.0 + THUMB.1 as f32 - 22.0,
                    width: w + 8.0,
                    height: 18.0,
                };
                draw::fill(canvas, tag, 4.0, [0, 0, 0, 200]);
                let at = (tag.x + 4.0, tag.y + 14.0);
                draw::text(canvas, draw::bold(), size, &entry.length, at, WHITE, clip);
            }
            let x = 12.0 + THUMB.0 as f32 + 14.0;
            let room = SCREEN.0 as f32 - x - 12.0;
            let size = 19.0;
            let lines = draw::wrap(draw::bold(), size, &entry.title, room, 3);
            for (n, line) in lines.iter().enumerate() {
                let at = (x, y + 30.0 + n as f32 * 24.0);
                draw::text(canvas, draw::bold(), size, line, at, WHITE, clip);
            }
            let under = draw::wrap(draw::regular(), 15.0, &entry.channel, room, 1);
            if let Some(channel) = under.first() {
                let at = (x, y + 32.0 + lines.len() as f32 * 24.0);
                draw::text(canvas, draw::regular(), 15.0, channel, at, GREY, clip);
            }
            let rect = Rect {
                x: 4.0,
                y: y + 1.0,
                width: SCREEN.0 as f32 - 8.0,
                height: ROW - 2.0,
            };
            if self.playing.as_deref() == Some(entry.id.as_str()) {
                let bar = Rect {
                    x: 4.0,
                    y: y + 6.0,
                    width: 4.0,
                    height: THUMB.1 as f32,
                };
                draw::fill(canvas, bar, 0.0, RED);
            }
            if self.spot == FIRST_ROW + row {
                draw::outline(canvas, rect, 12.0, 3.0, WHITE);
            }
        }
        if self.loading {
            let y = top + self.entries.len().saturating_sub(self.top) as f32 * ROW;
            let (size, words) = (19.0, "Loading…");
            let x = (SCREEN.0 as f32 - draw::width(draw::regular(), size, words)) / 2.0;
            draw::text(
                canvas,
                draw::regular(),
                size,
                words,
                (x, y + 40.0),
                GREY,
                clip,
            );
        }
    }
}

/// A switch in `rect`: its words, then the switch itself beside them, red and to the right when
/// `on`, both centred, and outlined when `selected`.
fn draw_switch(canvas: &mut Art, rect: Rect, words: &str, on: bool, selected: bool) {
    let all = (0, i64::from(SCREEN.1));
    let size = 18.0;
    let (wide, gap, track_width) = (draw::width(draw::regular(), size, words), 12.0, 46.0);
    let left = rect.x + (rect.width - wide - gap - track_width) / 2.0;
    let at = (left, rect.y + rect.height / 2.0 + 6.0);
    draw::text(canvas, draw::regular(), size, words, at, WHITE, all);
    let track = Rect {
        x: left + wide + gap,
        y: rect.y + (rect.height - 20.0) / 2.0,
        width: track_width,
        height: 20.0,
    };
    let colour = if on { RED } else { [90, 90, 90, 255] };
    draw::fill(canvas, track, 10.0, colour);
    let knob = Rect {
        x: if on {
            track.x + track.width - 20.0
        } else {
            track.x + 2.0
        },
        y: track.y + 1.0,
        width: 18.0,
        height: 18.0,
    };
    draw::fill(canvas, knob, 9.0, WHITE);
    if selected {
        draw::outline(canvas, rect, rect.height / 2.0, 2.5, WHITE);
    }
}

/// A slider in `rect`: its words, then a track filled red up to `step` of [`LOUDEST`] with the knob
/// there, both centred, and outlined when `selected`.
/// `taken` rings the knob in the highlight's place: left and right turn it.
fn draw_slider(canvas: &mut Art, rect: Rect, words: &str, step: u8, selected: bool, taken: bool) {
    let all = (0, i64::from(SCREEN.1));
    let size = 18.0;
    let (wide, gap, track_width) = (draw::width(draw::regular(), size, words), 12.0, 56.0);
    let left = rect.x + (rect.width - wide - gap - track_width) / 2.0;
    let at = (left, rect.y + rect.height / 2.0 + 6.0);
    draw::text(canvas, draw::regular(), size, words, at, WHITE, all);
    let track = Rect {
        x: left + wide + gap,
        y: rect.y + (rect.height - 6.0) / 2.0,
        width: track_width,
        height: 6.0,
    };
    draw::fill(canvas, track, 3.0, [90, 90, 90, 255]);
    // The knob's middle goes from one end of the track to the other, its edges staying on it.
    let middle = 9.0 + (track.width - 18.0) * f32::from(step) / f32::from(LOUDEST);
    let filled = Rect {
        width: middle,
        ..track
    };
    draw::fill(canvas, filled, 3.0, RED);
    let knob = Rect {
        x: track.x + middle - 9.0,
        y: rect.y + (rect.height - 18.0) / 2.0,
        width: 18.0,
        height: 18.0,
    };
    draw::fill(canvas, knob, 9.0, WHITE);
    if taken {
        let ring = Rect {
            x: knob.x - 4.0,
            y: knob.y - 4.0,
            width: knob.width + 8.0,
            height: knob.height + 8.0,
        };
        draw::outline(canvas, ring, ring.height / 2.0, 2.0, WHITE);
    }
    if selected && !taken {
        draw::outline(canvas, rect, rect.height / 2.0, 2.5, WHITE);
    }
}

/// How loud a volume step plays: its share of full, squared, as loudness is heard.
pub fn gain(step: u8) -> f32 {
    (f32::from(step.min(LOUDEST)) / f32::from(LOUDEST)).powi(2)
}

pub const VK_BACKSPACE: u8 = 0x08;
pub const VK_ENTER: u8 = 0x0d;
pub const VK_ESCAPE: u8 = 0x1b;
pub const VK_SPACE: u8 = 0x20;
pub const VK_R: u8 = 0x52;
pub const VK_V: u8 = 0x56;

/// As much of the end of `text` as fits in `room` at `size`.
fn tail(size: f32, text: &str, room: f32) -> String {
    let mut start = text.len();
    for (at, _) in text.char_indices().rev() {
        if draw::width(draw::regular(), size, &text[at..]) > room {
            break;
        }
        start = at;
    }
    text[start..].to_string()
}

/// A search as the box shows it once searched: a link without its `https://www.`, and only as
/// much as could ever fit, as the box cuts it to fit with an ellipsis.
fn short_link(query: &str) -> &str {
    let lower = query.get(..8).unwrap_or(query).to_ascii_lowercase();
    let mut shown = query;
    for scheme in ["https://", "http://"] {
        if lower.starts_with(scheme) {
            shown = &shown[scheme.len()..];
        }
    }
    if shown
        .get(..4)
        .is_some_and(|w| w.eq_ignore_ascii_case("www."))
    {
        shown = &shown[4..];
    }
    let end = shown
        .char_indices()
        .nth(120)
        .map_or(shown.len(), |(at, _)| at);
    &shown[..end]
}

/// The character a key types, on a US layout: letters, digits, space and the punctuation words
/// and links are written with.
pub fn typed(vk: u8, shift: bool) -> Option<char> {
    let c = match vk {
        0x41..=0x5a if shift => vk as char,
        0x41..=0x5a => (vk as char).to_ascii_lowercase(),
        b'1' if shift => '!',
        b'2' if shift => '@',
        b'3' if shift => '#',
        b'5' if shift => '%',
        b'7' if shift => '&',
        b'9' if shift => '(',
        b'0' if shift => ')',
        0x30..=0x39 => vk as char,
        0xbb if shift => '+',
        0xbb => '=',
        VK_SPACE => ' ',
        0xbd if shift => '_',
        0xbd => '-',
        0xde if shift => '"',
        0xde => '\'',
        0xbc => ',',
        0xbe => '.',
        0xbf if shift => '?',
        0xbf => '/',
        0xba if shift => ':',
        0xba => ';',
        _ => return None,
    };
    Some(c)
}

/// A key held in the search box types again after [`REPEAT_AFTER`], then every [`REPEAT_EVERY`],
/// as keyboards do.
pub const REPEAT_AFTER: Duration = Duration::from_millis(450);
pub const REPEAT_EVERY: Duration = Duration::from_millis(35);

/// The key last pressed that types or deletes, while it is held.
#[derive(Default)]
pub struct Repeat {
    key: Option<(u8, Instant)>,
}

impl Repeat {
    /// One poll at `now`, with the keys just pressed and all those held: the key to type again,
    /// if it is time.
    pub fn poll(&mut self, pressed: &[u8], held: &[u8], now: Instant) -> Option<u8> {
        let repeats = |vk: u8| vk == VK_BACKSPACE || typed(vk, false).is_some();
        if let Some(&vk) = pressed.iter().rev().find(|&&vk| repeats(vk)) {
            self.key = Some((vk, now + REPEAT_AFTER));
            return None;
        }
        let (vk, next) = self.key?;
        if !held.contains(&vk) {
            self.key = None;
            return None;
        }
        if now < next {
            return None;
        }
        self.key = Some((vk, now + REPEAT_EVERY));
        Some(vk)
    }
}

/// The size of the search box's text.
const SEARCH_TEXT: f32 = 22.0;

/// Where the search box's text starts, and how wide it may be.
fn search_text() -> (f32, f32) {
    let left = BUTTON.x + BUTTON.width + 14.0;
    (left, SEARCH.x + SEARCH.width - left - 24.0)
}

/// Searches for penguins: one picked at random the first time PengTube opens, and each time the
/// penguin button is pressed. They are in `penguins.txt`, one to a line.
pub fn penguins() -> Vec<&'static str> {
    include_str!("../penguins.txt")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str) -> Entry {
        Entry {
            id: id.to_string(),
            title: format!("video {id}"),
            channel: "someone".into(),
            length: "1:00".into(),
            seconds: None,
            thumb: None,
        }
    }

    fn app_with(rows: usize) -> App {
        let mut app = App::new("penguins".into(), false, true, LOUDEST);
        app.found((0..rows).map(|n| entry(&n.to_string())).collect());
        app
    }

    #[test]
    fn the_highlight_moves_through_the_switches_the_search_box_and_the_feed() {
        let (bg, auto) = (BACKGROUND_SPOT, AUTOPLAY_SPOT);
        let cases = [
            ("right to autoplay", bg, nav::RIGHT, auto),
            ("left back to play in BG", auto, nav::LEFT, bg),
            ("not past play in BG", bg, nav::LEFT, bg),
            ("right to the volume", auto, nav::RIGHT, VOLUME_SPOT),
            ("left back to autoplay", VOLUME_SPOT, nav::LEFT, auto),
            (
                "nothing right of the volume",
                VOLUME_SPOT,
                nav::RIGHT,
                VOLUME_SPOT,
            ),
            ("nothing above the switches", auto, nav::UP, auto),
            (
                "nothing above the volume",
                VOLUME_SPOT,
                nav::UP,
                VOLUME_SPOT,
            ),
            ("down from play in BG", bg, nav::DOWN, SEARCH_SPOT),
            ("down from autoplay", auto, nav::DOWN, SEARCH_SPOT),
            ("down from the volume", VOLUME_SPOT, nav::DOWN, SEARCH_SPOT),
            ("up from the penguin button", PENGUIN_SPOT, nav::UP, bg),
            ("up from the search box", SEARCH_SPOT, nav::UP, auto),
            (
                "left to the penguin button",
                SEARCH_SPOT,
                nav::LEFT,
                PENGUIN_SPOT,
            ),
            (
                "right back to the search box",
                PENGUIN_SPOT,
                nav::RIGHT,
                SEARCH_SPOT,
            ),
            (
                "down from the search box",
                SEARCH_SPOT,
                nav::DOWN,
                FIRST_ROW,
            ),
            (
                "down from the penguin button",
                PENGUIN_SPOT,
                nav::DOWN,
                FIRST_ROW,
            ),
            ("down the feed", FIRST_ROW, nav::DOWN, FIRST_ROW + 1),
            (
                "not past the last row",
                FIRST_ROW + 4,
                nav::DOWN,
                FIRST_ROW + 4,
            ),
            ("up to the search box", FIRST_ROW, nav::UP, SEARCH_SPOT),
            ("up the feed", FIRST_ROW + 2, nav::UP, FIRST_ROW + 1),
            (
                "sideways does nothing in the feed",
                FIRST_ROW,
                nav::LEFT,
                FIRST_ROW,
            ),
        ];
        for (name, from, press, want) in cases {
            let mut app = app_with(5);
            app.spot = from;
            app.press(press);
            assert_eq!(app.spot, want, "{name}");
        }
        let mut empty = app_with(0);
        empty.spot = SEARCH_SPOT;
        empty.press(nav::DOWN);
        assert_eq!(empty.spot, SEARCH_SPOT, "no feed to go down to");
    }

    #[test]
    fn while_a_video_plays_its_controls_sit_between_the_search_box_and_the_feed() {
        let cases = [
            (
                "down from the search box",
                SEARCH_SPOT,
                0,
                nav::DOWN,
                CONTROLS_SPOT,
                0,
            ),
            (
                "down from the penguin",
                PENGUIN_SPOT,
                0,
                nav::DOWN,
                CONTROLS_SPOT,
                0,
            ),
            (
                "down to the feed",
                CONTROLS_SPOT,
                2,
                nav::DOWN,
                FIRST_ROW,
                2,
            ),
            ("up from the feed", FIRST_ROW, 0, nav::UP, CONTROLS_SPOT, 0),
            (
                "up to the search box",
                CONTROLS_SPOT,
                1,
                nav::UP,
                SEARCH_SPOT,
                1,
            ),
            (
                "right along them",
                CONTROLS_SPOT,
                1,
                nav::RIGHT,
                CONTROLS_SPOT,
                2,
            ),
            (
                "left along them",
                CONTROLS_SPOT,
                1,
                nav::LEFT,
                CONTROLS_SPOT,
                0,
            ),
            (
                "not right past the last",
                CONTROLS_SPOT,
                3,
                nav::RIGHT,
                CONTROLS_SPOT,
                3,
            ),
            (
                "not left past the first",
                CONTROLS_SPOT,
                0,
                nav::LEFT,
                CONTROLS_SPOT,
                0,
            ),
        ];
        for (name, from, control, press, spot, want) in cases {
            let mut app = app_with(5);
            app.play(1);
            app.spot = from;
            app.control = control;
            app.press(press);
            assert_eq!((app.spot, app.control), (spot, want), "{name}");
        }
        let mut stopped = app_with(5);
        stopped.spot = SEARCH_SPOT;
        stopped.press(nav::DOWN);
        assert_eq!(stopped.spot, FIRST_ROW, "no controls while nothing plays");
        stopped.press(nav::UP);
        assert_eq!(stopped.spot, SEARCH_SPOT, "nor on the way back up");
    }

    #[test]
    fn the_video_s_controls_pause_skip_and_play_the_next() {
        let cases = [
            ("pause", 1, Control::PlayPause, Action::Pause, true),
            ("back", 1, Control::Back, Action::Skip(-SKIP), false),
            ("forward", 1, Control::Forward, Action::Skip(SKIP), false),
            ("the next", 1, Control::Next, Action::Next(2), false),
            ("none after the last", 4, Control::Next, Action::None, false),
        ];
        for (name, playing, control, want, paused) in cases {
            let mut app = app_with(5);
            app.play(playing);
            app.spot = CONTROLS_SPOT;
            app.control = CONTROL_ORDER.iter().position(|c| *c == control).unwrap();
            assert_eq!(app.press(nav::ACCEPT), want, "{name}");
            assert_eq!(app.paused, paused, "{name}: paused");
        }
        let mut app = app_with(5);
        app.play(1);
        app.spot = CONTROLS_SPOT;
        app.press(nav::ACCEPT);
        app.press(nav::ACCEPT);
        assert!(!app.paused, "a second press plays on");
    }

    #[test]
    fn accept_does_what_the_highlight_is_on() {
        let cases = [
            ("a row plays", FIRST_ROW + 2, Action::Play(2)),
            (
                "play in BG switches",
                BACKGROUND_SPOT,
                Action::Background(true),
            ),
            ("autoplay switches", AUTOPLAY_SPOT, Action::Autoplay(false)),
            ("the search box takes typing", SEARCH_SPOT, Action::Redraw),
            (
                "the penguin button searches",
                PENGUIN_SPOT,
                Action::Penguins,
            ),
        ];
        for (name, spot, want) in cases {
            let mut app = app_with(5);
            app.spot = spot;
            assert_eq!(app.press(nav::ACCEPT), want, "{name}");
        }
        let mut app = app_with(5);
        assert_eq!(app.press(nav::BACK), Action::Close, "back closes");
    }

    #[test]
    fn new_results_keep_the_highlight_only_on_the_penguin_button_and_the_video_s_controls() {
        let cases = [
            ("controls, results", CONTROLS_SPOT, 5, CONTROLS_SPOT),
            ("penguin button, results", PENGUIN_SPOT, 5, PENGUIN_SPOT),
            ("penguin button, nothing", PENGUIN_SPOT, 0, PENGUIN_SPOT),
            ("search box, results", SEARCH_SPOT, 5, FIRST_ROW),
            ("search box, nothing", SEARCH_SPOT, 0, SEARCH_SPOT),
        ];
        for (name, spot, rows, want) in cases {
            let mut app = app_with(5);
            app.spot = spot;
            app.found((0..rows).map(|n| entry(&n.to_string())).collect());
            assert_eq!(app.spot, want, "{name}");
        }
    }

    #[test]
    fn the_video_after_the_one_that_ends_plays_next() {
        let cases = [
            ("the next in the feed", 2, "2", Some(3)),
            ("none after the last", 4, "4", None),
            ("not one that no longer plays", 2, "1", None),
        ];
        for (name, playing, ended, want) in cases {
            let mut app = app_with(5);
            app.play(playing);
            assert_eq!(app.after(ended), want, "{name}");
        }
        let mut app = app_with(5);
        app.play(2);
        app.found(vec![entry("7"), entry("8")]);
        assert_eq!(app.after("2"), None, "not once the feed changed");
        let mut app = app_with(5);
        app.play(2);
        app.autoplay = false;
        assert_eq!(app.after("2"), None, "not with autoplay off");
    }

    #[test]
    fn left_and_right_hold_on_the_volume_only_where_they_turn_it() {
        type Set = fn(&mut App);
        let cases: [(&str, usize, Set, bool); 5] = [
            ("taken", VOLUME_SPOT, |app| app.slide = true, true),
            ("on the volume, not taken", VOLUME_SPOT, |_| {}, false),
            (
                "typing",
                VOLUME_SPOT,
                |app| {
                    app.slide = true;
                    app.typing = Some(String::new());
                },
                false,
            ),
            (
                "full screen",
                VOLUME_SPOT,
                |app| {
                    app.play(0);
                    app.slide = true;
                    app.turned = true;
                },
                false,
            ),
            ("on autoplay", AUTOPLAY_SPOT, |app| app.slide = true, false),
        ];
        for (name, spot, set, want) in cases {
            let mut app = app_with(3);
            set(&mut app);
            app.spot = spot;
            assert_eq!(app.sliding(), want, "{name}");
            let turned = matches!(app.press(nav::LEFT), Action::Volume(_));
            assert_eq!(turned, want, "{name}: left turns the volume");
        }
    }

    #[test]
    fn accept_takes_the_volume_and_accept_or_back_lets_it_go() {
        let mut app = App::new("penguins".into(), false, true, 10);
        app.spot = VOLUME_SPOT;
        // (name, press, action, volume, taken)
        let steps = [
            ("accept takes it", nav::ACCEPT, Action::Redraw, 10, true),
            ("left turns it down", nav::LEFT, Action::Volume(9), 9, true),
            (
                "right turns it up",
                nav::RIGHT,
                Action::Volume(10),
                10,
                true,
            ),
            ("up stays on it", nav::UP, Action::None, 10, true),
            ("down stays on it", nav::DOWN, Action::None, 10, true),
            ("accept lets it go", nav::ACCEPT, Action::Redraw, 10, false),
            (
                "accept takes it again",
                nav::ACCEPT,
                Action::Redraw,
                10,
                true,
            ),
            (
                "back lets it go, not closing",
                nav::BACK,
                Action::Redraw,
                10,
                false,
            ),
        ];
        for (name, press, action, volume, taken) in steps {
            assert_eq!(app.press(press), action, "{name}");
            assert_eq!(
                (app.volume, app.slide, app.spot),
                (volume, taken, VOLUME_SPOT),
                "{name}"
            );
        }
        assert_eq!(
            app.press(nav::LEFT),
            Action::Redraw,
            "left moves once let go"
        );
        assert_eq!(
            app.spot, AUTOPLAY_SPOT,
            "left moves to autoplay once let go"
        );
    }

    #[test]
    fn left_and_right_on_the_volume_turn_it_down_and_up_as_far_as_it_goes() {
        let cases = [
            ("down a step", 6, nav::LEFT, 5, Action::Volume(5)),
            ("up a step", 6, nav::RIGHT, 7, Action::Volume(7)),
            ("not below silent", 0, nav::LEFT, 0, Action::None),
            ("not above full", LOUDEST, nav::RIGHT, LOUDEST, Action::None),
        ];
        for (name, volume, press, want, action) in cases {
            let mut app = App::new("penguins".into(), false, true, volume);
            app.spot = VOLUME_SPOT;
            app.slide = true;
            assert_eq!(app.press(press), action, "{name}");
            assert_eq!((app.volume, app.spot), (want, VOLUME_SPOT), "{name}");
        }
        assert_eq!(
            App::new("x".into(), false, true, 200).volume,
            LOUDEST,
            "a saved step past full"
        );
    }

    #[test]
    fn the_volume_plays_silent_to_full_and_louder_at_each_step() {
        assert_eq!((gain(0), gain(LOUDEST)), (0.0, 1.0));
        for step in 1..=LOUDEST {
            assert!(gain(step) > gain(step - 1), "step {step} is louder");
        }
        assert!(gain(LOUDEST / 2) < 0.5, "half way plays quieter than half");
    }

    #[test]
    fn the_feed_asks_for_more_only_near_its_end_and_once_at_a_time() {
        let full = feed::PAGE;
        let cases = [
            ("highlight far from the end", full, FIRST_ROW, None, None),
            (
                "highlight near the end",
                full,
                FIRST_ROW + full - NEAR,
                None,
                Some(2 * full),
            ),
            (
                "video playing near the end",
                full,
                SEARCH_SPOT,
                Some(full - 1),
                Some(2 * full),
            ),
            (
                "a search that found less than a page",
                full - 1,
                FIRST_ROW + full - 2,
                None,
                None,
            ),
        ];
        for (name, rows, spot, playing, want) in cases {
            let mut app = app_with(rows);
            if let Some(index) = playing {
                app.play(index);
            }
            app.spot = spot;
            assert_eq!(app.ask_more(), want, "{name}");
            assert_eq!(app.loading, want.is_some(), "{name}: says it is loading");
            assert_eq!(app.ask_more(), None, "{name}: not again while loading");
        }
    }

    #[test]
    fn more_videos_go_under_the_feed_and_the_highlight_and_scroll_stay() {
        let mut app = app_with(feed::PAGE);
        for _ in 0..feed::PAGE {
            app.press(nav::DOWN);
        }
        let (spot, top) = (app.spot, app.top);
        assert!(top > 0, "scrolled");
        assert!(app.ask_more().is_some());
        let found: Vec<Entry> = (0..2 * feed::PAGE).map(|n| entry(&n.to_string())).collect();
        let added = app.more(found);
        assert_eq!(
            added,
            feed::PAGE..2 * feed::PAGE,
            "only the new ones are added"
        );
        assert_eq!((app.spot, app.top, app.loading), (spot, top, false));
        app.press(nav::DOWN);
        assert_eq!(app.spot, spot + 1, "the highlight goes on into them");
    }

    #[test]
    fn the_feed_stops_asking_at_its_most_when_nothing_new_comes_or_asking_fails() {
        let page = |from: usize| {
            (from..from + feed::PAGE)
                .map(|n| entry(&n.to_string()))
                .collect()
        };
        let at_end = |app: &mut App| app.spot = FIRST_ROW + app.entries.len() - 1;
        let mut app = app_with(feed::PAGE);
        let mut pages = 1;
        for _ in 0..feed::MOST {
            at_end(&mut app);
            let Some(count) = app.ask_more() else { break };
            app.more(page(app.entries.len()));
            pages += 1;
            assert_eq!(count, pages * feed::PAGE);
        }
        assert_eq!(app.entries.len(), feed::MOST, "stops at the most");
        let mut app = app_with(feed::PAGE);
        at_end(&mut app);
        app.ask_more();
        assert!(app.more(page(0)).is_empty());
        at_end(&mut app);
        assert_eq!(app.ask_more(), None, "nothing new came");
        let mut app = app_with(feed::PAGE);
        at_end(&mut app);
        app.ask_more();
        app.no_more();
        assert_eq!(
            (app.loading, app.ask_more()),
            (false, None),
            "asking failed"
        );
    }

    #[test]
    fn the_feed_scrolls_to_keep_the_highlight_shown() {
        let mut app = app_with(30);
        let shown = app.rows_shown();
        for _ in 0..shown + 3 {
            app.press(nav::DOWN);
        }
        let row = app.spot - FIRST_ROW;
        assert!(row >= app.top && row < app.top + shown, "the row is shown");
        assert!(app.top > 0, "the feed moved");
        for _ in 0..40 {
            app.press(nav::UP);
        }
        assert_eq!((app.spot, app.top), (AUTOPLAY_SPOT, 0), "back at the top");
    }

    #[test]
    fn typing_edits_the_search_until_enter_or_escape() {
        let type_keys = |app: &mut App, keys: &[(u8, bool)]| {
            keys.iter().map(|&(vk, shift)| app.key(vk, shift)).last()
        };
        let mut app = app_with(3);
        app.spot = SEARCH_SPOT;
        app.press(nav::ACCEPT);
        assert_eq!(
            app.typing.as_deref(),
            Some("penguins"),
            "starts from the search"
        );
        let keys = [
            (VK_BACKSPACE, false),
            (b'S', true),
            (VK_SPACE, false),
            (b'1', true),
        ];
        type_keys(&mut app, &keys);
        assert_eq!(app.typing.as_deref(), Some("penguinS !"));
        assert_eq!(
            app.press(nav::DOWN),
            Action::None,
            "the arrows wait while typing"
        );
        assert_eq!(
            app.key(VK_ENTER, false),
            Action::Search("penguinS !".into())
        );
        assert_eq!(
            (app.typing.as_deref(), app.query.as_str()),
            (None, "penguinS !")
        );

        app.press(nav::ACCEPT);
        type_keys(&mut app, &[(b'X', false)]);
        app.key(VK_ESCAPE, false);
        assert_eq!(
            (app.typing.as_deref(), app.query.as_str()),
            (None, "penguinS !"),
            "escape keeps the search as it was"
        );
    }

    #[test]
    fn a_sends_the_search_and_b_leaves_it_as_enter_and_esc_do() {
        let cases = [
            (
                "A sends",
                nav::ACCEPT,
                Action::Search("penguinsx".into()),
                "penguinsx",
            ),
            ("B leaves", nav::BACK, Action::Redraw, "penguins"),
        ];
        for (name, press, want, query) in cases {
            let mut app = app_with(3);
            app.spot = SEARCH_SPOT;
            app.press(nav::ACCEPT);
            app.key(b'X', false);
            assert_eq!(app.press(press), want, "{name}");
            assert_eq!(
                (app.typing.as_deref(), app.query.as_str()),
                (None, query),
                "{name}: the box is left"
            );
        }
    }

    #[test]
    fn ctrl_v_pastes_one_clean_line_up_to_the_longest_and_ctrl_backspace_clears() {
        let mut app = app_with(3);
        assert_eq!(app.chord(VK_V), Action::None, "not while not typing");
        assert!(!app.paste("x"), "nothing to paste into");
        app.spot = SEARCH_SPOT;
        app.press(nav::ACCEPT);
        app.chord(VK_BACKSPACE);
        assert_eq!(app.typing.as_deref(), Some(""), "cleared");
        assert_eq!(app.chord(VK_V), Action::Paste);
        assert!(app.paste("  https://youtu.be/dQw4w9WgXcQ\r\n"));
        assert_eq!(app.typing.as_deref(), Some("https://youtu.be/dQw4w9WgXcQ"));
        assert_eq!(app.chord(b'X'), Action::None, "other chords type nothing");
        app.chord(VK_BACKSPACE);
        assert!(app.paste(&"a".repeat(2 * LONGEST)));
        assert_eq!(
            app.typing.as_ref().map(|t| t.chars().count()),
            Some(LONGEST)
        );
        assert!(!app.paste("more"), "full");
        assert_eq!(
            app.key(b'A', false),
            Action::None,
            "typing stops at the longest too"
        );
        app.chord(VK_BACKSPACE);
        app.paste("one\ntwo\u{1b}three");
        assert_eq!(app.typing.as_deref(), Some("one two three"));
    }

    #[test]
    fn a_long_link_shows_its_end_while_typed_and_its_start_once_searched() {
        let link = format!("https://www.youtube.com/playlist?list={}", "x".repeat(400));
        let mut app = app_with(3);
        app.spot = SEARCH_SPOT;
        app.press(nav::ACCEPT);
        app.chord(VK_BACKSPACE);
        app.paste(&link);
        let (_, room) = search_text();
        let shown = tail(SEARCH_TEXT, &format!("{link}|"), room);
        assert!(shown.ends_with("xx|") && shown.len() < 60, "{shown}");
        assert_eq!(app.key(VK_ENTER, false), Action::Search(link.clone()));
        assert!(short_link(&link).starts_with("youtube.com/playlist?list=xx"));
        assert!(short_link(&link).chars().count() <= 120);
        assert_eq!(short_link("penguins"), "penguins");
        app.draw(&draw::canvas(SCREEN.0, SCREEN.1, [0; 4]), None, None);
    }

    #[test]
    fn keys_type_what_a_us_keyboard_does() {
        let cases = [
            ('a', 0x41, false),
            ('A', 0x41, true),
            ('7', 0x37, false),
            ('&', 0x37, true),
            ('-', 0xbd, false),
            ('?', 0xbf, true),
            ('/', 0xbf, false),
            (':', 0xba, true),
            ('=', 0xbb, false),
            ('@', b'2', true),
            ('#', b'3', true),
            ('%', b'5', true),
            (' ', VK_SPACE, false),
        ];
        for (want, vk, shift) in cases {
            assert_eq!(typed(vk, shift), Some(want), "{vk:#x} shift {shift}");
        }
        assert_eq!(typed(0x70, false), None, "F1 types nothing");
    }

    #[test]
    fn a_held_key_types_again_after_a_moment_and_then_often() {
        let start = Instant::now();
        let ms = |n| start + Duration::from_millis(n);
        let a = 0x41;
        let mut repeat = Repeat::default();
        // (time, just pressed, held, typed again)
        let steps: [(u64, &[u8], &[u8], Option<u8>); 7] = [
            (0, &[a], &[a], None),
            (300, &[], &[a], None),
            (450, &[], &[a], Some(a)),
            (460, &[], &[a], None),
            (485, &[], &[a], Some(a)),
            (500, &[VK_BACKSPACE], &[a, VK_BACKSPACE], None),
            (950, &[], &[a, VK_BACKSPACE], Some(VK_BACKSPACE)),
        ];
        for (n, (at, pressed, held, want)) in steps.into_iter().enumerate() {
            assert_eq!(repeat.poll(pressed, held, ms(at)), want, "step {n}");
        }
        assert_eq!(
            repeat.poll(&[], &[a], ms(2000)),
            None,
            "let go of, it stops"
        );
        assert_eq!(repeat.poll(&[], &[a], ms(3000)), None, "and stays stopped");
        let mut enter = Repeat::default();
        enter.poll(&[VK_ENTER], &[VK_ENTER], ms(0));
        assert_eq!(
            enter.poll(&[], &[VK_ENTER], ms(1000)),
            None,
            "enter does not repeat"
        );
    }

    #[test]
    fn while_the_video_fills_the_screen_only_back_does_anything() {
        let cases = [
            ("up", nav::UP, Action::None, true),
            ("down", nav::DOWN, Action::None, true),
            ("accept", nav::ACCEPT, Action::None, true),
            ("back turns it back", nav::BACK, Action::Turn, false),
        ];
        for (name, press, want, turned) in cases {
            let mut app = app_with(5);
            app.spot = FIRST_ROW + 1;
            app.play(1);
            app.turned = true;
            assert_eq!(app.press(press), want, "{name}");
            assert_eq!(app.turned, turned, "{name}: turned after");
            assert_eq!(app.spot, FIRST_ROW + 1, "{name}: the highlight stays");
        }
    }

    #[test]
    fn x_pauses_and_y_turns_on_the_controller_as_space_and_r_do() {
        let cases = [
            ("x pauses", false, nav::PAUSE, Action::Pause, (true, false)),
            ("y turns", false, nav::TURN, Action::Turn, (false, true)),
            (
                "x pauses full screen",
                true,
                nav::PAUSE,
                Action::Pause,
                (true, true),
            ),
            (
                "y turns back",
                true,
                nav::TURN,
                Action::Turn,
                (false, false),
            ),
        ];
        for (name, turned, press, want, after) in cases {
            let mut app = app_with(2);
            app.turned = turned;
            assert_eq!(app.press(press), Action::None, "{name}: nothing playing");
            app.play(0);
            app.turned = turned;
            assert_eq!(app.press(press), want, "{name}");
            assert_eq!((app.paused, app.turned), after, "{name}");
        }
    }

    #[test]
    fn space_pauses_and_r_turns_only_what_plays() {
        let cases = [
            ("space", VK_SPACE, Action::Pause),
            ("r", VK_R, Action::Turn),
        ];
        for (name, vk, want) in cases {
            let mut app = app_with(2);
            assert_eq!(app.key(vk, false), Action::None, "{name}: nothing playing");
            app.play(0);
            assert_eq!(app.key(vk, false), want, "{name}");
            assert_eq!(
                (app.paused, app.turned),
                (vk == VK_SPACE, vk == VK_R),
                "{name}"
            );
        }
        let mut typing = app_with(2);
        typing.play(0);
        typing.typing = Some(String::new());
        typing.key(VK_R, false);
        assert_eq!(
            typing.typing.as_deref(),
            Some("r"),
            "r is typed in the search box"
        );
    }

    #[test]
    fn the_screen_draws_with_and_without_a_video() {
        let backdrop = draw::canvas(SCREEN.0, SCREEN.1, [15, 15, 15, 255]);
        let mut app = app_with(12);
        let still = app.draw(&backdrop, None, None);
        app.play(0);
        let playing = app.draw(&backdrop, None, None);
        let mut short = app_with(2);
        let done = short.draw(&backdrop, None, None);
        short.loading = true;
        let loading = short.draw(&backdrop, None, None);
        assert!(
            done.rgba != loading.rgba,
            "a row under the feed says more are loading"
        );
        let mut slider = app_with(2);
        slider.spot = VOLUME_SPOT;
        let highlighted = slider.draw(&backdrop, None, None);
        slider.slide = true;
        let taken = slider.draw(&backdrop, None, None);
        // Taken, the knob's ring stands in for the outline: the outline's left end goes, and the
        // ring shows above the knob, under where the outline's top runs.
        let red =
            |art: &Art, x: f32, y: f32| art.rgba[((y as u32 * art.width + x as u32) * 4) as usize];
        let (rect, middle) = (VOLUME_SLIDER, VOLUME_SLIDER.y + VOLUME_SLIDER.height / 2.0);
        assert!(
            red(&highlighted, rect.x + 1.0, middle) > 200,
            "highlighted has an outline"
        );
        assert!(
            red(&taken, rect.x + 1.0, middle) < 100,
            "taken has no outline"
        );
        let ring = |art: &Art| {
            (rect.x as u32 + 60..(rect.x + rect.width) as u32 - 20)
                .any(|x| red(art, x as f32, rect.y + 3.0) > 200)
        };
        assert!(!ring(&highlighted), "highlighted has no ring");
        assert!(ring(&taken), "taken rings the knob");
        assert_eq!(still.rgba.len(), (SCREEN.0 * SCREEN.1 * 4) as usize);
        assert_ne!(still.rgba, playing.rgba, "the feed moves under the video");
        let penguins = penguins();
        assert!(penguins.len() >= 100, "at least a hundred penguin searches");
        let mut names = penguins.clone();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), penguins.len(), "every penguin search differs");
        let room = search_text().1;
        for search in penguins {
            let width = draw::width(draw::regular(), SEARCH_TEXT, search);
            assert!(width <= room, "{search} fits the search box");
        }
    }
}
