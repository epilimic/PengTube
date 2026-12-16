//! PengTube: a YouTube app for the title's in-game phone, as a PengVIn mod.
//!
//! The library exports `pengvin_mod_v2` and nothing else. It hands PengVIn its icon for the
//! phone's home screen, to lay in the first free spot on frames that show that screen, and makes
//! the icon the last stop of the title's icon carousel. Opening it and the player come in later
//! steps.

mod app;
mod art;
mod draw;
mod feed;
mod home;
mod launch;
mod nav;
mod player;
mod steer;
mod ui;

use std::ffi::{CStr, c_char};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use pengvin_mod::Install;
use pengvin_mod::session::{Init, Listeners, Pad, ScreenPaint, ScreenWatcher, Session};

/// The oldest mod interface PengTube runs on: 2.7, the first with `Screens`.
const MINOR: u16 = 7;

/// The watcher that reads the phone's screen and paints PengTube's icon, and the one that hides
/// the title's ring while PengTube's icon is selected; 0 before they are registered.
static WATCHER: AtomicU64 = AtomicU64::new(0);
static COVER: AtomicU64 = AtomicU64::new(0);
/// The watcher that shows the player's name pill while PengTube's icon is selected.
static PILL: AtomicU64 = AtomicU64::new(0);
/// PengTube's icon, plain and with the selection ring, and the player's name pill if there is one.
static ART: OnceLock<(art::Art, art::Art, Option<art::Art>)> = OnceLock::new();

/// What PengTube knows of the phone: the selection, and from the latest read whether the home
/// screen shows, the title's selection on it, and the read itself.
struct Phone {
    nav: nav::Nav,
    home: bool,
    title: Option<(u8, u8)>,
    read: Vec<u8>,
    /// Whether the ringed icon is painted, and the title's icon whose ring is covered.
    painted: bool,
    covered: Option<(u8, u8)>,
    /// Presses PengTube is making for the player to move the title's selection.
    steer: Option<steer::Steer>,
    /// Whether PengTube's screen shows.
    open: bool,
    /// When the phone's screen was last read: it stops being drawn when the phone is put away.
    seen: Option<std::time::Instant>,
}

/// How long the phone's screen can go unread before PengTube takes it as put away.
const UNSEEN: std::time::Duration = std::time::Duration::from_millis(250);

/// The home screen went: the selection is the title's again, PengTube closes, and it stops moving
/// the title's selection.
fn left_home(phone: &mut Phone) {
    phone.home = false;
    phone.nav.leave();
    phone.steer = None;
    PAD_PRESSED.store(0, Ordering::Release);
    STEERING.store(0, Ordering::Release);
}

static PHONE: Mutex<Phone> = Mutex::new(Phone {
    nav: nav::Nav::new(),
    home: false,
    title: None,
    read: Vec::new(),
    painted: false,
    covered: None,
    steer: None,
    open: false,
    seen: None,
});

/// The pad buttons PengTube is pressing for the player, and whether it is steering at all: while
/// it is, the pad's left and right are its own presses, not the player's.
static PAD_PRESSED: AtomicU32 = AtomicU32::new(0);
static STEERING: AtomicU8 = AtomicU8::new(0);

/// The keyboard's presses hidden from the title, as `nav` bits.
static KEYS_HIDDEN: AtomicU8 = AtomicU8::new(0);
const LAST: (u8, u8) = (home::ROWS - 1, home::COLUMNS - 1);
/// The session table, kept for callbacks that run after initialization.
struct Shared(Session);

// SAFETY: PengVIn keeps every table and context in the session alive and thread-safe for the
// process; the raw `data_dir` pointer is a nul-terminated path that is never written.
unsafe impl Send for Shared {}
// SAFETY: as above.
unsafe impl Sync for Shared {}

static SESSION: OnceLock<Shared> = OnceLock::new();

/// The session table, for threads of PengTube's own.
fn session() -> Option<&'static Session> {
    SESSION.get().map(|Shared(session)| session)
}

const _: Init = pengvin_mod_v2;

