//! Playing a video on the phone: `yt-dlp` finds the video's stream, one `ffmpeg` decodes its
//! picture into frames PengTube paints on the phone's screen, and another decodes its sound into
//! one of PengVIn's mod audio streams. The pictures follow the sound's clock.
//!
//! The title runs without network, and so does what it starts; the user's service manager runs
//! these programs outside it when there is one.

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pengvin_mod::session::Session;

use crate::home;

/// Frames a second, and the picture's size on the phone's screen. The screen is shown stretched
/// sideways, so a 16:9 picture is drawn taller than 9/16 of its width to look 16:9 on the phone.
const FPS: u32 = 30;
pub const VIDEO: (u32, u32) = (512, 326);
/// Where the picture goes on the phone's screen.
pub const VIDEO_AT: (u32, u32) = (0, 100);
const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
/// How much sound to keep queued ahead of what plays.
const AHEAD: Duration = Duration::from_millis(300);

/// A video playing, stopped when dropped.
pub struct Player {
    stop: Arc<AtomicBool>,
    children: Arc<Mutex<Vec<Child>>>,
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        for child in self
            .children
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter_mut()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// The sound played so far, in samples of one channel, for the pictures to follow; `u64::MAX`
/// while there is no sound to follow.
struct Clock {
    written: AtomicU64,
    stream: Mutex<Option<u32>>,
    started: Mutex<Option<Instant>>,
}

impl Player {
    /// Starts playing `what`: a link, or words to search for. `screen` paints the picture.
    pub fn start(screen: u64, what: String) -> Player {
        let player = Player {
            stop: Arc::new(AtomicBool::new(false)),
            children: Arc::new(Mutex::new(Vec::new())),
        };
        let (stop, children) = (Arc::clone(&player.stop), Arc::clone(&player.children));
        let spawned = std::thread::Builder::new()
            .name("pengtube-player".into())
            .spawn(move || {
                let Some(session) = crate::session() else {
                    return;
                };
                if let Err(e) = play(session, screen, &what, &stop, &children)
                    && !stop.load(Ordering::Acquire)
                {
                    session
                        .host
                        .log(&format!("PengTube: cannot play {what}: {e}"));
                }
            });
        if let (Err(e), Some(session)) = (spawned, crate::session()) {
            session
                .host
                .log(&format!("PengTube: cannot start the player: {e}"));
        }
        player
    }
}

fn play(
    session: &'static Session,
    screen: u64,
    what: &str,
    stop: &Arc<AtomicBool>,
    children: &Arc<Mutex<Vec<Child>>>,
) -> Result<(), String> {
    // A file on this computer plays as it is; anything else is looked up on YouTube.
    let found = if std::path::Path::new(what).is_file() {
        Some((what.to_string(), what.to_string()))
    } else {
        find(session, what, stop, children)?
    };
    let Some((title, url)) = found else {
        return Ok(());
    };
    session.host.log(&format!("PengTube: playing {title}"));

    // Only a stream from the web can drop and need reconnecting; ffmpeg refuses the options for
    // a file.
    let reconnect: &[&str] = if url.contains("://") {
        &[
            "-reconnect",
            "1",
            "-reconnect_streamed",
            "1",
            "-reconnect_delay_max",
            "5",
        ]
    } else {
        &[]
    };
    let ffmpeg = |args: &[&str]| -> Result<Child, String> {
        outside("ffmpeg")
            .args(["-nostdin", "-loglevel", "error"])
            .args(reconnect)
            .args(["-i", &url])
            .args(args)
            .arg("pipe:1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("ffmpeg: {e} (is ffmpeg installed?)"))
    };
    let scale = format!("fps={FPS},scale={}:{}", VIDEO.0, VIDEO.1);
    let mut picture = ffmpeg(&["-an", "-vf", &scale, "-f", "rawvideo", "-pix_fmt", "rgba"])?;
    let rate = RATE.to_string();
    let channels = CHANNELS.to_string();
    let mut sound = ffmpeg(&["-vn", "-ac", &channels, "-ar", &rate, "-f", "f32le"])?;
    let frames = picture.stdout.take().ok_or("no picture")?;
    let samples = sound.stdout.take().ok_or("no sound")?;
    for child in [&mut picture, &mut sound] {
        if let Some(err) = child.stderr.take() {
            std::thread::spawn(move || {
                let Some(session) = crate::session() else {
                    return;
                };
                for line in BufReader::new(err).lines().map_while(Result::ok).take(20) {
                    session.host.log(&format!("PengTube: ffmpeg: {line}"));
                }
            });
        }
    }
    {
        let mut all = children.lock().unwrap_or_else(|e| e.into_inner());
        all.push(picture);
        all.push(sound);
    }
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }

    let clock = Arc::new(Clock {
        written: AtomicU64::new(0),
        stream: Mutex::new(None),
        started: Mutex::new(None),
    });
    let (sound_clock, sound_stop) = (Arc::clone(&clock), Arc::clone(stop));
    std::thread::Builder::new()
        .name("pengtube-sound".into())
        .spawn(move || {
            if let Some(session) = crate::session() {
                feed_sound(session, samples, &sound_clock, &sound_stop);
            }
        })
        .map_err(|e| e.to_string())?;
    show_pictures(session, screen, frames, &clock, stop);
    Ok(())
}

/// `program`, run by the user's service manager when there is one, so that it has the network
/// the title does not. Its output still comes back through the pipes given to it.
fn outside(program: &str) -> Command {
    static MANAGER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let manager = *MANAGER.get_or_init(|| {
        std::env::var_os("PATH").is_some_and(|path| {
            std::env::split_paths(&path).any(|d| d.join("systemd-run").is_file())
        })
    });
    if !manager {
        return Command::new(program);
    }
    let mut command = Command::new("systemd-run");
    command.args(["--user", "--pipe", "--quiet", "--collect", "--", program]);
    command
}

/// Looks `what` up with yt-dlp: a link, or words to search for. The video's title and stream, or
/// `None` when PengTube closed first.
fn find(
    session: &Session,
    what: &str,
    stop: &AtomicBool,
    children: &Mutex<Vec<Child>>,
) -> Result<Option<(String, String)>, String> {
    let target = if what.contains("://") {
        what.to_string()
    } else {
        format!("ytsearch1:{what}")
    };
    session.host.log(&format!("PengTube: looking up {target}"));
    let began = Instant::now();
    let mut finder = outside("yt-dlp")
        .args(["--no-playlist", "-f", "18/b[height<=480]/b"])
        .args(["--print", "title", "--print", "urls"])
        .arg(&target)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("yt-dlp: {e} (is yt-dlp installed?)"))?;
    let (mut found, err) = (finder.stdout.take(), finder.stderr.take());
    session.host.log(&format!(
        "PengTube: yt-dlp started (process {})",
        finder.id()
    ));
    // Kept with the others so that closing PengTube stops a slow lookup too.
    children
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(finder);
    // Its messages go to the log as they come, to show where a slow lookup is.
    let said = std::thread::spawn(move || {
        let Some(session) = crate::session() else {
            return;
        };
        let Some(err) = err else {
            return;
        };
        for line in BufReader::new(err).lines().map_while(Result::ok).take(60) {
            session.host.log(&format!("PengTube: yt-dlp: {line}"));
        }
    });
    let mut out = String::new();
    if let Some(found) = found.as_mut() {
        let _ = found.read_to_string(&mut out);
    }
    let _ = said.join();
    let status = {
        let mut all = children.lock().unwrap_or_else(|e| e.into_inner());
        let finder = all.pop();
        drop(all);
        finder.and_then(|mut finder| finder.wait().ok())
    };
    session.host.log(&format!(
        "PengTube: yt-dlp ended after {:.1} s ({})",
        began.elapsed().as_secs_f64(),
        status.map_or("not waited for".into(), |s| s.to_string())
    ));
    if stop.load(Ordering::Acquire) {
        return Ok(None);
    }
    if !status.is_some_and(|s| s.success()) {
        return Err("yt-dlp found nothing to play".into());
    }
    let mut lines = out.lines();
    let title = lines.next().unwrap_or_default().to_string();
    let url = lines
        .next()
        .filter(|l| l.starts_with("http"))
        .ok_or("yt-dlp gave no stream")?
        .to_string();
    Ok(Some((title, url)))
}

