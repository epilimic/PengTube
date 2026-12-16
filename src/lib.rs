//! PengTube: a YouTube app for the title's in-game phone, as a PengVIn mod.
//!
//! The library exports `pengvin_mod_v2` and nothing else. It watches the phone's screen and, on
//! its home screen, draws PengTube's icon in the first free spot. Opening it and the player come
//! in later steps.

mod home;

use std::ffi::c_char;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use pengvin_mod::Install;
use pengvin_mod::session::{Init, Listeners, ScreenWatcher, Session};

/// The oldest mod interface PengTube runs on: 2.7, the first with `Screens`.
const MINOR: u16 = 7;

/// The phone screen watcher's handle, 0 before it is registered.
static WATCHER: AtomicU64 = AtomicU64::new(0);
/// The screen PengTube's icon is painted on, 0 for none.
static PAINTED: AtomicU64 = AtomicU64::new(0);
/// The screen last read showing the home screen, and when. The title draws the phone's screen in
/// passes and a read may catch one before the icons are drawn, so the home screen counts as gone
/// only once no read has shown it for [`HOME_GONE`].
static LAST_HOME: Mutex<Option<(u64, Instant)>> = Mutex::new(None);
const HOME_GONE: Duration = Duration::from_millis(600);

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
    _ini: *const c_char,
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
        read_every_ms: 33,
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

/// A read of a phone-sized screen: paints the icon on it while it shows the home screen, and takes
/// it away once that screen shows something else.
unsafe extern "C" fn on_read(_user: usize, screen: u64, rgba: *const u8, len: usize) {
    let Some(Shared(session)) = SESSION.get() else {
        return;
    };
    // SAFETY: PengVIn lends the read's pixels for this call.
    let read = unsafe { std::slice::from_raw_parts(rgba, len) };
    note(session, screen, read);
    let watcher = WATCHER.load(Ordering::Acquire);
    let (x, y, width, height) = home::ICON_AREA;
    let now = Instant::now();
    let mut last_home = LAST_HOME.lock().unwrap_or_else(|e| e.into_inner());
    if home::is_home(read) {
        *last_home = Some((screen, now));
        if PAINTED.load(Ordering::Acquire) != screen
            && session
                .screens
                .paint(watcher, screen, (x, y, width, height), &home::icon(read))
        {
            PAINTED.store(screen, Ordering::Release);
            session
                .host
                .log("PengTube: the icon is on the phone's home screen");
        }
    } else if PAINTED.load(Ordering::Acquire) == screen
        && last_home.is_none_or(|(s, at)| s != screen || now.duration_since(at) >= HOME_GONE)
    {
        session
            .screens
            .paint(watcher, screen, (x, y, width, height), &[]);
        PAINTED.store(0, Ordering::Release);
    }
}

/// Logs the colours at the home screen's mark and at the first icon's centre each time they
/// change on a screen, 300 lines at most: what tells the home screen apart, while that is tuned.
fn note(session: &Session, screen: u64, read: &[u8]) {
    /// Lines written, and each screen's last colours.
    type Seen = (u32, Vec<(u64, [u8; 6])>);
    static LAST: Mutex<Seen> = Mutex::new((0, Vec::new()));
    let [r, g, b, _] = home::mark(read).unwrap_or_default();
    let [cr, cg, cb, _] = home::centre(read).unwrap_or_default();
    // Changes under 8 in a channel are the picture's own noise, not a new screen.
    let seen = [r, g, b, cr, cg, cb].map(|c| c / 8);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let (lines, screens) = &mut *last;
    let known = screens.iter_mut().find(|(s, _)| *s == screen);
    let changed = match known {
        Some((_, before)) if *before == seen => false,
        Some((_, before)) => {
            *before = seen;
            true
        }
        None => {
            screens.push((screen, seen));
            true
        }
    };
    if changed && *lines < 300 {
        *lines += 1;
        let home = home::is_home(read);
        session.host.log(&format!(
            "PengTube: screen {screen:#x}: mark #{r:02x}{g:02x}{b:02x}, \
             icon centre #{cr:02x}{cg:02x}{cb:02x}, home {home}"
        ));
    }
}

extern "C" fn shutdown() {
    if let Some(Shared(session)) = SESSION.get() {
        session.host.log("PengTube: stopped");
    }
}
