//! PengTube: a YouTube app for the title's in-game phone, as a PengVIn mod.
//!
//! The library exports `pengvin_mod_v2` and nothing else. It watches the phone's screen and, on
//! its home screen, draws PengTube's icon in the first free spot. Opening it and the player come
//! in later steps.

mod art;
mod home;

use std::ffi::{CStr, c_char};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use pengvin_mod::Install;
use pengvin_mod::session::{Init, Listeners, ScreenWatcher, Session};

/// The oldest mod interface PengTube runs on: 2.7, the first with `Screens`.
const MINOR: u16 = 7;

/// The phone screen watcher's handle, 0 before it is registered.
static WATCHER: AtomicU64 = AtomicU64::new(0);
/// What PengTube has painted: the screen its icon is on (0 for none), a number for what lay under
/// it then, and how many reads in a row have not shown the home screen since.
struct Painted {
    screen: u64,
    under: u64,
    misses: u32,
}
static PAINTED: Mutex<Painted> = Mutex::new(Painted {
    screen: 0,
    under: 0,
    misses: 0,
});
/// The title draws the phone's screen in passes and a read may catch one before the icons are
/// drawn, so the icon is taken away only after this many reads in a row without them.
const HOME_GONE: u32 = 2;

/// The icon's picture: the player's PNG next to the mod, or the built-in one.
static ART: OnceLock<art::Art> = OnceLock::new();

/// The session table, kept for callbacks that run after initialization.
struct Shared(Session);

// SAFETY: PengVIn keeps every table and context in the session alive and thread-safe for the
// process; the raw `data_dir` pointer is a nul-terminated path that is never written.
unsafe impl Send for Shared {}
// SAFETY: as above.
unsafe impl Sync for Shared {}

static SESSION: OnceLock<Shared> = OnceLock::new();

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
    // SAFETY: PengVIn passes a nul-terminated path, or null.
    let ini = (!ini.is_null()).then(|| unsafe { CStr::from_ptr(ini) });
    let _ = ART.set(load_art(
        session,
        ini.map(|p| PathBuf::from(p.to_string_lossy().as_ref())),
    ));
    let (width, height) = home::SCREEN;
    let (read_x, read_y, read_width, read_height) = home::READ;
    let watcher = ScreenWatcher {
        size: size_of::<ScreenWatcher>() as u32,
        width,
        height,
        read_x,
        read_y,
        read_width,
        read_height,
        read_every_ms: 0,
        on_read: Some(on_read),
    };
    match session.screens.watch(&watcher, 0) {
        Some(handle) => WATCHER.store(handle, Ordering::Release),
        None => session
            .host
            .log("PengTube: PengVIn refused to show the phone's screen"),
    }
    listeners.shutdown = Some(shutdown);
    session
        .host
        .log(concat!("PengTube ", env!("CARGO_PKG_VERSION"), ": loaded"));
    true
}

/// The icon's picture: `<mod>.png` beside the mod's ini, `<mod>.ini`, when there is one.
fn load_art(session: &Session, ini: Option<PathBuf>) -> art::Art {
    let Some(path) = ini.map(|p| p.with_extension("png")).filter(|p| p.exists()) else {
        return art::built_in();
    };
    match art::load(&path) {
        Ok(art) => {
            session
                .host
                .log(&format!("PengTube: the icon is {}", path.display()));
            art
        }
        Err(e) => {
            session.host.log(&format!(
                "PengTube: {} is not a picture PengTube can read ({e}), using the built-in icon",
                path.display()
            ));
            art::built_in()
        }
    }
}

/// A read of a phone-sized screen: paints the icon on it while it shows the home screen, again
/// whenever what lies under the icon changes, and takes it away once that screen shows something
/// else.
unsafe extern "C" fn on_read(_user: usize, screen: u64, rgba: *const u8, len: usize) {
    let (Some(Shared(session)), Some(art)) = (SESSION.get(), ART.get()) else {
        return;
    };
    // SAFETY: PengVIn lends the read's pixels for this call.
    let read = unsafe { std::slice::from_raw_parts(rgba, len) };
    note(session, screen, read);
    let watcher = WATCHER.load(Ordering::Acquire);
    let area = home::ICON_AREA;
    let mut painted = PAINTED.lock().unwrap_or_else(|e| e.into_inner());
    if home::is_home(read) {
        painted.misses = 0;
        let under = home::under(read);
        if painted.screen == screen && painted.under == under {
            return;
        }
        if painted.screen != 0 && painted.screen != screen {
            session.screens.paint(watcher, painted.screen, area, &[]);
        }
        let first = painted.screen != screen;
        if session
            .screens
            .paint(watcher, screen, area, &home::icon(read, art))
        {
            *painted = Painted {
                screen,
                under,
                misses: 0,
            };
            if first {
                session
                    .host
                    .log("PengTube: the icon is on the phone's home screen");
            }
        }
    } else if painted.screen == screen {
        painted.misses += 1;
        if painted.misses >= HOME_GONE {
            session.screens.paint(watcher, screen, area, &[]);
            *painted = Painted {
                screen: 0,
                under: 0,
                misses: 0,
            };
        }
    }
}

/// Logs how many points of the home screen's first icon have its colour each time that changes on
/// a screen, 100 lines at most: what tells the home screen apart, while that is being tuned.
fn note(session: &Session, screen: u64, read: &[u8]) {
    /// Lines written, and each screen's last count.
    type Seen = (u32, Vec<(u64, usize)>);
    static LAST: Mutex<Seen> = Mutex::new((0, Vec::new()));
    let points = home::home_points(read);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let (lines, screens) = &mut *last;
    let changed = match screens.iter_mut().find(|(s, _)| *s == screen) {
        Some((_, before)) if *before == points => false,
        Some((_, before)) => {
            *before = points;
            true
        }
        None => {
            screens.push((screen, points));
            true
        }
    };
    if changed && *lines < 100 {
        *lines += 1;
        let home = home::is_home(read);
        session.host.log(&format!(
            "PengTube: screen {screen:#x}: {points} of 8 points blue, home {home}"
        ));
    }
}

extern "C" fn shutdown() {
    if let Some(Shared(session)) = SESSION.get() {
        session.host.log("PengTube: stopped");
    }
}
