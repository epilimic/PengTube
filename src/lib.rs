//! PengTube: a YouTube app for the title's in-game phone, as a PengVIn mod.
//!
//! The library exports `pengvin_mod_entry` and nothing else. It hands PengVIn its icon for the
//! phone's home screen, to lay in the first free spot on frames that show that screen, and makes
//! the icon the last stop of the title's icon carousel. Opening it and the player come in later
//! steps.

mod app;
mod art;
mod draw;
mod feed;
mod home;
mod launch;
mod marquee;
mod nav;
mod player;
mod steer;
mod ui;

use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use pengvin_mod::input::Pad;
use pengvin_mod::screens::{ScreenPaint, ScreenWatcher};
use pengvin_mod::{EntryFn, Host, HostApi, LogLevel, ModCallbacks};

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
    /// Up or down held on the pad and on the keyboard.
    holds: [nav::Hold; 2],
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
    holds: [nav::Hold::new(); 2],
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
/// PengVIn's host table, kept for callbacks and PengTube's own threads.
static SESSION: OnceLock<Host> = OnceLock::new();

/// The host table, for threads of PengTube's own.
fn session() -> Option<&'static Host> {
    SESSION.get()
}

const _: EntryFn = pengvin_mod_entry;

/// # Safety
/// PengVIn's call: a host table that lives until after `shutdown`, and callbacks to fill.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pengvin_mod_entry(
    host: *const HostApi,
    callbacks: *mut ModCallbacks,
) -> bool {
    // SAFETY: PengVIn's table; a host older than the screens and programs tables is refused.
    let Some(session) = (unsafe { Host::from_raw(host) }) else {
        return false;
    };
    if callbacks.is_null() {
        return false;
    }
    let session = SESSION.get_or_init(|| session);
    let library = library().unwrap_or_else(|| Path::new(session.mod_dir()).join(session.mod_id()));
    let beside = |suffix: &str| {
        let stem = library.file_stem().unwrap_or_default().to_string_lossy();
        Some(library.with_file_name(format!("{stem}{suffix}.png")))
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
        session.screens().watch(&watcher(true), 0),
        session.screens().watch(&watcher(false), 0),
        session.screens().watch(&watcher(false), 0),
        session.screens().watch(&watcher(false), 0),
        session.screens().watch(&watcher(false), 0),
        session.screens().watch(&watcher(false), 0),
    );
    let (Some(icon), Some(cover), Some(pill), Some(app), Some(video), Some(title)) = handles else {
        session.log(
            LogLevel::Info,
            "PengTube: PengVIn refused to show the phone's screen",
        );
        return true;
    };
    WATCHER.store(icon, Ordering::Release);
    COVER.store(cover, Ordering::Release);
    PILL.store(pill, Ordering::Release);
    marquee::HANDLE.store(title, Ordering::Release);
    let saved = Path::new(session.data_dir()).join("state.txt");
    app::start(saved, app_art, pill_art.as_ref(), &icon_art, (app, video));
    let ringed = art::over(&icon_art, &ring_art);
    let _ = ART.set((icon_art, ringed, pill_art));
    if !paint_icon(session, false) {
        session.log(
            LogLevel::Info,
            "PengTube: PengVIn refused the icon for the phone's home screen",
        );
    }
    // SAFETY: PengVIn hands a zeroed table to fill, for this call.
    let callbacks = unsafe { &mut *callbacks };
    callbacks.tick = Some(on_tick);
    callbacks.on_key = Some(on_key);
    callbacks.on_gamepad = Some(on_pad_state);
    callbacks.shutdown = Some(shutdown);
    session.log(
        LogLevel::Info,
        concat!("PengTube ", env!("CARGO_PKG_VERSION"), ": loaded"),
    );
    true
}

