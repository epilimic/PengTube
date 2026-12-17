//! Finding videos: yt-dlp lists what a search, or a playlist pasted into the search box, holds
//! without fetching the videos, and ffmpeg fetches each one's thumbnail at the size the feed shows
//! it.

use std::io::Read;

use crate::art::Art;
use crate::launch;
use crate::link::{self, Target};
use crate::ui::{Entry, THUMB};

/// How many more videos the feed asks for each time: the first when searching, then more as the
/// highlight nears its end.
pub const PAGE: usize = 20;
/// The most videos a search shows: yt-dlp lists a search from its start each time, so each page
/// takes longer than the one before.
pub const MOST: usize = 100;
/// The most videos a playlist shows: YouTube lists a playlist a hundred at a time, so its pages
/// cost far less than a search's.
pub const PLAYLIST_MOST: usize = 1000;

/// The most videos the feed shows for `query`: a list's, unless it is words to search for.
pub fn most(query: &str) -> usize {
    match link::target(query) {
        Target::Search(_) => MOST,
        _ => PLAYLIST_MOST,
    }
}

/// The first `count` videos `query` finds on YouTube, without thumbnails yet: those of the
/// playlist, mix, album or channel it links to, or the one video.
pub fn search(query: &str, count: usize) -> Result<Vec<Entry>, String> {
    let end = count.to_string();
    let (target, one) = match link::target(query) {
        Target::Search(words) => (format!("ytsearch{count}:{words}"), "--yes-playlist"),
        Target::List(address) => (address, "--yes-playlist"),
        Target::Video(address) => (address, "--no-playlist"),
        Target::Unopenable(why) => return Err(why.to_string()),
    };
    // What to search for, or where, comes last, after `--`, so yt-dlp reads it as nothing else.
    let args = [
        "--flat-playlist",
        one,
        "--no-warnings",
        "--playlist-end",
        &end,
        "--print",
        "%(id)s\t%(title)s\t%(channel,uploader,playlist_channel,playlist_uploader)s\t%(duration)s",
        "--",
        &target,
    ];
    let launch::Started {
        output: mut out,
        errors: mut err,
        ..
    } = launch::run("yt-dlp", &args, true, None, 0)?;
    let said = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = err.read_to_string(&mut text);
        text
    });
    let mut text = String::new();
    let _ = out.read_to_string(&mut text);
    let found = entries(&text);
    let said = said.join().unwrap_or_default();
    if found.is_empty() && !said.trim().is_empty() {
        let first = said.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        return Err(format!("yt-dlp: {first}"));
    }
    Ok(found)
}

/// The videos in yt-dlp's lines of id, title, channel and length in seconds.
fn entries(text: &str) -> Vec<Entry> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            // Only a video's id goes on into the addresses its thumbnail and stream come from.
            let id = fields.next()?.trim();
            if !link::is_video_id(id) {
                return None;
            }
            let title = link::clean(fields.next().unwrap_or_default());
            // A playlist keeps the place of a video taken down or made private.
            if title == "[Private video]" || title == "[Deleted video]" {
                return None;
            }
            let channel = link::clean(fields.next().unwrap_or_default());
            let channel = if channel == "NA" {
                String::new()
            } else {
                channel
            };
            let seconds = fields.next().and_then(|s| s.trim().parse::<f64>().ok());
            Some(Entry {
                id: id.to_string(),
                title,
                channel,
                length: seconds.map(length).unwrap_or_default(),
                seconds,
                thumb: None,
            })
        })
        .collect()
}

/// A length as YouTube writes it: 4:05, or 1:02:03.
fn length(seconds: f64) -> String {
    let all = seconds.round() as u64;
    let (hours, minutes, seconds) = (all / 3600, all / 60 % 60, all % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Fetches the thumbnails of `ids` in order, handing each to `got` as it comes; one that cannot
/// be fetched comes as `None`.
pub fn thumbnails(ids: &[String], mut got: impl FnMut(usize, Option<Art>)) -> Result<(), String> {
    let (width, height) = THUMB;
    let bytes = (width * height * 4) as usize;
    let scale = format!("scale={width}:{height}");
    // Each thumbnail is followed by zeros and cut to its size, so one that fails is nothing but
    // zeros and the next one always starts in place.
    let script = format!(
        "for id; do {{ ffmpeg -nostdin -loglevel error \
         -i \"https://i.ytimg.com/vi/$id/mqdefault.jpg\" -vf {scale} -frames:v 1 \
         -f rawvideo -pix_fmt rgba - 2>/dev/null; head -c {bytes} /dev/zero; }} \
         | head -c {bytes}; done"
    );
    let mut args = vec!["-c", script.as_str(), "thumbnails"];
    args.extend(ids.iter().map(String::as_str));
    // What the loop writes about itself is held open, unread, until it is done.
    let launch::Started {
        output: mut out,
        errors: _errors,
        ..
    } = launch::run("sh", &args, true, None, 0)?;
    for index in 0..ids.len() {
        let mut rgba = vec![0u8; bytes];
        if out.read_exact(&mut rgba).is_err() {
            break;
        }
        let blank = rgba.iter().all(|&b| b == 0);
        got(
            index,
            (!blank).then_some(Art {
                width,
                height,
                rgba,
            }),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yt_dlp_s_lines_become_the_feed() {
        let text = "abcdefghijk\tA title\tA channel\t245.0\n\
                    def-_012345\tLong one\tNA\t3723\n\
                    ghi45678901\tLive\tSome\u{1b}one\tNA\n\
                    NA\tbroken\tx\t1\n\
                    short\tnot a video's id\tx\t1\n\
                    https://x\tnot a video's id\tx\t1\n\
                    jklmnopqrst\t[Private video]\tNA\tNA\n\
                    mnopqrstuvw\t[Deleted video]\tNA\tNA\n";
        let got: Vec<(String, String, String, String)> = entries(text)
            .into_iter()
            .map(|e| (e.id, e.title, e.channel, e.length))
            .collect();
        let want = [
            ("abcdefghijk", "A title", "A channel", "4:05"),
            ("def-_012345", "Long one", "", "1:02:03"),
            ("ghi45678901", "Live", "Some one", ""),
        ]
        .map(|(a, b, c, d)| (a.into(), b.into(), c.into(), d.into()));
        assert_eq!(got, want);
    }
}
