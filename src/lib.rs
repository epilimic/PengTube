//! PengTube: a YouTube app for the title's in-game phone, as a PengVIn mod.
//!
//! The library exports `pengvin_mod_v2` and nothing else. It hands PengVIn its icon for the
//! phone's home screen, to lay in the first free spot on frames that show that screen. Opening it
//! and the player come in later steps.

mod art;
mod home;

use std::ffi::{CStr, c_char};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use pengvin_mod::Install;
use pengvin_mod::session::{Init, Listeners, ScreenPaint, ScreenWatcher, Session};

/// The oldest mod interface PengTube runs on: 2.7, the first with `Screens`.
const MINOR: u16 = 7;

/// The phone screen watcher's handle, 0 before it is registered.
static WATCHER: AtomicU64 = AtomicU64::new(0);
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
    let art = load_art(
        session,
        ini.map(|p| PathBuf::from(p.to_string_lossy().as_ref())),
    );
    let (width, height) = home::SCREEN;
    let watcher = ScreenWatcher {
        size: size_of::<ScreenWatcher>() as u32,
        width,
        height,
        read_x: 0,
        read_y: 0,
        read_width: 0,
        read_height: 0,
        read_every_ms: 0,
        on_read: None,
    };
    let Some(handle) = session.screens.watch(&watcher, 0) else {
        session
            .host
            .log("PengTube: PengVIn refused to show the phone's screen");
        return true;
    };
    WATCHER.store(handle, Ordering::Release);
    let rect = home::icon_rect(art.width, art.height);
    let when = home::points();
    let shown = session.screens.paint_when(
        handle,
        0,
        rect,
        &art.rgba,
        ScreenPaint::BLEND,
        &when,
        home::NEEDED,
    );
    if !shown {
        session
            .host
            .log("PengTube: PengVIn refused the icon for the phone's home screen");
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

extern "C" fn shutdown() {
    if let Some(Shared(session)) = SESSION.get() {
        session.host.log("PengTube: stopped");
    }
}
