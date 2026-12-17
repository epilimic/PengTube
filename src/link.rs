//! What the search box's text asks for: words to search YouTube for, or a YouTube or YouTube Music
//! link, or id, of a video, playlist, mix, album or channel.
//!
//! Nothing typed or pasted reaches yt-dlp as it is: a link is taken apart, each id in it is checked
//! against the characters and shapes YouTube gives them, and the address yt-dlp gets is written
//! afresh from those ids alone. Words to search for reach it as one argument, after `--`, behind
//! `ytsearch`, so they cannot be read as an option or as a link.

/// What the search box asks the feed for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Words to search YouTube for.
    Search(String),
    /// One video, at its YouTube address: the feed shows it alone and plays it.
    Video(String),
    /// A playlist, mix, album or channel's videos, at its YouTube address.
    List(String),
    /// A link PengTube cannot open: what to say instead.
    Unopenable(&'static str),
}

/// What `query` asks for.
pub fn target(query: &str) -> Target {
    let query = query.trim();
    match Link::parse(query) {
        Some(Ok(link)) => return link.target(),
        Some(Err(why)) => return Target::Unopenable(why),
        None => {}
    }
    if is_playlist_id(query)
        && let Some(target) = list(query, None)
    {
        return target;
    }
    if is_channel_id(query) {
        return channel(&format!("channel/{query}"), None);
    }
    if let Some(handle) = query.strip_prefix('@').and_then(name) {
        return channel(&format!("@{handle}"), None);
    }
    Target::Search(query.to_string())
}

/// A link taken apart: the host, the path's parts and the query's fields, none of them decoded.
struct Link<'a> {
    host: String,
    path: Vec<&'a str>,
    fields: Vec<(&'a str, &'a str)>,
}

impl<'a> Link<'a> {
    /// `text` as a link, if it is one: anything starting `http://` or `https://`, or a YouTube
    /// address written without it. A link that is not YouTube's is one PengTube will not open.
    fn parse(text: &'a str) -> Option<Result<Link<'a>, &'static str>> {
        if text.is_empty() || text.chars().any(char::is_whitespace) {
            return None;
        }
        let lower = text.get(..8).unwrap_or(text).to_ascii_lowercase();
        let (rest, schemed) = if lower.starts_with("https://") {
            (&text[8..], true)
        } else if lower.starts_with("http://") {
            (&text[7..], true)
        } else {
            (text, false)
        };
        let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (host, after) = rest.split_at(host_end);
        // A host with a name and password before it is a disguise, as in youtube.com@elsewhere.
        if host.contains('@') {
            return schemed.then_some(Err(NOT_YOUTUBE));
        }
        let host = host.split(':').next().unwrap_or("").to_ascii_lowercase();
        let host = host.trim_end_matches('.').to_string();
        if !is_youtube(&host) {
            return schemed.then_some(Err(NOT_YOUTUBE));
        }
        let after = after.split('#').next().unwrap_or("");
        let (path, query) = after.split_once('?').unwrap_or((after, ""));
        Some(Ok(Link {
            host,
            path: path.split('/').filter(|p| !p.is_empty()).collect(),
            fields: query
                .split('&')
                .filter_map(|field| field.split_once('='))
                .collect(),
        }))
    }

