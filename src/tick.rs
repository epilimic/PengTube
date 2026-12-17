//! A very slight tick when a press does something.

use std::sync::{Mutex, OnceLock};

use pengvin_mod::Host;

use crate::ui::Action;

const RATE: u32 = 48_000;
/// How long a tick lasts, how quickly it dies away, its pitch, and how loud it is at full volume.
const LONG: f32 = 0.012;
const DYING: f32 = 0.0025;
const PITCH: f32 = 2400.0;
const LOUD: f32 = 0.05;
/// Ticks queued past this many samples are dropped rather than heard late.
const MOST_QUEUED: usize = RATE as usize / 20;

/// The stream ticks play on, opened at the first.
static STREAM: Mutex<Option<u32>> = Mutex::new(None);

/// Whether a press that asked for `action` ticks: anything it did but close PengTube, which lets
/// go of the ticks' stream.
pub fn ticks(action: &Action) -> bool {
    !matches!(action, Action::None | Action::Close)
}

/// One tick at full volume: a high note that dies away at once.
fn sound() -> &'static [f32] {
    static SOUND: OnceLock<Vec<f32>> = OnceLock::new();
    SOUND.get_or_init(|| {
        let count = (LONG * RATE as f32) as usize;
        (0..count)
            .map(|n| {
                let t = n as f32 / RATE as f32;
                LOUD * (-t / DYING).exp() * (std::f32::consts::TAU * PITCH * t).sin()
            })
            .collect()
    })
}

/// Plays a tick at `gain`, the volume PengTube is set to.
pub fn play(session: &Host, gain: f32) {
    let mut stream = STREAM.lock().unwrap_or_else(|e| e.into_inner());
    let handle = match *stream {
        Some(handle) => handle,
        None => {
            let Some(handle) = session.audio().stream_open(RATE, 1, 1.0) else {
                return;
            };
            *stream = Some(handle);
            handle
        }
    };
    if session.audio().stream_queued(handle) > MOST_QUEUED {
        return;
    }
    let samples: Vec<f32> = sound().iter().map(|s| s * gain).collect();
    session.audio().stream_write(handle, &samples);
}

/// Lets go of the ticks' stream when PengTube closes.
pub fn close(session: &Host) {
    if let Some(handle) = STREAM.lock().unwrap_or_else(|e| e.into_inner()).take() {
        session.audio().stream_close(handle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_ticks_only_when_it_does_something() {
        let cases = [
            ("nothing", Action::None, false),
            ("a move", Action::Redraw, true),
            ("a pause", Action::Pause, true),
            ("a skip", Action::Skip(-10), true),
            ("closing", Action::Close, false),
        ];
        for (name, action, want) in cases {
            assert_eq!(ticks(&action), want, "{name}");
        }
    }

    #[test]
    fn a_tick_is_short_quiet_and_dies_away() {
        let sound = sound();
        let long = sound.len() as f32 / RATE as f32;
        assert!((0.005..=0.02).contains(&long), "{long} s long");
        assert_eq!(sound[0], 0.0, "it starts from silence, without a pop");
        let loudest = sound.iter().fold(0.0f32, |most, s| most.max(s.abs()));
        assert!(loudest > LOUD / 2.0 && loudest <= LOUD, "loudest {loudest}");
        let tail = &sound[sound.len() * 3 / 4..];
        let end = tail.iter().fold(0.0f32, |most, s| most.max(s.abs()));
        assert!(end < loudest / 20.0, "it dies away: {end} at the end");
    }
}