/// # Safety
/// PengVIn's call: a session table and listeners valid for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pengvin_mod_v2(
    session: &Session,
    ini: *const c_char,
    _install: &mut Install,
    listeners: &mut Listeners,
) -> bool {
    if session.major != 2 || session.minor < MINOR {
        session.host.log(&format!(
            "PengTube: needs mod interface 2.{MINOR} or newer, this PengVIn has {}.{}",
            session.major, session.minor
        ));
        return false;
    }
    let _ = SESSION.set(Shared(*session));
    // Before the title opens the GPU, or programs started later hang.
    if let Err(e) = launch::start() {
        session
            .host
            .log(&format!("PengTube: cannot play videos: {e}"));
    }
    // SAFETY: PengVIn passes a nul-terminated path, or null.
    let ini = (!ini.is_null()).then(|| unsafe { CStr::from_ptr(ini) });
    let ini = ini.map(|p| PathBuf::from(p.to_string_lossy().as_ref()));
    let beside = |suffix: &str| {
        ini.as_ref().map(|ini| {
            let stem = ini.file_stem().unwrap_or_default().to_string_lossy();
            ini.with_file_name(format!("{stem}{suffix}.png"))
        })
    };
    let icon_art = load_art(session, beside(""), "icon").map_or_else(art::built_in, |icon| {
        art::resize(&icon, art::SIZE.0, art::SIZE.1)
    });
    let ring_art = load_art(session, beside("-ring"), "ring").unwrap_or_else(home::ring);
    let pill_art = load_art(session, beside("-pill"), "name pill");
    let app_art = load_art(session, beside("-app"), "app screen").unwrap_or_else(|| {
        let (width, height) = home::SCREEN;
        art::Art {
            width,
            height,
            rgba: [15, 15, 15, 255].repeat((width * height) as usize),
        }
    });
    let (width, height) = home::SCREEN;
    let (read_x, read_y, read_width, read_height) = home::READ;
    let watcher = |read: bool| ScreenWatcher {
        size: size_of::<ScreenWatcher>() as u32,
        width,
        height,
        read_x,
        read_y,
        read_width: if read { read_width } else { 0 },
        read_height,
        read_every_ms: 33,
        on_read: read.then_some(on_read as _),
    };
    let handles = (
        session.screens.watch(&watcher(true), 0),
        session.screens.watch(&watcher(false), 0),
        session.screens.watch(&watcher(false), 0),
        session.screens.watch(&watcher(false), 0),
        session.screens.watch(&watcher(false), 0),
    );
    let (Some(icon), Some(cover), Some(pill), Some(app), Some(video)) = handles else {
        session
            .host
            .log("PengTube: PengVIn refused to show the phone's screen");
        return true;
    };
    WATCHER.store(icon, Ordering::Release);
    COVER.store(cover, Ordering::Release);
    PILL.store(pill, Ordering::Release);
    let saved = ini.as_ref().map_or_else(
        || std::env::temp_dir().join("pengtube-state.txt"),
        |ini| {
            let stem = ini.file_stem().unwrap_or_default().to_string_lossy();
            ini.with_file_name(format!("{stem}-state.txt"))
        },
    );
    app::start(saved, app_art, pill_art.as_ref(), &icon_art, (app, video));
    let ringed = art::over(&icon_art, &ring_art);
    let _ = ART.set((icon_art, ringed, pill_art));
    if !paint_icon(session, false) {
        session
            .host
            .log("PengTube: PengVIn refused the icon for the phone's home screen");
    }
    listeners.input.pad = Some(on_pad);
    listeners.gamepad_mut = Some(on_gamepad);
    listeners.tick = Some(on_tick);
    listeners.input.keys = Some(on_keys);
    listeners.input.captures = Some(captures);
    listeners.shutdown = Some(shutdown);
    session
        .host
        .log(concat!("PengTube ", env!("CARGO_PKG_VERSION"), ": loaded"));
    true
}

/// A picture the player put beside the mod, such as `<mod>.png` for the icon; `None` when there
/// is none or it cannot be read, and the built-in one is used.
fn load_art(session: &Session, path: Option<PathBuf>, what: &str) -> Option<art::Art> {
    let path = path.filter(|p| p.exists())?;
    match art::load(&path) {
        Ok(art) => {
            session
                .host
                .log(&format!("PengTube: the {what} is {}", path.display()));
            Some(art)
        }
        Err(e) => {
            session.host.log(&format!(
                "PengTube: {} is not a picture PengTube can read ({e}), using the built-in {what}",
                path.display()
            ));
            None
        }
    }
}