/// The file PengTube was loaded from, which the player's pictures sit beside and are named after.
fn library() -> Option<PathBuf> {
    #[repr(C)]
    struct Found {
        file: *const std::ffi::c_char,
        base: *mut std::ffi::c_void,
        symbol: *const std::ffi::c_char,
        address: *mut std::ffi::c_void,
    }
    unsafe extern "C" {
        fn dladdr(address: *const std::ffi::c_void, found: *mut Found) -> std::ffi::c_int;
    }
    let mut found = Found {
        file: std::ptr::null(),
        base: std::ptr::null_mut(),
        symbol: std::ptr::null(),
        address: std::ptr::null_mut(),
    };
    // SAFETY: an address in this library and a table for the answer.
    let known = unsafe { dladdr(library as *const std::ffi::c_void, &mut found) } != 0;
    if !known || found.file.is_null() {
        return None;
    }
    // SAFETY: the loader's name for the file, nul-terminated.
    let file = unsafe { std::ffi::CStr::from_ptr(found.file) };
    // As the loader named it: a link stays where the player put it.
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(file.to_bytes())))
}

/// A picture the player put beside the mod, such as `<mod>.png` for the icon; `None` when there
/// is none or it cannot be read, and the built-in one is used.
fn load_art(session: &Host, path: Option<PathBuf>, what: &str) -> Option<art::Art> {
    let path = path.filter(|p| p.exists())?;
    match art::load(&path) {
        Ok(art) => {
            session.log(
                LogLevel::Info,
                &format!("PengTube: the {what} is {}", path.display()),
            );
            Some(art)
        }
        Err(e) => {
            session.log(LogLevel::Info, &format!(
                "PengTube: {} is not a picture PengTube can read ({e}), using the built-in {what}",
                path.display()
            ));
            None
        }
    }
}

/// Paints PengTube's icon, with the ring and the player's name pill when `selected`, on frames
/// that show the home screen.
fn paint_icon(session: &Host, selected: bool) -> bool {
    let Some((plain, ringed, pill)) = ART.get() else {
        return false;
    };
    if let Some(pill) = pill {
        let handle = PILL.load(Ordering::Acquire);
        let rect = home::pill_rect(pill.width, pill.height);
        let rgba: &[u8] = if selected { &pill.rgba } else { &[] };
        let when = home::points();
        let shown = session.screens().paint_when(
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
                session.log(
                    LogLevel::Info,
                    "PengTube: the name pill does not fit on the phone's screen",
                )
            });
        }
    }
    let art = if selected { ringed } else { plain };
    session.screens().paint_when(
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
fn show(session: &Host, phone: &mut Phone) {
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
            session.screens().paint_when(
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
            session.screens().paint(cover, 0, (0, 0, 1, 1), &[]);
        }
    }
}

/// Opens or closes PengTube's screen to match the selection: it shows while PengTube is open on
/// the home screen.
fn open_or_close(session: &Host, phone: &mut Phone) {
    let open = phone.nav.open && phone.home;
    if open == phone.open {
        return;
    }
    phone.open = open;
    if open {
        session.log(LogLevel::Info, "PengTube: opened");
        app::opened(session);
    } else {
        session.log(LogLevel::Info, "PengTube: closed");
        app::closed(session);
    }
}

