//! PengTube's screen while it is open, kept between openings: the search, the feed, the highlight
//! and the video stay as they were. Each time the title starts, the first opening searches for
//! penguins; the switches are saved beside the mod.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

use pengvin_mod::{Host, LogLevel};

use crate::art::{self, Art};
use crate::glyph::{self, Glyph};
use crate::ui::{self, Action, App};
use crate::{feed, home, launch, player, tick};

static APP: Mutex<Option<App>> = Mutex::new(None);
/// Where the switches are saved.
static SAVED: OnceLock<PathBuf> = OnceLock::new();
/// The screen's backdrop, and the player's name pill sized for the top.
static BACKDROP: OnceLock<Art> = OnceLock::new();
static PILL: OnceLock<Option<Art>> = OnceLock::new();
/// PengTube's icon, sized for the penguin button.
static ICON: OnceLock<Art> = OnceLock::new();
/// The watchers that paint the screen and the video.
static SCREEN: AtomicU64 = AtomicU64::new(0);
pub static VIDEO: AtomicU64 = AtomicU64::new(0);
/// Whether the screen shows, and whether the search box takes typing.
pub static SHOWN: AtomicBool = AtomicBool::new(false);
pub static TYPING: AtomicBool = AtomicBool::new(false);
/// Whether PengTube holds the host's input focus, which keeps other mods' hotkeys off the keys.
static HOLDING: AtomicBool = AtomicBool::new(false);
/// Whether the volume is taken, so holding left or right goes on turning it.
pub static SLIDING: AtomicBool = AtomicBool::new(false);
/// Counts searches, so that results of one since replaced are dropped.
static SEARCHES: AtomicU64 = AtomicU64::new(0);

/// What PengTube keeps of the video between openings.
pub struct Playing {
    pub player: Option<player::Player>,
    /// Paused because PengTube closed, to go on when it opens again.
    pub paused_by_closing: bool,
    /// The video playing: its id, link and length, to start it again elsewhere in it.
    now: Option<(String, String, Option<f64>)>,
}

pub static PLAYING: Mutex<Playing> = Mutex::new(Playing {
    player: None,
    paused_by_closing: false,
    now: None,
});

/// Sets the screen up at load: `saved` is where the switches are kept.
pub fn start(
    saved: PathBuf,
    backdrop: Art,
    pill: Option<&Art>,
    icon: &Art,
    (screen, video): (u64, u64),
) {
    let text = std::fs::read_to_string(&saved).unwrap_or_default();
    // Each time the title starts, PengTube first opens on penguins.
    let query = random_penguins("").to_string();
    let background = setting(&text, "background").is_some_and(|v| v == "on");
    let autoplay = setting(&text, "autoplay").is_none_or(|v| v != "off");
    let volume = saved_volume(&text);
    let _ = SAVED.set(saved);
    let _ = BACKDROP.set(backdrop);
    let _ = PILL.set(pill.map(fit_pill));
    let (width, height) = (ui::BUTTON.width.round() as u32, ui::BUTTON.height as u32);
    let _ = ICON.set(art::resize(icon, width, height));
    SCREEN.store(screen, Ordering::Release);
    VIDEO.store(video, Ordering::Release);
    *lock() = Some(App::new(query, background, autoplay, volume));
}

fn lock() -> std::sync::MutexGuard<'static, Option<App>> {
    APP.lock().unwrap_or_else(|e| e.into_inner())
}

/// The player's name pill, made to fit the top of the screen.
fn fit_pill(pill: &Art) -> Art {
    let (room_width, room_height) = (492.0, 52.0);
    let scale = (room_width / pill.width as f32)
        .min(room_height / pill.height as f32)
        .min(1.0);
    let width = ((pill.width as f32 * scale).round() as u32).max(1);
    let height = ((pill.height as f32 * scale).round() as u32).max(1);
    art::resize(pill, width, height)
}