/// Paints PengTube's icon, with the ring and the player's name pill when `selected`, on frames
/// that show the home screen.
fn paint_icon(session: &Session, selected: bool) -> bool {
    let Some((plain, ringed, pill)) = ART.get() else {
        return false;
    };
    if let Some(pill) = pill {
        let handle = PILL.load(Ordering::Acquire);
        let rect = home::pill_rect(pill.width, pill.height);
        let rgba: &[u8] = if selected { &pill.rgba } else { &[] };
        let when = home::points();
        let shown = session.screens.paint_when(
            handle,
            0,
            rect,
            rgba,
            ScreenPaint::BLEND,
            &when,
            home::NEEDED,
        );
        if selected && !shown {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                session
                    .host
                    .log("PengTube: the name pill does not fit on the phone's screen")
            });
        }
    }
    let art = if selected { ringed } else { plain };
    session.screens.paint_when(
        WATCHER.load(Ordering::Acquire),
        0,
        home::icon_rect(art.width, art.height),
        &art.rgba,
        ScreenPaint::BLEND,
        &home::points(),
        home::NEEDED,
    )
}

/// Paints what the selection calls for, if it changed: the ring on PengTube's icon and the
/// title's ring hidden while PengTube's icon is selected, or neither.
fn show(session: &Session, phone: &mut Phone) {
    let selected = phone.nav.ours && phone.home;
    if selected != phone.painted {
        phone.painted = selected;
        paint_icon(session, selected);
    }
    // The cover stays while PengTube moves the title's selection behind it.
    let want = phone
        .title
        .filter(|_| phone.home && (selected || phone.steer.is_some()));
    if want == phone.covered {
        return;
    }
    phone.covered = want;
    let cover = COVER.load(Ordering::Acquire);
    match want {
        Some(spot) => {
            let (rect, rgba) = home::cover(&phone.read, spot);
            session.screens.paint_when(
                cover,
                0,
                rect,
                &rgba,
                ScreenPaint::BLEND,
                &home::points(),
                home::NEEDED,
            );
        }
        None => {
            session.screens.paint(cover, 0, (0, 0, 1, 1), &[]);
        }
    }
}

/// Opens or closes PengTube's screen to match the selection: it shows while PengTube is open on
/// the home screen.
fn open_or_close(session: &Session, phone: &mut Phone) {
    let open = phone.nav.open && phone.home;
    if open == phone.open {
        return;
    }
    phone.open = open;
    if open {
        session.host.log("PengTube: opened");
        app::opened(session);
    } else {
        session.host.log("PengTube: closed");
        app::closed(session);
    }
}

/// A read of the phone's screen: whether it shows the home screen, and where the title's
/// selection is.
unsafe extern "C" fn on_read(_user: usize, _screen: u64, rgba: *const u8, len: usize) {
    let Some(Shared(session)) = SESSION.get() else {
        return;
    };
    // SAFETY: PengVIn lends the read's pixels for this call.
    let read = unsafe { std::slice::from_raw_parts(rgba, len) };
    let mut phone = PHONE.lock().unwrap_or_else(|e| e.into_inner());
    phone.home = home::is_home(read);
    phone.seen = Some(std::time::Instant::now());
    if !phone.home {
        left_home(&mut phone);
    } else {
        // A press can select PengTube's icon before a read shows where the title's selection
        // went, so reads go on correcting it; while PengTube's icon is selected or the selection
        // moves behind the cover, a read that shows no ring keeps the last one seen.
        let title = home::selected(read);
        let hidden = phone.painted || phone.steer.is_some();
        if title != phone.title && (title.is_some() || !hidden) {
            note_selection(session, title, read);
            phone.title = title;
            phone.read.clear();
            phone.read.extend_from_slice(read);
        }
    }
    show(session, &mut phone);
    open_or_close(session, &mut phone);
}

/// Logs where the title's selection is seen each time that changes, 200 lines at most, with how
/// many rays around each icon cross its ring: what finding it rests on, while that is being tuned.
fn note_selection(session: &Session, title: Option<(u8, u8)>, read: &[u8]) {
    static LINES: AtomicU64 = AtomicU64::new(0);
    if LINES.fetch_add(1, Ordering::Relaxed) >= 200 {
        return;
    }
    let hits = home::ring_hits(read);
    session.host.log(&format!(
        "PengTube: the title's selection is {title:?}; ring hits by row {hits:?}"
    ));
}