/// Copies the decoded sound into a mod audio stream, keeping [`AHEAD`] of it queued.
fn feed_sound(session: &Session, mut from: impl Read, clock: &Clock, stop: &AtomicBool) {
    let Some(stream) = session.streams.open(RATE, CHANNELS, 1.0) else {
        session
            .host
            .log("PengTube: PengVIn gave no audio stream; playing without sound");
        return;
    };
    *clock.stream.lock().unwrap_or_else(|e| e.into_inner()) = Some(stream);
    let ahead = (AHEAD.as_secs_f64() * f64::from(RATE)) as usize * usize::from(CHANNELS);
    let mut bytes = vec![0u8; 4096 * 4];
    let mut samples = Vec::with_capacity(4096);
    while !stop.load(Ordering::Acquire) {
        // Whole chunks only: a read that ends inside a sample would shift every one after it.
        if from.read_exact(&mut bytes).is_err() {
            break;
        }
        samples.clear();
        samples.extend(
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        );
        let mut rest = &samples[..];
        while !rest.is_empty() && !stop.load(Ordering::Acquire) {
            if session.streams.queued(stream) > ahead {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            let took = session.streams.write(stream, rest);
            clock.written.fetch_add(took as u64, Ordering::AcqRel);
            clock
                .started
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_or_insert_with(Instant::now);
            rest = &rest[took..];
            if took == 0 {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
    // Let what is queued play out unless stopped.
    while !stop.load(Ordering::Acquire) && session.streams.queued(stream) > 0 {
        std::thread::sleep(Duration::from_millis(20));
    }
    session.streams.close(stream);
    *clock.stream.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Where the sound is, in seconds, or `None` before it starts.
fn heard(session: &Session, clock: &Clock) -> Option<f64> {
    let stream = (*clock.stream.lock().unwrap_or_else(|e| e.into_inner()))?;
    clock
        .started
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()?;
    let written = clock.written.load(Ordering::Acquire) as usize;
    let played = written.saturating_sub(session.streams.queued(stream));
    Some(played as f64 / (f64::from(RATE) * f64::from(CHANNELS)))
}

/// Paints each decoded frame when the sound reaches it, skipping frames that are already late.
fn show_pictures(
    session: &Session,
    screen: u64,
    mut from: impl Read,
    clock: &Clock,
    stop: &AtomicBool,
) {
    let (width, height) = VIDEO;
    let rect = (VIDEO_AT.0, VIDEO_AT.1, width, height);
    let mut frame = vec![0u8; (width * height * 4) as usize];
    let when = home::points();
    let begun = Instant::now();
    let mut index = 0u64;
    while !stop.load(Ordering::Acquire) {
        if from.read_exact(&mut frame).is_err() {
            break;
        }
        let due = index as f64 / f64::from(FPS);
        index += 1;
        loop {
            if stop.load(Ordering::Acquire) {
                return;
            }
            // Without sound yet, the pictures wait for it for a moment, then keep their own time.
            let now = heard(session, clock).unwrap_or_else(|| {
                let waited = begun.elapsed().as_secs_f64();
                if waited < 2.0 { -1.0 } else { waited - 2.0 }
            });
            if now >= due {
                break;
            }
            std::thread::sleep(Duration::from_secs_f64((due - now).clamp(0.001, 0.01)));
        }
        let late = heard(session, clock).is_some_and(|now| now - due > 2.0 / f64::from(FPS));
        if !late {
            session
                .screens
                .paint_when(screen, 0, rect, &frame, 0, &when, home::NEEDED);
        }
    }
    // A frame painted after PengTube closed would stay; the last word is to paint nothing.
    session.screens.paint(screen, 0, rect, &[]);
}

/// What to play, from `<mod>.ini`: the `play` line, a link or words to search for.
pub fn wanted(ini: &str) -> Option<String> {
    ini.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with(['#', ';']))
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim().eq_ignore_ascii_case("play"))
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ini_names_what_to_play() {
        let cases = [
            (
                "a link",
                "play = https://youtu.be/x",
                Some("https://youtu.be/x"),
            ),
            ("words", "[pengtube]\nplay=lofi beats\n", Some("lofi beats")),
            ("any case", "Play = a", Some("a")),
            ("commented out", "# play = a\n; play = b", None),
            ("empty", "play =", None),
            ("missing", "volume = 1", None),
        ];
        for (name, ini, want) in cases {
            assert_eq!(wanted(ini).as_deref(), want, "{name}");
        }
    }
}