/// A penguin search picked at random, other than `not`: every search comes once before any
/// comes again.
fn random_penguins(not: &str) -> &'static str {
    static DECK: Mutex<Option<Deck>> = Mutex::new(None);
    let mut deck = DECK.lock().unwrap_or_else(|e| e.into_inner());
    deck.get_or_insert_with(|| {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        Deck::new(nanos ^ (u64::from(std::process::id()) << 32))
    })
    .next(not)
}

/// The penguin searches in a shuffled order, shuffled again once all have come.
struct Deck {
    random: u64,
    left: Vec<&'static str>,
}

impl Deck {
    fn new(seed: u64) -> Deck {
        Deck {
            random: seed | 1,
            left: Vec::new(),
        }
    }

    fn next(&mut self, not: &str) -> &'static str {
        if self.left.is_empty() {
            self.left = ui::penguins();
            for i in (1..self.left.len()).rev() {
                let j = (self.random() % (i as u64 + 1)) as usize;
                self.left.swap(i, j);
            }
        }
        let last = self.left.len().saturating_sub(1);
        if last > 0 && self.left[last] == not {
            self.left.swap(last, 0);
        }
        self.left.pop().unwrap_or("penguins")
    }

    /// xorshift64
    fn random(&mut self) -> u64 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        self.random
    }
}

/// A `name = value` line's value from the saved settings.
fn setting(text: &str, name: &str) -> Option<String> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim() == name)
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// The volume step saved in `text` as a percentage: 75% unless one is saved, and no louder than
/// full.
fn saved_volume(text: &str) -> u8 {
    let percent = setting(text, "volume").and_then(|v| v.parse::<u32>().ok());
    percent.map_or(ui::FIRST_VOLUME, |p| {
        let step = (p.min(100) * u32::from(ui::LOUDEST) + 50) / 100;
        step as u8
    })
}

/// A volume step as the percentage saved.
fn volume_percent(step: u8) -> u32 {
    u32::from(step.min(ui::LOUDEST)) * 100 / u32::from(ui::LOUDEST)
}

fn save(app: &App) {
    let Some(path) = SAVED.get() else {
        return;
    };
    let on = |on: bool| if on { "on" } else { "off" };
    let text = format!(
        "background = {}\nautoplay = {}\nvolume = {}\n",
        on(app.background),
        on(app.autoplay),
        volume_percent(app.volume)
    );
    let _ = std::fs::write(path, text);
}

/// Paints the screen as it is now, if it shows.
fn redraw(session: &Host, app: &App) {
    if !SHOWN.load(Ordering::Acquire) {
        return;
    }
    // The title shows under the search box, but not over a video turned to fill the screen.
    let title = app.title.as_deref().filter(|_| !app.turned);
    crate::marquee::show(session, title);
    REDRAW.ask();
    PAINTER.get_or_init(|| {
        std::thread::Builder::new()
            .name("pengtube-painter".into())
            .spawn(paint_screen)
            .map_err(|e| {
                session.log(
                    LogLevel::Info,
                    &format!("PengTube: cannot start drawing: {e}"),
                );
            })
            .ok()
    });
}

/// Asks for the screen to be drawn again, taken by the painter once for however many came
/// meanwhile.
struct Asks {
    asked: Mutex<Ask>,
    ready: Condvar,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ask {
    None,
    Redraw,
    Stop,
}

impl Asks {
    fn ask(&self) {
        let mut asked = self.asked.lock().unwrap_or_else(|e| e.into_inner());
        if *asked == Ask::None {
            *asked = Ask::Redraw;
        }
        self.ready.notify_one();
    }

    fn stop(&self) {
        *self.asked.lock().unwrap_or_else(|e| e.into_inner()) = Ask::Stop;
        self.ready.notify_one();
    }