/// One poll of `source`: the presses to hide from the title.
fn poll(source: usize, down: u8) -> u8 {
    let Some(Shared(session)) = SESSION.get() else {
        return 0;
    };
    let mut phone = PHONE.lock().unwrap_or_else(|e| e.into_inner());
    let (title, home) = (phone.title, phone.home);
    let (hidden, moved) = phone.nav.poll(source, down, title, LAST, home);
    match moved {
        nav::Moved::Opened => open_or_close(session, &mut phone),
        nav::Moved::Pressed(presses) => {
            if app::pressed(session, presses) {
                phone.nav.open = false;
                open_or_close(session, &mut phone);
            }
        }
        // Up from PengTube's icon lands on the last row's first icon, so the title's selection
        // goes there behind the cover as soon as PengTube's icon is selected.
        nav::Moved::In => steer_to(&mut phone, source, 0),
        nav::Moved::Out(0) => left_home(&mut phone),
        // Should the title's selection have moved off the first icon all the same, it goes back
        // behind the cover before the cover lifts.
        nav::Moved::Out(_) if phone.steer.is_none() => steer_to(&mut phone, source, 0),
        _ => {}
    }
    show(session, &mut phone);
    hidden
}

/// Starts moving the title's selection along its last row to `column`.
fn steer_to(phone: &mut Phone, source: usize, column: u8) {
    let from = phone
        .title
        .filter(|&(row, _)| row == LAST.0)
        .map(|(_, column)| column);
    if let Some(from) = from {
        phone.steer = steer::Steer::toward(source, from, column);
        STEERING.store(u8::from(phone.steer.is_some()), Ordering::Release);
    }
}

/// The pad's buttons as `nav` presses, and back.
const PAD_BUTTONS: [(u32, u8); 6] = [
    (0x40, nav::UP),
    (0x80, nav::DOWN),
    (0x100, nav::LEFT),
    (0x200, nav::RIGHT),
    (0x4, nav::ACCEPT),
    (0x8, nav::BACK),
];
/// The keyboard's keys: the arrows, Enter, and Backspace or Esc for back.
const KEYS: [(u8, u8); 7] = [
    (0x26, nav::UP),
    (0x28, nav::DOWN),
    (0x25, nav::LEFT),
    (0x27, nav::RIGHT),
    (0x0d, nav::ACCEPT),
    (0x08, nav::BACK),
    (0x1b, nav::BACK),
];

/// The pad's left and right, which are PengTube's own presses while it steers.
const PAD_SIDEWAYS: u32 = 0x100 | 0x200;

/// A title frame: the next of the presses PengTube makes for the player, if it is making any.
extern "C" fn on_tick(_frame: u32, _elapsed: f64, _player: bool) {
    let Some(Shared(session)) = SESSION.get() else {
        return;
    };
    let mut phone = PHONE.lock().unwrap_or_else(|e| e.into_inner());
    let unseen = phone.seen.is_none_or(|seen| seen.elapsed() > UNSEEN);
    if phone.home && unseen {
        session
            .host
            .log("PengTube: the phone's screen is no longer drawn");
        left_home(&mut phone);
        show(session, &mut phone);
        open_or_close(session, &mut phone);
    }
    let column = phone
        .title
        .filter(|&(row, _)| row == LAST.0)
        .map(|(_, column)| column);
    let Some(steer) = phone.steer.as_mut() else {
        return;
    };
    let source = steer.source;
    let (press, down) = match steer.frame(column) {
        steer::Act::Press(press) => (press, true),
        steer::Act::Release(press) => (press, false),
        steer::Act::Wait => return,
        steer::Act::Done => {
            phone.steer = None;
            PAD_PRESSED.store(0, Ordering::Release);
            STEERING.store(0, Ordering::Release);
            show(session, &mut phone);
            return;
        }
    };
    if source == nav::PAD {
        let bits = PAD_BUTTONS
            .iter()
            .filter(|&&(_, p)| p == press && down)
            .fold(0, |all, (bit, _)| all | bit);
        PAD_PRESSED.store(bits, Ordering::Release);
    } else if let Some(&(vk, _)) = KEYS.iter().find(|&&(_, p)| p == press) {
        let input = session.input_v25;
        (input.inject_key)(input.ctx, vk, down);
    }
}

