//! Finding videos: yt-dlp lists what a search, or a playlist pasted into the search box, holds
//! without fetching the videos, and ffmpeg fetches each one's thumbnail at the size the feed shows
//! it.

use std::io::Read;

use crate::art::Art;
use crate::launch;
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

/// The most videos the feed shows for `query`.
pub fn most(query: &str) -> usize {
    if playlist(query).is_some() {
        PLAYLIST_MOST
    } else {
        MOST
    }
}

/// The first `count` videos `query` finds on YouTube, without thumbnails yet: those of the
/// playlist, when `query` is one.
pub fn search(query: &str, count: usize) -> Result<Vec<Entry>, String> {
    let end = count.to_string();
    let target = playlist(query).unwrap_or_else(|| format!("ytsearch{count}:{query}"));
    let args = [
        "--flat-playlist",
        "--yes-playlist",
        "--no-warnings",
        "--playlist-end",
        &end,
        "--print",
        "%(id)s\t%(title)s\t%(channel,uploader)s\t%(duration)s",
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

/// The address of the playlist `query` names, if it does: a YouTube or YouTube Music link with a
/// `list=` in it, a YouTube Music album or playlist page, or a playlist's id on its own. A mix,
/// whose id starts with RD, is listed from its video.
fn playlist(query: &str) -> Option<String> {
    let query = query.trim();
    let id_char = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let leading_id = |text: &str| -> Option<String> {
        let id = text.split(|c: char| !id_char(c)).next().unwrap_or("");
        (!id.is_empty()).then(|| id.to_string())
    };
    let (list, video) = if query.contains("list=") {
        let field = |name: &str| {
            query
                .split(['?', '&', '#'])
                .find_map(|part| part.strip_prefix(name)?.strip_prefix('='))
                .and_then(leading_id)
        };
        (field("list")?, field("v"))
    } else if let Some((_, page)) = query.split_once("/browse/") {
        // YouTube Music's page of an album, or of a playlist, which is its id after VL.
        (leading_id(page)?, None)
    } else if is_playlist_id(query) {
        (query.to_string(), None)
    } else {
        return None;
    };
    let list = match list.strip_prefix("VL") {
        Some(inner) if !inner.is_empty() => inner.to_string(),
        _ => list,
    };
    if list.starts_with("MPREb_") {
        // An album's page: only YouTube Music knows it, and sends yt-dlp on to its playlist.
        return Some(format!("https://music.youtube.com/browse/{list}"));
    }
    // YouTube Music's own playlists start like a mix, but open as any other playlist.
    let mix = list
        .strip_prefix("RD")
        .filter(|_| !list.starts_with("RDCLAK5uy_"));
    if let Some(mixed) = mix {
        // A mix of one video, or YouTube Music's radio of one song, is named after it; others
        // need the video they were started from.
        let named = mixed.strip_prefix("AMVM").unwrap_or(mixed);
        let video = video.or_else(|| (named.len() == 11).then(|| named.to_string()))?;
        return Some(format!(
            "https://www.youtube.com/watch?v={video}&list={list}"
        ));
    }
    Some(format!("https://www.youtube.com/playlist?list={list}"))
}

/// Whether `text` is a playlist's id on its own, by the shapes YouTube and YouTube Music give
/// them, so that a word that only starts like one is still searched for.
fn is_playlist_id(text: &str) -> bool {
    if !text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return false;
    }
    // YouTube Music writes a playlist's id with VL before it.
    let text = text.strip_prefix("VL").unwrap_or(text);
    let len = text.len();
    if let Some(rest) = text.strip_prefix("PL") {
        // Made by someone: 32 characters after PL, or, in older ones, 16 in hex.
        let hex = rest
            .chars()
            .all(|c| c.is_ascii_digit() || ('A'..='F').contains(&c));
        len == 34 || (len == 18 && hex)
    } else if text.starts_with("OLAK5uy_") {
        // An album.
        len == 41
    } else if text.starts_with("RDCLAK5uy_") {
        // A playlist YouTube Music makes.
        len == 43
    } else if text.starts_with("MPREb_") {
        // An album's page on YouTube Music.
        len == 17
    } else if text.starts_with("RDAMVM") {
        // YouTube Music's radio of one song.
        len == 17
    } else if text.starts_with("RD") {
        // The mix of one video.
        len == 13
    } else if ["UU", "LL", "FL", "UL", "PU"]
        .iter()
        .any(|p| text.starts_with(p))
    {
        // A channel's uploads, and its variants: the channel's 22 characters after two or four.
        len == 24 || (len == 26 && text.starts_with("UU"))
    } else {
        false
    }
}

/// The videos in yt-dlp's lines of id, title, channel and length in seconds.
fn entries(text: &str) -> Vec<Entry> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let id = fields.next()?.trim();
            if id.is_empty() || id == "NA" {
                return None;
            }
            let title = fields.next().unwrap_or_default().to_string();
            // A playlist keeps the place of a video taken down or made private.
            if title == "[Private video]" || title == "[Deleted video]" {
                return None;
            }
            let channel = fields.next().unwrap_or_default();
            let channel = if channel == "NA" { "" } else { channel };
            let seconds = fields.next().and_then(|s| s.trim().parse::<f64>().ok());
            Some(Entry {
                id: id.to_string(),
                title,
                channel: channel.to_string(),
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
        let text = "abc\tA title\tA channel\t245.0\n\
                    def\tLong one\tNA\t3723\n\
                    ghi\tLive\tSomeone\tNA\n\
                    NA\tbroken\tx\t1\n\
                    jkl\t[Private video]\tNA\tNA\n\
                    mno\t[Deleted video]\tNA\tNA\n";
        let got: Vec<(String, String, String, String)> = entries(text)
            .into_iter()
            .map(|e| (e.id, e.title, e.channel, e.length))
            .collect();
        let want = [
            ("abc", "A title", "A channel", "4:05"),
            ("def", "Long one", "", "1:02:03"),
            ("ghi", "Live", "Someone", ""),
        ]
        .map(|(a, b, c, d)| (a.into(), b.into(), c.into(), d.into()));
        assert_eq!(got, want);
    }

    #[test]
    fn a_pasted_playlist_is_listed_and_anything_else_is_searched() {
        let list = |id: &str| Some(format!("https://www.youtube.com/playlist?list={id}"));
        let pl = "PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI";
        let cases = [
            ("a playlist's id", pl.to_string(), list(pl)),
            ("an id with spaces round it", format!("  {pl} "), list(pl)),
            (
                "a playlist's link",
                format!("https://www.youtube.com/playlist?list={pl}"),
                list(pl),
            ),
            (
                "a video's link in a playlist",
                format!("https://youtube.com/watch?v=dQw4w9WgXcQ&list={pl}&index=3"),
                list(pl),
            ),
            (
                "a short link in a playlist",
                format!("https://youtu.be/dQw4w9WgXcQ?si=abc&list={pl}"),
                list(pl),
            ),
            (
                "an older, shorter id",
                "PL8F6B0753B2CCA128".into(),
                list("PL8F6B0753B2CCA128"),
            ),
            (
                "a channel's uploads",
                "UUuAXFkgsw1L7xaCfnd5JJOw".into(),
                list("UUuAXFkgsw1L7xaCfnd5JJOw"),
            ),
            (
                "an album",
                "OLAK5uy_kUrMOWwVM1MZ3h7yrHQSRpo7AAvhdqmLo".into(),
                list("OLAK5uy_kUrMOWwVM1MZ3h7yrHQSRpo7AAvhdqmLo"),
            ),
            (
                "a video's mix",
                "RDdQw4w9WgXcQ".into(),
                Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDdQw4w9WgXcQ".into()),
            ),
            (
                "a mix from its link",
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDEMhe2CzJbrZDT8Ufb4hq9Q2g".into(),
                Some(
                    "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDEMhe2CzJbrZDT8Ufb4hq9Q2g"
                        .into(),
                ),
            ),
            (
                "a mix without its video",
                "https://www.youtube.com/playlist?list=RDEMhe2CzJbrZDT8Ufb4hq9Q2g".into(),
                None,
            ),
            (
                "a YouTube Music playlist",
                "https://music.youtube.com/playlist?list=RDCLAK5uy_kmPRjHDECIcuVwnKsx2Ng7fyNgFKWNJFs".into(),
                list("RDCLAK5uy_kmPRjHDECIcuVwnKsx2Ng7fyNgFKWNJFs"),
            ),
            (
                "a YouTube Music playlist's id",
                "RDCLAK5uy_kmPRjHDECIcuVwnKsx2Ng7fyNgFKWNJFs".into(),
                list("RDCLAK5uy_kmPRjHDECIcuVwnKsx2Ng7fyNgFKWNJFs"),
            ),
            (
                "a YouTube Music song in a playlist",
                format!("https://music.youtube.com/watch?v=dQw4w9WgXcQ&list={pl}"),
                list(pl),
            ),
            (
                "a YouTube Music playlist's page",
                format!("https://music.youtube.com/browse/VL{pl}"),
                list(pl),
            ),
            ("a playlist's id as YouTube Music writes it", format!("VL{pl}"), list(pl)),
            (
                "a YouTube Music album's page",
                "https://music.youtube.com/browse/MPREb_4pL8gzRtw1p?si=x".into(),
                Some("https://music.youtube.com/browse/MPREb_4pL8gzRtw1p".into()),
            ),
            (
                "a YouTube Music album's page id",
                "MPREb_4pL8gzRtw1p".into(),
                Some("https://music.youtube.com/browse/MPREb_4pL8gzRtw1p".into()),
            ),
            (
                "a YouTube Music song's radio",
                "https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RDAMVMdQw4w9WgXcQ".into(),
                Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDAMVMdQw4w9WgXcQ".into()),
            ),
            (
                "a YouTube Music song's radio by its id",
                "RDAMVMdQw4w9WgXcQ".into(),
                Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDAMVMdQw4w9WgXcQ".into()),
            ),
            (
                "a YouTube Music artist's page",
                "https://music.youtube.com/channel/UCuAXFkgsw1L7xaCfnd5JJOw".into(),
                None,
            ),
            ("a search", "emperor penguins".into(), None),
            (
                "a word that starts like an id",
                "PLAYSTATIONGAMES18".into(),
                None,
            ),
            (
                "a link with an empty list",
                "https://youtube.com/watch?v=abc&list=".into(),
                None,
            ),
        ];
        for (name, query, want) in cases {
            assert_eq!(playlist(&query), want, "{name}");
        }
        assert_eq!(most(pl), PLAYLIST_MOST);
        assert_eq!(most("penguins"), MOST);
    }
}