    /// Waits for an ask and takes it: [`Ask::Redraw`] once for all asked since the last, or
    /// [`Ask::Stop`] for good.
    fn wait(&self) -> Ask {
        let mut asked = self.asked.lock().unwrap_or_else(|e| e.into_inner());
        while *asked == Ask::None {
            asked = self.ready.wait(asked).unwrap_or_else(|e| e.into_inner());
        }
        match *asked {
            Ask::Stop => Ask::Stop,
            _ => std::mem::replace(&mut *asked, Ask::None),
        }
    }
}

static REDRAW: Asks = Asks {
    asked: Mutex::new(Ask::None),
    ready: Condvar::new(),
};
/// The thread that draws the screen, away from the title's frames, started at the first ask.
static PAINTER: OnceLock<Option<std::thread::JoinHandle<()>>> = OnceLock::new();
/// Held to paint the screen, and to put it away: nothing is painted after PengTube closed.
static PAINTING: Mutex<()> = Mutex::new(());

/// Draws the screen as asked until PengTube stops.
fn paint_screen() {
    let Some(session) = crate::session() else {
        return;
    };
    let (width, height) = ui::SCREEN;
    while REDRAW.wait() == Ask::Redraw {
        let Some(backdrop) = BACKDROP.get() else {
            continue;
        };
        let canvas = {
            let guard = lock();
            let Some(app) = guard.as_ref() else {
                continue;
            };
            if !SHOWN.load(Ordering::Acquire) {
                continue;
            }
            app.draw(backdrop, PILL.get().and_then(Option::as_ref), ICON.get())
        };
        let _painting = PAINTING.lock().unwrap_or_else(|e| e.into_inner());
        if !SHOWN.load(Ordering::Acquire) {
            continue;
        }
        session.screens().paint_when(
            SCREEN.load(Ordering::Acquire),
            0,
            (0, 0, width, height),
            &canvas.rgba,
            0,
            &home::points(),
            home::NEEDED,
        );
    }
}

/// PengTube is stopping: the painter stops too.
pub fn stop() {
    REDRAW.stop();
}

/// PengTube opened: its screen shows as it was left, the first time with a search under way, and
/// a video paused by closing goes on.
pub fn opened(session: &Host) {
    SHOWN.store(true, Ordering::Release);
    {
        let mut playing = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
        let resume = std::mem::take(&mut playing.paused_by_closing);
        if let Some(player) = &playing.player {
            player.shown.store(true, Ordering::Release);
            if resume {
                player.paused.store(false, Ordering::Release);
            }
        }
    }
    let mut guard = lock();
    let Some(app) = guard.as_mut() else {
        return;
    };
    let first = app.entries.is_empty() && app.note.is_none();
    if first {
        search(app, app.query.clone());
    }
    redraw(session, app);
}

/// PengTube closed: its screen and the video go, and the video pauses unless it plays on.
pub fn closed(session: &Host) {
    {
        // A drawing under way is not painted after this.
        let _painting = PAINTING.lock().unwrap_or_else(|e| e.into_inner());
        SHOWN.store(false, Ordering::Release);
    }
    TYPING.store(false, Ordering::Release);
    SLIDING.store(false, Ordering::Release);
    hold_keys(session);
    tick::close(session);
    let background = {
        let mut guard = lock();
        let Some(app) = guard.as_mut() else {
            return;
        };
        app.typing = None;
        app.slide = false;
        app.background
    };
    {
        let mut playing = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
        let what = if let Some(player) = &playing.player {
            player.shown.store(false, Ordering::Release);
            if player.paused.load(Ordering::Acquire) {
                "the video was paused already"
            } else if background {
                "the video plays on"
            } else {
                player.paused.store(true, Ordering::Release);
                playing.paused_by_closing = true;
                "the video pauses"
            }
        } else {
            "nothing plays"
        };
        session.log(
            LogLevel::Info,
            &format!(
                "PengTube: background play is {}; {what}",
                if background { "on" } else { "off" }
            ),
        );
    }
    let (x, y) = ui::VIDEO_AT;
    let (width, height) = ui::VIDEO;
    let video = VIDEO.load(Ordering::Acquire);
    session
        .screens()
        .paint(video, 0, (x, y, width, height), &[]);
    session
        .screens()
        .paint(SCREEN.load(Ordering::Acquire), 0, (0, 0, 1, 1), &[]);
    crate::marquee::show(session, None);
}

/// Presses of the arrows, accept and back while PengTube is open, as `nav` bits. Whether
/// PengTube closed.
pub fn pressed(session: &Host, presses: u8) -> bool {
    let mut guard = lock();
    let Some(app) = guard.as_mut() else {
        return false;
    };
    let mut close = false;
    let mut did = false;
    for bit in 0..8 {
        let press = presses & (1 << bit);
        if press != 0 {
            close |= act(app, |app| {
                let action = app.press(press);
                did |= tick::ticks(&action);
                action
            });
        }
    }
    if did {
        tick::play(session, ui::gain(app.volume));
    }
    hold_keys(session);
    redraw(session, app);
    close
}

/// Keys pressed on the keyboard, with shift held or not: typed into the search box if it took
/// typing before this poll (`typing`), otherwise space pauses. Keys PengTube takes from the title
/// as arrows and accept come through [`pressed`] too, and are not handled again here unless
/// typing.
pub fn keys(session: &Host, keys: &[u8], shift: bool, ctrl: bool, typing: bool) {
    let mut guard = lock();
    let Some(app) = guard.as_mut() else {
        return;
    };
    let mut changed = false;
    let mut did = false;
    for &vk in keys {
        let typing = typing && app.typing.is_some();
        if !typing && vk != ui::VK_SPACE && vk != ui::VK_R {
            continue;
        }
        act(app, |app| {
            let action = if ctrl && typing {
                app.chord(vk)
            } else {
                app.key(vk, shift)
            };
            // Typing makes no sound.
            did |= !typing && tick::ticks(&action);
            action
        });
        changed = true;
    }
    if did {
        tick::play(session, ui::gain(app.volume));
    }
    if changed {
        hold_keys(session);
        redraw(session, app);
    }
}

/// Reads the clipboard, away from the title's thread, and pastes it into the search box if it is
/// still taking typing. Programs that read Wayland's clipboard and X's are tried in turn; the
/// first to give text wins.
fn paste() {
    std::thread::spawn(|| {
        let Some(session) = crate::session() else {
            return;
        };
        let readers: [&[&str]; 3] = [
            &["wl-paste", "--no-newline", "--type", "text/plain"],
            &["xclip", "-selection", "clipboard", "-out"],
            &["xsel", "--clipboard", "--output"],
        ];
        let text = readers.iter().find_map(|words| clipboard(words));
        let Some(text) = text else {
            session.log(
                LogLevel::Info,
                "PengTube: cannot paste: no clipboard reader worked (wl-paste, xclip or xsel)",
            );
            return;
        };
        let mut guard = lock();
        let Some(app) = guard.as_mut() else {
            return;
        };
        if app.paste(&text) {
            redraw(session, app);
        }
    });
}

/// What the clipboard reader `words` gives, if it starts and gives any text. It runs without the
/// network, and no more than a little past the longest search is read.
fn clipboard(words: &[&str]) -> Option<String> {
    use std::io::Read;
    let (program, args) = words.split_first()?;
    let started = launch::run(program, args, false, None, 0).ok()?;
    let mut bytes = Vec::new();
    let most = (ui::LONGEST * 4 + 64) as u64;
    let _ = started.output.take(most).read_to_end(&mut bytes);
    let text = String::from_utf8_lossy(&bytes);
    let text = crate::link::clean(&text);
    (!text.is_empty()).then_some(text)
}

/// While the search box takes typing, PengTube holds the keys so other mods' hotkeys don't fire
/// as it is typed in; it lets them go after. Asked again on the next press if another mod held
/// them.
fn hold_keys(session: &Host) {
    let typing = TYPING.load(Ordering::Acquire);
    let Some(hold) = focus_change(typing, HOLDING.load(Ordering::Acquire)) else {
        return;
    };
    let held = session.input().focus(hold) && hold;
    HOLDING.store(held, Ordering::Release);
}

/// Whether to take (`Some(true)`) or let go (`Some(false)`) of the keys, typing or not, holding
/// them or not; `None` when nothing changes.
fn focus_change(typing: bool, holding: bool) -> Option<bool> {
    (typing != holding).then_some(typing)
}

/// Carries out what a press asked for. Whether PengTube closes.
fn act(app: &mut App, press: impl FnOnce(&mut App) -> Action) -> bool {
    let action = press(app);
    TYPING.store(app.typing.is_some(), Ordering::Release);
    SLIDING.store(app.sliding(), Ordering::Release);
    match action {
        Action::None | Action::Redraw => {}
        Action::Search(query) => search(app, query),
        Action::Play(index) => play(app, index),
        Action::Next(index) => {
            glyph::flash(Glyph::Next);
            play(app, index);
        }
        Action::Skip(by) => {
            glyph::flash(if by < 0 { Glyph::Back } else { Glyph::Forward });
            skip(app, f64::from(by));
        }
        Action::Pause => {
            glyph::flash(if app.paused {
                Glyph::Pause
            } else {
                Glyph::Play
            });
            let playing = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(player) = &playing.player {
                player.paused.store(app.paused, Ordering::Release);
            }
        }
        Action::Turn => {
            let playing = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(player) = &playing.player {
                player.turned.store(app.turned, Ordering::Release);
            }
        }
        Action::Background(_) | Action::Autoplay(_) => save(app),
        Action::Volume(step) => {
            let playing = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(player) = &playing.player {
                let gain = ui::gain(step);
                player.volume.store(gain.to_bits(), Ordering::Release);
            }
            drop(playing);
            save(app);
        }
        Action::Penguins => {
            app.query = random_penguins(&app.query).to_string();
            search(app, app.query.clone());
        }
        Action::Paste => paste(),
        Action::Close => return true,
    }
    if let Some(count) = app.ask_more() {
        more(app.searched.clone(), count);
    }
    false
}

/// Plays the feed's entry at `index`, stopping the one playing.
fn play(app: &mut App, index: usize) {
    let Some(entry) = app.entries.get(index) else {
        return;
    };
    let link = crate::link::watch(&entry.id);
    let (id, length) = (entry.id.clone(), entry.seconds);
    app.play(index);
    let mut playing = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
    // The old one stops before the new one starts.
    playing.player = None;
    playing.paused_by_closing = false;
    let video = player::Video {
        what: link.clone(),
        found: None,
        from: 0.0,
        length,
    };
    playing.player = Some(start_player(app, video, id.clone()));
    playing.now = Some((id, link, length));
}

/// Starts `video`, the one with `id`, as `app` has the switches.
fn start_player(app: &App, video: player::Video, id: String) -> player::Player {
    let screen = VIDEO.load(Ordering::Acquire);
    let ended = Box::new(move || finished(&id));
    player::Player::start(screen, video, app.turned, ui::gain(app.volume), ended)
}

/// Starts the video playing again `by` seconds on from where it is, or back if `by` is below 0.
/// It plays on from there, even if it was paused.
fn skip(app: &mut App, by: f64) {
    let mut playing = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
    let (Some(old), Some((id, link, length))) = (playing.player.take(), playing.now.clone()) else {
        return;
    };
    let video = player::Video {
        what: link,
        found: old.found(),
        from: skipped_to(old.position(), by, length),
        length,
    };
    drop(old);
    app.paused = false;
    playing.paused_by_closing = false;
    playing.player = Some(start_player(app, video, id));
}

/// Where a skip `by` seconds from `at` lands: not before the start, and with a second left
/// before the end of a video `length` long.
fn skipped_to(at: f64, by: f64, length: Option<f64>) -> f64 {
    let to = (at + by).max(0.0);
    match length {
        Some(length) if length > 1.0 => to.min(length - 1.0),
        _ => to,
    }
}

/// The video `id` played to its end: the next in the feed plays.
fn finished(id: &str) {
    let Some(session) = crate::session() else {
        return;
    };
    let mut guard = lock();
    let Some(app) = guard.as_mut() else {
        return;
    };
    let Some(next) = app.after(id) else {
        return;
    };
    act(app, |_| Action::Play(next));
    redraw(session, app);
}

/// Starts searching for `query`: the feed says so until the results come, then fills in their
/// thumbnails as they come.
fn search(app: &mut App, query: String) {
    let this = SEARCHES.fetch_add(1, Ordering::AcqRel) + 1;
    app.found(Vec::new());
    app.searched = query.clone();
    let target = crate::link::target(&query);
    if let crate::link::Target::Unopenable(why) = target {
        app.note = Some(why.to_string());
        return;
    }
    // A video's link plays as soon as it is found.
    let video = matches!(target, crate::link::Target::Video(_));
    app.note = Some("Searching…".to_string());
    std::thread::spawn(move || {
        let Some(session) = crate::session() else {
            return;
        };
        let current = || SEARCHES.load(Ordering::Acquire) == this;
        let found = feed::search(&query, feed::PAGE);
        let ids: Vec<String> = {
            let mut guard = lock();
            let Some(app) = guard.as_mut() else {
                return;
            };
            if !current() {
                return;
            }
            match found {
                Ok(entries) => {
                    app.found(entries);
                    if video && app.entries.len() == 1 {
                        play(app, 0);
                    }
                }
                Err(e) => {
                    session.log(LogLevel::Info, &format!("PengTube: cannot search: {e}"));
                    app.found(Vec::new());
                    app.note = Some("Cannot search right now".to_string());
                }
            }
            redraw(session, app);
            app.entries.iter().map(|e| e.id.clone()).collect()
        };
        if ids.is_empty() {
            return;
        }
        thumbnails(session, &ids, 0, current);
    });
}

/// Asks `query`'s search for its first `count` videos, puts those the feed lacks under it, and
/// fills in their thumbnails as they come. A new search meanwhile drops them.
fn more(query: String, count: usize) {
    let this = SEARCHES.load(Ordering::Acquire);
    std::thread::spawn(move || {
        let Some(session) = crate::session() else {
            return;
        };
        let current = || SEARCHES.load(Ordering::Acquire) == this;
        let found = feed::search(&query, count);
        let (start, ids): (usize, Vec<String>) = {
            let mut guard = lock();
            let Some(app) = guard.as_mut() else {
                return;
            };
            if !current() {
                return;
            }
            let added = match found {
                Ok(entries) => app.more(entries),
                Err(e) => {
                    session.log(LogLevel::Info, &format!("PengTube: cannot find more: {e}"));
                    app.no_more();
                    redraw(session, app);
                    return;
                }
            };
            redraw(session, app);
            let ids = app.entries[added.clone()]
                .iter()
                .map(|e| e.id.clone())
                .collect();
            (added.start, ids)
        };
        if !ids.is_empty() {
            thumbnails(session, &ids, start, current);
        }
    });
}

/// Fetches the thumbnails of `ids`, the feed's from `start` on, putting each in as it comes while
/// the search is `current`.
fn thumbnails(session: &Host, ids: &[String], start: usize, current: impl Fn() -> bool) {
    let shown = feed::thumbnails(ids, |index, thumb| {
        let mut guard = lock();
        let Some(app) = guard.as_mut() else {
            return;
        };
        if !current() {
            return;
        }
        if let Some(entry) = app.entries.get_mut(start + index) {
            entry.thumb = thumb;
        }
        redraw(session, app);
    });
    if let Err(e) = shown {
        session.log(LogLevel::Info, &format!("PengTube: no thumbnails: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_are_held_while_typing_and_let_go_after() {
        let cases = [
            ("typing starts", true, false, Some(true)),
            ("typing goes on", true, true, None),
            ("typing ends", false, true, Some(false)),
            ("not typing", false, false, None),
        ];
        for (name, typing, holding, want) in cases {
            assert_eq!(focus_change(typing, holding), want, "{name}");
        }
    }
    #[test]
    fn asks_to_redraw_are_taken_once_however_many_came_and_a_stop_stays() {
        let asks = Asks {
            asked: Mutex::new(Ask::None),
            ready: Condvar::new(),
        };
        for _ in 0..3 {
            asks.ask();
        }
        assert_eq!(asks.wait(), Ask::Redraw, "the asks are taken");
        assert_eq!(*asks.asked.lock().unwrap(), Ask::None, "all at once");
        asks.ask();
        asks.stop();
        asks.ask();
        assert_eq!(asks.wait(), Ask::Stop, "a stop comes before a redraw");
        assert_eq!(asks.wait(), Ask::Stop, "and stays");
    }

    #[test]
    fn a_skip_lands_inside_the_video() {
        let cases = [
            ("forward", 30.0, 10.0, Some(300.0), 40.0),
            ("back", 30.0, -10.0, Some(300.0), 20.0),
            ("not before the start", 4.0, -10.0, Some(300.0), 0.0),
            ("a second before the end", 295.0, 10.0, Some(300.0), 299.0),
            ("no length known", 295.0, 10.0, None, 305.0),
        ];
        for (name, at, by, length, want) in cases {
            assert_eq!(skipped_to(at, by, length), want, "{name}");
        }
    }

    #[test]
    fn the_penguin_button_shows_every_search_once_before_any_again() {
        let mut deck = Deck::new(7);
        let penguins = ui::penguins();
        let mut last = penguins[3];
        for round in 0..4 {
            let mut seen = std::collections::HashSet::new();
            for _ in 0..penguins.len() {
                let next = deck.next(last);
                assert_ne!(next, last, "round {round}: the search already shown");
                assert!(seen.insert(next), "round {round}: {next} came twice");
                last = next;
            }
        }
    }

    #[test]
    fn the_saved_volume_is_read_back_at_75_percent_unless_one_is_saved() {
        let cases = [
            ("a percentage", "volume = 30\n", 6),
            ("none saved", "background = on\n", ui::FIRST_VOLUME),
            ("past full", "volume = 400\n", ui::LOUDEST),
            ("not a percentage", "volume = loud\n", ui::FIRST_VOLUME),
            ("between steps", "volume = 33\n", 7),
        ];
        for (name, text, want) in cases {
            assert_eq!(saved_volume(text), want, "{name}");
        }
        for step in 0..=ui::LOUDEST {
            let text = format!("volume = {}\n", volume_percent(step));
            assert_eq!(
                saved_volume(&text),
                step,
                "step {step} is read back as saved"
            );
        }
        assert_eq!(volume_percent(ui::FIRST_VOLUME), 75);
    }

    #[test]
    fn saved_settings_are_read_back() {
        let text = "background = on\nvolume = 3\n";
        let cases = [
            ("background", Some("on")),
            ("volume", Some("3")),
            ("missing", None),
        ];
        for (name, want) in cases {
            assert_eq!(setting(text, name).as_deref(), want, "{name}");
        }
        assert_eq!(
            setting("background =\n", "background"),
            None,
            "empty is none"
        );
    }

    #[test]
    fn the_pill_shrinks_to_fit_the_top_and_keeps_its_shape() {
        let cases = [
            ("wide", (300, 40), (300, 40)),
            ("tall", (200, 104), (100, 52)),
            ("too wide", (984, 52), (492, 26)),
        ];
        for (name, (width, height), want) in cases {
            let pill = draw_blank(width, height);
            let fitted = fit_pill(&pill);
            assert_eq!((fitted.width, fitted.height), want, "{name}");
        }
    }

    fn draw_blank(width: u32, height: u32) -> Art {
        crate::draw::canvas(width, height, [200, 0, 0, 255])
    }
}