    /// The first value of the query's field `name`.
    fn field(&self, name: &str) -> Option<&'a str> {
        self.fields
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| *value)
    }

    fn target(&self) -> Target {
        let video = self.video();
        if let Some(id) = self.field("list").filter(|id| is_list_id(id))
            && let Some(target) = list(id, video)
        {
            return target;
        }
        if let Some(id) = video {
            return Target::Video(watch(id));
        }
        let part = |n: usize| self.path.get(n).copied().unwrap_or("");
        match part(0) {
            "watch" | "shorts" | "live" | "embed" | "v" | "e" => Target::Unopenable(NO_VIDEO),
            "playlist" => Target::Unopenable(NO_PLAYLIST),
            // YouTube Music's page of an album, or of a playlist.
            "browse" => list(part(1), None)
                .filter(|_| is_list_id(part(1)))
                .unwrap_or(Target::Unopenable(UNKNOWN)),
            "channel" if is_channel_id(part(1)) => {
                channel(&format!("channel/{}", part(1)), self.path.get(2))
            }
            "c" | "user" => match name(part(1)) {
                Some(named) => channel(&format!("{}/{named}", part(0)), self.path.get(2)),
                None => Target::Unopenable(UNKNOWN),
            },
            handle if handle.starts_with('@') => match name(&handle[1..]) {
                Some(named) => channel(&format!("@{named}"), self.path.get(1)),
                None => Target::Unopenable(UNKNOWN),
            },
            // A search on YouTube's site: its words, searched here.
            "results" | "search" => match self.field("search_query").or(self.field("q")) {
                Some(words) => {
                    let words = decode(&words.replace('+', " "));
                    let words = words.map(|w| clean(&w)).unwrap_or_default();
                    if words.is_empty() {
                        Target::Unopenable(UNKNOWN)
                    } else {
                        Target::Search(words)
                    }
                }
                None => Target::Unopenable(UNKNOWN),
            },
            _ => Target::Unopenable(UNKNOWN),
        }
    }

    /// The video the link plays, if it names one: `v=` on a watch page, or the id after youtu.be/,
    /// /shorts/, /live/, /embed/ and the older /v/ and /e/.
    fn video(&self) -> Option<&'a str> {
        let at = |n: usize| self.path.get(n).copied();
        let id = if self.host == "youtu.be" {
            at(0)
        } else {
            match at(0) {
                Some("watch") => self.field("v"),
                Some("shorts" | "live" | "embed" | "v" | "e") => at(1),
                _ => self.field("v"),
            }
        };
        id.filter(|id| is_video_id(id))
    }
}

const NOT_YOUTUBE: &str = "Only YouTube links open here";
const NO_VIDEO: &str = "That link has no video in it";
const NO_PLAYLIST: &str = "That link has no playlist in it";
const UNKNOWN: &str = "PengTube can't open that link";

/// Whether `host` is YouTube's, YouTube Music's, or the short or private-embed one.
fn is_youtube(host: &str) -> bool {
    let under = |domain: &str| host == domain || host.ends_with(&format!(".{domain}"));
    host == "youtu.be" || under("youtube.com") || under("youtube-nocookie.com")
}