/// Adds PengTube's presses to a connected pad. While PengTube moves the title's selection the
/// player's own left and right are taken out, or a press made in the meantime would move it on.
extern "C" fn on_gamepad(_slot: u32, connected: bool, pad: &mut Pad) -> u32 {
    if connected {
        if STEERING.load(Ordering::Acquire) != 0 {
            pad.buttons &= !PAD_SIDEWAYS;
        }
        pad.buttons |= PAD_PRESSED.load(Ordering::Acquire);
    }
    0
}

extern "C" fn on_pad(buttons: u32, _left: f32, _right: f32) -> u32 {
    let buttons = if STEERING.load(Ordering::Acquire) != 0 {
        buttons & !PAD_SIDEWAYS
    } else {
        buttons
    };
    let down = PAD_BUTTONS
        .iter()
        .filter(|(bit, _)| buttons & bit != 0)
        .fold(0, |all, (_, press)| all | press);
    let hidden = poll(nav::PAD, down);
    PAD_BUTTONS
        .iter()
        .filter(|(_, press)| hidden & press != 0)
        .fold(0, |all, (bit, _)| all | bit)
}

unsafe extern "C" fn on_keys(held: *const u8, len: usize) {
    let held = if held.is_null() {
        &[][..]
    } else {
        // SAFETY: PengVIn lends the held keys for this call.
        unsafe { std::slice::from_raw_parts(held, len) }
    };
    let down = KEYS
        .iter()
        .filter(|(vk, _)| held.contains(vk))
        .fold(0, |all, (_, press)| all | press);
    // Typing goes on from before this poll: enter that starts it does not also end it.
    let typing = app::TYPING.load(Ordering::Acquire);
    KEYS_HIDDEN.store(poll(nav::KEYBOARD, down), Ordering::Release);
    static HELD: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let mut before = HELD.lock().unwrap_or_else(|e| e.into_inner());
    let pressed: Vec<u8> = held
        .iter()
        .copied()
        .filter(|vk| !before.contains(vk))
        .collect();
    before.clear();
    before.extend_from_slice(held);
    drop(before);
    static REPEAT: Mutex<Option<ui::Repeat>> = Mutex::new(None);
    let again = REPEAT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(ui::Repeat::default)
        .poll(&pressed, held, std::time::Instant::now());
    let mut pressed = pressed;
    if let Some(vk) = again.filter(|_| typing) {
        pressed.push(vk);
    }
    if pressed.is_empty() || !app::SHOWN.load(Ordering::Acquire) {
        return;
    }
    let shift = held.iter().any(|vk| matches!(vk, 0x10 | 0xa0 | 0xa1));
    let Some(Shared(session)) = SESSION.get() else {
        return;
    };
    app::keys(session, &pressed, shift, typing);
}

extern "C" fn captures(vk: u8) -> bool {
    // While the search box takes typing every key is PengTube's, and space and R while it is open.
    if app::TYPING.load(Ordering::Acquire)
        || (matches!(vk, ui::VK_SPACE | ui::VK_R) && app::SHOWN.load(Ordering::Acquire))
    {
        return true;
    }
    let hidden = KEYS_HIDDEN.load(Ordering::Acquire);
    KEYS.iter()
        .any(|&(key, press)| key == vk && hidden & press != 0)
}

extern "C" fn shutdown() {
    if let Some(Shared(session)) = SESSION.get() {
        session.host.log("PengTube: stopped");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn while_steering_the_pad_s_sideways_are_pengtube_s_alone() {
        let (a, left, right) = (0x4, 0x100, 0x200);
        let cases = [
            (
                "the player's right is taken out",
                true,
                left,
                right | a,
                left | a,
            ),
            ("the player's left gives way to ours", true, 0, left, 0),
            ("not steering, the player's own", false, 0, right, right),
        ];
        for (name, steering, ours, theirs, want) in cases {
            STEERING.store(u8::from(steering), Ordering::Release);
            PAD_PRESSED.store(ours, Ordering::Release);
            let mut pad = Pad {
                buttons: theirs,
                ..Pad::default()
            };
            on_gamepad(0, true, &mut pad);
            assert_eq!(pad.buttons, want, "{name}");
        }
        STEERING.store(0, Ordering::Release);
        PAD_PRESSED.store(0, Ordering::Release);
    }
}
