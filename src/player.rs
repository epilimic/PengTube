//! Playing a video on the phone: `yt-dlp` finds the video's stream, one `ffmpeg` decodes its
//! picture into frames PengTube paints on the phone's screen, and another decodes its sound into
//! one of PengVIn's mod audio streams. The pictures follow the sound's clock. The programs start
//! through [`crate::launch`].

use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pengvin_mod::session::Session;

use crate::{home, launch};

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
/// How much is decoded ahead of what plays: a second of pictures, and ten of sound in chunks of
/// 1024 samples of each channel.
const FRAMES_AHEAD: usize = FPS as usize;
const SOUND_CHUNK: usize = 1024 * CHANNELS as usize * 4;
const SOUND_CHUNKS_AHEAD: usize = 10 * RATE as usize / 1024;

/// A video playing, stopped when dropped: its threads stop reading, and the programs end when
/// they next write.
pub struct Player {
    stop: Arc<AtomicBool>,
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// The sound played so far, in samples of one channel, for the pictures to follow.
struct Clock {
    written: AtomicU64,
    stream: Mutex<Option<u32>>,
    started: Mutex<Option<Instant>>,
}

impl Player {
    /// Starts playing `what`: a file, a link, or words to search for. `screen` paints the picture.
    pub fn start(screen: u64, what: String) -> Player {
        let player = Player {
            stop: Arc::new(AtomicBool::new(false)),
        };
        let stop = Arc::clone(&player.stop);
        let spawned = std::thread::Builder::new()
            .name("pengtube-player".into())
            .spawn(move || {
                let Some(session) = crate::session() else {
                    return;
                };
                if let Err(e) = play(session, screen, &what, &stop)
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

/// Logs the first `most` lines a program writes about itself, as they come. The rest are read
/// too, unlogged: a program whose messages go unread is stopped.
fn log_lines(name: &'static str, from: File, most: usize) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let Some(session) = crate::session() else {
            return;
        };
        let lines = BufReader::new(from).lines().map_while(Result::ok);
        for (n, line) in lines.enumerate() {
            if n < most {
                session.host.log(&format!("PengTube: {name}: {line}"));
            }
        }
    })
}

fn play(
    session: &'static Session,
    screen: u64,
    what: &str,
    stop: &Arc<AtomicBool>,
) -> Result<(), String> {
    // A file on this computer plays as it is; anything else yt-dlp fetches from YouTube, a link
    // or the first video words find, and hands to ffmpeg as it comes.
    let file = std::path::Path::new(what).is_file();
    let target = if file || what.contains("://") {
        what.to_string()
    } else {
        format!("ytsearch1:{what}")
    };
    session.host.log(&format!("PengTube: playing {target}"));
    let fetch = [
        "-q",
        "--no-playlist",
        "-f",
        "18/b[height<=480]/b",
        "-o",
        "-",
        &target,
    ];
    let scale = format!("fps={FPS},scale={}:{}", VIDEO.0, VIDEO.1);
    let (rate, channels) = (RATE.to_string(), CHANNELS.to_string());
    let input = if file { target.as_str() } else { "pipe:0" };
    // The picture comes out of ffmpeg's output, the sound out of the first extra one.
    #[rustfmt::skip]
    let decode = [
        "-nostdin", "-loglevel", "error", "-i", input,
        "-map", "0:v:0", "-vf", &scale, "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1",
        "-map", "0:a:0?", "-ac", &channels, "-ar", &rate, "-f", "f32le", "pipe:3",
    ];
    let decode = launch::Stage {
        program: "ffmpeg",
        args: &decode,
        outside: false,
    };
    let fetch = launch::Stage {
        program: "yt-dlp",
        args: &fetch,
        outside: true,
    };
    let stages: &[launch::Stage] = if file { &[decode] } else { &[fetch, decode] };
    let launch::Opened { out, err, extra } = launch::run(stages, 1)?;
    log_lines("player", err, 20);
    let sound = extra.into_iter().next().ok_or("no sound")?;
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let (width, height) = VIDEO;
    let frames = read_ahead(out, (width * height * 4) as usize, FRAMES_AHEAD);
    let samples = read_ahead(sound, SOUND_CHUNK, SOUND_CHUNKS_AHEAD);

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

/// Reads `from` in whole chunks of `size` bytes, up to `most` of them ahead of what is taken:
/// ffmpeg writes the picture and the sound as it decodes them, and must not wait on one while the
/// other runs dry. A chunk cut short at the end is dropped.
fn read_ahead(mut from: File, size: usize, most: usize) -> Receiver<Vec<u8>> {
    let (send, receive) = std::sync::mpsc::sync_channel(most);
    std::thread::spawn(move || {
        loop {
            let mut chunk = vec![0u8; size];
            if from.read_exact(&mut chunk).is_err() || send.send(chunk).is_err() {
                break;
            }
        }
    });
    receive
}

/// Copies the decoded sound into a mod audio stream, keeping [`AHEAD`] of it queued.
fn feed_sound(session: &Session, from: Receiver<Vec<u8>>, clock: &Clock, stop: &AtomicBool) {
    let Some(stream) = session.streams.open(RATE, CHANNELS, 1.0) else {
        session
            .host
            .log("PengTube: PengVIn gave no audio stream; playing without sound");
        return;
    };
    *clock.stream.lock().unwrap_or_else(|e| e.into_inner()) = Some(stream);
    let ahead = (AHEAD.as_secs_f64() * f64::from(RATE)) as usize * usize::from(CHANNELS);
    let mut samples = Vec::with_capacity(SOUND_CHUNK / 4);
    while !stop.load(Ordering::Acquire) {
        let Ok(bytes) = from.recv() else {
            break;
        };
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
    from: Receiver<Vec<u8>>,
    clock: &Clock,
    stop: &AtomicBool,
) {
    let (width, height) = VIDEO;
    let rect = (VIDEO_AT.0, VIDEO_AT.1, width, height);
    let when = home::points();
    let begun = Instant::now();
    let mut index = 0u64;
    while !stop.load(Ordering::Acquire) {
        let Ok(frame) = from.recv() else {
            break;
        };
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