/// The address of a video's watch page.
pub fn watch(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

/// The list `id` names, started from `video` if one was playing: a mix, whose id starts with RD,
/// is listed from its video, and YouTube Music's album pages from YouTube Music. `None` for a mix
/// with no video to start from.
fn list(id: &str, video: Option<&str>) -> Option<Target> {
    // YouTube Music writes a playlist's id with VL before it.
    let id = match id.strip_prefix("VL") {
        Some(inner) if !inner.is_empty() => inner,
        _ => id,
    };
    if id.starts_with("MPREb_") {
        // An album's page: only YouTube Music knows it, and sends yt-dlp on to its playlist.
        return Some(Target::List(format!(
            "https://music.youtube.com/browse/{id}"
        )));
    }
    // YouTube Music's own playlists start like a mix, but open as any other playlist.
    let mix = id
        .strip_prefix("RD")
        .filter(|_| !id.starts_with("RDCLAK5uy_"));
    if let Some(mixed) = mix {
        // A mix of one video, or YouTube Music's radio of one song, is named after it; others
        // need the video they were started from.
        let named = mixed.strip_prefix("AMVM").unwrap_or(mixed);
        let video = video.or(is_video_id(named).then_some(named))?;
        return Some(Target::List(format!(
            "https://www.youtube.com/watch?v={video}&list={id}"
        )));
    }
    Some(Target::List(format!(
        "https://www.youtube.com/playlist?list={id}"
    )))
}

/// A channel's videos, at `page` on YouTube, from its shorts or live streams if `tab` says so.
fn channel(page: &str, tab: Option<&&str>) -> Target {
    let tab = tab
        .copied()
        .filter(|tab| matches!(*tab, "shorts" | "streams"))
        .unwrap_or("videos");
    Target::List(format!("https://www.youtube.com/{page}/{tab}"))
}

/// Whether every character of `text` is one YouTube's ids are made of.
fn id_chars(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Whether `text` is a video's id: eleven of the id characters.
pub fn is_video_id(text: &str) -> bool {
    text.len() == 11 && id_chars(text)
}

/// Whether `text` is fit to be a list's id when a link says it is one.
fn is_list_id(text: &str) -> bool {
    (2..=80).contains(&text.len()) && id_chars(text)
}

/// Whether `text` is a channel's id: UC and 22 id characters.
fn is_channel_id(text: &str) -> bool {
    text.len() == 24 && text.starts_with("UC") && id_chars(text)
}

/// Whether `text`, on its own, is a playlist's id, by the shapes YouTube and YouTube Music give
/// them, so that a word that only starts like one is still searched for.
fn is_playlist_id(text: &str) -> bool {
    if !id_chars(text) {
        return false;
    }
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
    } else if text.starts_with("MPREb_") || text.starts_with("RDAMVM") {
        // An album's page on YouTube Music, and its radio of one song.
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

/// A channel's handle or name from a link, made safe to write into an address: its letters, in any
/// script, digits, dots, dashes and underscores, with all but ASCII ones percent-encoded. `None`
/// for anything else.
fn name(text: &str) -> Option<String> {
    let decoded = decode(text)?;
    let fit = |c: char| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '·');
    if decoded.is_empty() || decoded.chars().count() > 100 || !decoded.chars().all(fit) {
        return None;
    }
    let mut out = String::new();
    for c in decoded.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
            out.push(c);
        } else {
            let mut bytes = [0u8; 4];
            for byte in c.encode_utf8(&mut bytes).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    Some(out)
}

/// `text` with its %XX escapes undone, if they make UTF-8.
fn decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `text` as one line fit for the search box: control characters, newlines among them, become
/// spaces, runs of spaces become one, and none lead or trail.
pub fn clean(text: &str) -> String {
    text.split(|c: char| c.is_control() || c.is_whitespace())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str) -> Target {
        Target::Video(watch(id))
    }

    fn playlist(id: &str) -> Target {
        Target::List(format!("https://www.youtube.com/playlist?list={id}"))
    }

    fn mix(video: &str, id: &str) -> Target {
        Target::List(format!("https://www.youtube.com/watch?v={video}&list={id}"))
    }

    fn videos(page: &str) -> Target {
        Target::List(format!("https://www.youtube.com/{page}/videos"))
    }

    const V: &str = "dQw4w9WgXcQ";
    const PL: &str = "PLFgquLnL59alCl_2TQvOiD5Vgm1hCaGSI";
    const UC: &str = "UCuAXFkgsw1L7xaCfnd5JJOw";
    const MUSIC: &str = "RDCLAK5uy_kmPRjHDECIcuVwnKsx2Ng7fyNgFKWNJFs";

    #[test]
    fn every_kind_of_video_link_plays_its_video() {
        let links = [
            format!("https://www.youtube.com/watch?v={V}"),
            format!("http://youtube.com/watch?v={V}"),
            format!("youtube.com/watch?v={V}"),
            format!("www.youtube.com/watch?v={V}"),
            format!("HTTPS://WWW.YOUTUBE.COM/watch?v={V}"),
            format!("https://m.youtube.com/watch?v={V}&feature=share"),
            format!("https://www.youtube.com/watch?feature=share&v={V}&t=42s"),
            format!("https://www.youtube.com/watch?v={V}#t=1m"),
            format!("https://music.youtube.com/watch?v={V}&si=abc"),
            format!("https://youtu.be/{V}"),
            format!("youtu.be/{V}?si=Xyz_123&t=5"),
            format!("https://www.youtube.com/shorts/{V}"),
            format!("https://youtube.com/shorts/{V}?feature=share"),
            format!("https://www.youtube.com/live/{V}?si=abc"),
            format!("https://www.youtube.com/embed/{V}?autoplay=1"),
            format!("https://www.youtube-nocookie.com/embed/{V}"),
            format!("https://www.youtube.com/v/{V}"),
            format!("https://www.youtube.com:443/watch?v={V}"),
            format!("https://www.youtube.com./watch?v={V}"),
            format!("  https://youtu.be/{V}  "),
        ];
        for link in links {
            assert_eq!(target(&link), video(V), "{link}");
        }
    }

    #[test]
    fn every_kind_of_list_link_lists_it() {
        let album = "OLAK5uy_kUrMOWwVM1MZ3h7yrHQSRpo7AAvhdqmLo";
        let music_album = Target::List("https://music.youtube.com/browse/MPREb_4pL8gzRtw1p".into());
        let radio = format!("RDAMVM{V}");
        let cases = [
            ("a playlist's id", PL.to_string(), playlist(PL)),
            (
                "an id with spaces round it",
                format!("  {PL} "),
                playlist(PL),
            ),
            (
                "a playlist's link",
                format!("https://www.youtube.com/playlist?list={PL}"),
                playlist(PL),
            ),
            (
                "a video's link in a playlist",
                format!("https://youtube.com/watch?v={V}&list={PL}&index=3"),
                playlist(PL),
            ),
            (
                "a short link in a playlist",
                format!("https://youtu.be/{V}?si=abc&list={PL}"),
                playlist(PL),
            ),
            (
                "an embedded playlist",
                format!("https://www.youtube.com/embed/videoseries?list={PL}"),
                playlist(PL),
            ),
            (
                "an older, shorter id",
                "PL8F6B0753B2CCA128".into(),
                playlist("PL8F6B0753B2CCA128"),
            ),
            (
                "a channel's uploads",
                "UUuAXFkgsw1L7xaCfnd5JJOw".into(),
                playlist("UUuAXFkgsw1L7xaCfnd5JJOw"),
            ),
            ("an album", album.into(), playlist(album)),
            ("a video's mix", format!("RD{V}"), mix(V, &format!("RD{V}"))),
            (
                "a mix from its link",
                format!("https://www.youtube.com/watch?v={V}&list=RDEMhe2CzJbrZDT8Ufb4hq9Q2g"),
                mix(V, "RDEMhe2CzJbrZDT8Ufb4hq9Q2g"),
            ),
            (
                "a YouTube Music playlist",
                format!("https://music.youtube.com/playlist?list={MUSIC}"),
                playlist(MUSIC),
            ),
            (
                "a YouTube Music playlist's id",
                MUSIC.into(),
                playlist(MUSIC),
            ),
            (
                "a YouTube Music song in a playlist",
                format!("https://music.youtube.com/watch?v={V}&list={PL}"),
                playlist(PL),
            ),
            (
                "a YouTube Music playlist's page",
                format!("https://music.youtube.com/browse/VL{PL}"),
                playlist(PL),
            ),
            (
                "an id as YouTube Music writes it",
                format!("VL{PL}"),
                playlist(PL),
            ),
            (
                "a YouTube Music album's page",
                "https://music.youtube.com/browse/MPREb_4pL8gzRtw1p?si=x".into(),
                music_album.clone(),
            ),
            (
                "a YouTube Music album's page id",
                "MPREb_4pL8gzRtw1p".into(),
                music_album,
            ),
            (
                "a YouTube Music song's radio",
                format!("https://music.youtube.com/watch?v={V}&list={radio}"),
                mix(V, &radio),
            ),
            (
                "a YouTube Music song's radio by its id",
                radio.clone(),
                mix(V, &radio),
            ),
        ];
        for (name, query, want) in cases {
            assert_eq!(target(&query), want, "{name}");
        }
    }

    #[test]
    fn channel_links_list_the_channel_s_videos() {
        let cases = [
            (
                format!("https://www.youtube.com/channel/{UC}"),
                videos(&format!("channel/{UC}")),
            ),
            (
                format!("https://music.youtube.com/channel/{UC}"),
                videos(&format!("channel/{UC}")),
            ),
            (
                format!("https://www.youtube.com/channel/{UC}/featured"),
                videos(&format!("channel/{UC}")),
            ),
            (UC.to_string(), videos(&format!("channel/{UC}"))),
            ("https://www.youtube.com/@NatGeo".into(), videos("@NatGeo")),
            (
                "youtube.com/@nat.geo-wild_1/videos".into(),
                videos("@nat.geo-wild_1"),
            ),
            (
                "https://www.youtube.com/@NatGeo/shorts".into(),
                Target::List("https://www.youtube.com/@NatGeo/shorts".into()),
            ),
            (
                "https://www.youtube.com/@NatGeo/streams".into(),
                Target::List("https://www.youtube.com/@NatGeo/streams".into()),
            ),
            ("@NatGeo".into(), videos("@NatGeo")),
            (
                "https://www.youtube.com/c/NatGeo".into(),
                videos("c/NatGeo"),
            ),
            (
                "https://www.youtube.com/user/NationalGeographic".into(),
                videos("user/NationalGeographic"),
            ),
            (
                "https://www.youtube.com/@%E3%83%9A%E3%83%B3".into(),
                videos("@%E3%83%9A%E3%83%B3"),
            ),
            (
                "https://www.youtube.com/@ペン".into(),
                videos("@%E3%83%9A%E3%83%B3"),
            ),
        ];
        for (query, want) in cases {
            assert_eq!(target(&query), want, "{query}");
        }
    }

    #[test]
    fn a_search_on_youtube_s_site_is_searched_here() {
        let link = "https://www.youtube.com/results?search_query=emperor+penguins%21";
        assert_eq!(target(link), Target::Search("emperor penguins!".into()));
    }

    #[test]
    fn words_are_searched_and_links_that_are_not_youtube_s_are_not_opened() {
        let cases = [
            (
                "a search",
                "emperor penguins",
                Target::Search("emperor penguins".into()),
            ),
            (
                "a word that starts like an id",
                "PLAYSTATIONGAMES18",
                Target::Search("PLAYSTATIONGAMES18".into()),
            ),
            (
                "an eleven-letter word",
                "penguinsfun",
                Target::Search("penguinsfun".into()),
            ),
            (
                "a site's name in words",
                "youtube.com tutorial",
                Target::Search("youtube.com tutorial".into()),
            ),
            (
                "another site without its scheme",
                "example.com/watch?v=dQw4w9WgXcQ",
                Target::Search("example.com/watch?v=dQw4w9WgXcQ".into()),
            ),
            (
                "another site",
                "https://example.com/watch?v=dQw4w9WgXcQ",
                Target::Unopenable(NOT_YOUTUBE),
            ),
            (
                "a look-alike site",
                "https://youtube.com.example.com/watch?v=dQw4w9WgXcQ",
                Target::Unopenable(NOT_YOUTUBE),
            ),
            (
                "a site ending like YouTube's",
                "https://notyoutube.com/watch?v=dQw4w9WgXcQ",
                Target::Unopenable(NOT_YOUTUBE),
            ),
            (
                "YouTube's name before another host",
                "https://youtube.com@example.com/watch?v=dQw4w9WgXcQ",
                Target::Unopenable(NOT_YOUTUBE),
            ),
            (
                "a file",
                "file:///etc/passwd",
                Target::Search("file:///etc/passwd".into()),
            ),
            (
                "the home page",
                "https://www.youtube.com/",
                Target::Unopenable(UNKNOWN),
            ),
            (
                "a watch page without a video",
                "https://www.youtube.com/watch?v=",
                Target::Unopenable(NO_VIDEO),
            ),
            (
                "a playlist page without a playlist",
                "https://www.youtube.com/playlist?list=",
                Target::Unopenable(NO_PLAYLIST),
            ),
            (
                "a mix without its video",
                "https://www.youtube.com/playlist?list=RDEMhe2CzJbrZDT8Ufb4hq9Q2g",
                Target::Unopenable(NO_PLAYLIST),
            ),
            (
                "an artist's page by an unfit name",
                "https://www.youtube.com/@a/b%22c",
                videos("@a"),
            ),
        ];
        for (name, query, want) in cases {
            assert_eq!(target(query), want, "{name}");
        }
    }

    #[test]
    fn nothing_but_checked_ids_reaches_an_address() {
        // Each tries to slip something past the id into the address yt-dlp is given.
        let attempts = [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ%26list%3DPLx",
            "https://www.youtube.com/watch?v=dQw4w9WgXc&rm",
            "https://www.youtube.com/watch?v=--exec=rm",
            "https://youtu.be/dQw4w9WgXcQ;rm",
            "https://youtu.be/$(reboot)ab",
            "https://www.youtube.com/playlist?list=PL$(id)",
            "https://www.youtube.com/playlist?list=PL%0Aevil",
            "https://www.youtube.com/playlist?list=PL'x'",
            "https://www.youtube.com/channel/UC$(reboot)aaaaaaaaaaaaaaaa",
            "https://www.youtube.com/@x%20y",
            "https://www.youtube.com/@x%2Fy",
            "https://www.youtube.com/@x%22y",
            "https://www.youtube.com/@x%0Ay",
            "https://www.youtube.com/@%ZZ",
            "https://www.youtube.com/c/a'b",
            "https://www.youtube.com/@`id`",
        ];
        for attempt in attempts {
            match target(attempt) {
                Target::Video(address) | Target::List(address) => {
                    let after = address.strip_prefix("https://").unwrap_or("");
                    assert!(
                        after
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || "./?=&-_%@".contains(c)),
                        "{attempt} gave {address}"
                    );
                    assert!(
                        !address.contains("%0A")
                            && !address.contains("%22")
                            && !address.contains("%2F"),
                        "{attempt} gave {address}"
                    );
                }
                Target::Search(_) | Target::Unopenable(_) => {}
            }
        }
    }

    #[test]
    fn pasted_text_becomes_one_clean_line() {
        assert_eq!(clean("  https://youtu.be/x\r\n"), "https://youtu.be/x");
        assert_eq!(clean("two\nlines\there"), "two lines here");
        assert_eq!(clean("bell\u{7}and\u{1b}[31mescape"), "bell and [31mescape");
        assert_eq!(clean("\u{0}"), "");
    }
}