/// A read of the phone's screen: whether it shows the home screen, and where the title's
/// selection is.
unsafe extern "C" fn on_read(_user: usize, _screen: u64, rgba: *const u8, len: usize) {
    let Some(session) = SESSION.get() else {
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
fn note_selection(session: &Host, title: Option<(u8, u8)>, read: &[u8]) {
    static LINES: AtomicU64 = AtomicU64::new(0);
    if LINES.fetch_add(1, Ordering::Relaxed) >= 200 {
        return;
    }
    let hits = home::ring_hits(read);
    session.log(
        LogLevel::Info,
        &format!("PengTube: the title's selection is {title:?}; ring hits by row {hits:?}"),
    );
}

/// One poll of `source`: the presses to hide from the title.
fn poll(source: usize, down: u8) -> u8 {
    let Some(session) = SESSION.get() else {
        return 0;
    };
    let mut phone = PHONE.lock().unwrap_or_else(|e| e.into_inner());
    let (title, home) = (phone.title, phone.home);
    let (hidden, moved) = phone.nav.poll(source, down, title, LAST, home);
    let open = phone.nav.open;
    let hold = &mut phone.holds[source];
    let again = if open {
        let sideways = app::SLIDING.load(Ordering::Acquire);
        hold.poll(down, std::time::Instant::now(), sideways)
    } else {
        *hold = nav::Hold::new();
        0
    };
    let moved = match moved {
        nav::Moved::Pressed(presses) => nav::Moved::Pressed(presses | again),
        nav::Moved::No if again != 0 => nav::Moved::Pressed(again),
        moved => moved,
    };
    match moved {
        nav::Moved::Opened => open_or_close(session, &mut phone),
        nav::Moved::Pressed(presses) => {
            // The keyboard's Enter, Esc and Backspace edit the search box themselves.
            let presses = if source == nav::KEYBOARD && app::TYPING.load(Ordering::Acquire) {
                presses & !(nav::ACCEPT | nav::BACK)
            } else {
                presses
            };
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
const PAD_BUTTONS: [(u32, u8); 8] = [
    (0x40, nav::UP),
    (0x80, nav::DOWN),
    (0x100, nav::LEFT),
    (0x200, nav::RIGHT),
    (0x4, nav::ACCEPT),
    (0x8, nav::BACK),
    (0x10, nav::PAUSE),
    (0x20, nav::TURN),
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
unsafe extern "C" fn on_tick(_user: usize, _frame: u32, _elapsed: f64, _player: bool) {
    let Some(session) = SESSION.get() else {
        return;
    };
    // Held keys are polled every frame too, so a held key repeats.
    on_keys(&held());
    marquee::tick(session, std::time::Instant::now());
    let mut phone = PHONE.lock().unwrap_or_else(|e| e.into_inner());
    let unseen = phone.seen.is_none_or(|seen| seen.elapsed() > UNSEEN);
    if phone.home && unseen {
        session.log(
            LogLevel::Info,
            "PengTube: the phone's screen is no longer drawn",
        );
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
        session.input_ext().inject_key(vk, down);
    }
}

/// A pad's state: PengTube's presses added, and the presses it keeps from the title.
unsafe extern "C" fn on_pad_state(_user: usize, slot: u32, connected: bool, pad: *mut Pad) -> u32 {
    // SAFETY: PengVIn lends the pad for this call.
    let Some(pad) = (unsafe { pad.as_mut() }) else {
        return 0;
    };
    let mut kept = on_gamepad(slot, connected, pad);
    if connected && slot == 0 {
        kept |= on_pad(pad.buttons);
    }
    kept
}

/// Adds PengTube's presses to a connected pad. While PengTube moves the title's selection the
/// player's own left and right are taken out, or a press made in the meantime would move it on.
fn on_gamepad(_slot: u32, connected: bool, pad: &mut Pad) -> u32 {
    if connected {
        if STEERING.load(Ordering::Acquire) != 0 {
            pad.buttons &= !PAD_SIDEWAYS;
        }
        pad.buttons |= PAD_PRESSED.load(Ordering::Acquire);
    }
    0
}

fn on_pad(buttons: u32) -> u32 {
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

/// The keys held down, as key events left them.
static DOWN: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn held() -> Vec<u8> {
    DOWN.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// A key goes down or up: the keys held are polled, and whether the title is kept from it.
unsafe extern "C" fn on_key(_user: usize, vk: u8, down: bool, _repeats: u16, _mods: u8) -> bool {
    // The pad's own keys come only to mods that ask for them.
    if (0xC3..=0xD2).contains(&vk) {
        return false;
    }
    {
        let mut held = DOWN.lock().unwrap_or_else(|e| e.into_inner());
        held.retain(|&k| k != vk);
        if down {
            held.push(vk);
        }
    }
    on_keys(&held());
    captures(vk)
}

fn on_keys(held: &[u8]) {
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
    let Some(session) = SESSION.get() else {
        return;
    };
    app::keys(session, &pressed, shift, typing);
}

fn captures(vk: u8) -> bool {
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

unsafe extern "C" fn shutdown(_user: usize) {
    if let Some(session) = SESSION.get() {
        session.log(LogLevel::Info, "PengTube: stopped");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pengtube_knows_the_file_it_was_loaded_from() {
        let this = std::fs::canonicalize(std::env::current_exe().unwrap()).unwrap();
        let found = library().and_then(|found| std::fs::canonicalize(found).ok());
        assert_eq!(found, Some(this));
    }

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
