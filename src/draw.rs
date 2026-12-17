//! Drawing PengTube's screen: shapes, pictures and text on a canvas the size of the phone's screen.
//! The phone shows its screen stretched sideways, so text and rounded corners are drawn narrower
//! than they are tall, by [`SQUEEZE`], to look right on the phone.

use std::sync::OnceLock;

use fontdue::{Font, FontSettings};

use crate::art::Art;

/// How much narrower than tall a shape is drawn to look round on the phone: its icons are 75 wide
/// and 85 tall on the screen.
pub const SQUEEZE: f32 = 75.0 / 85.0;

/// A rectangle on the canvas: left, top, width, height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The fonts, DejaVu Sans, built into PengTube.
pub fn regular() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| load(include_bytes!("../fonts/DejaVuSans.ttf")))
}

pub fn bold() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| load(include_bytes!("../fonts/DejaVuSans-Bold.ttf")))
}

fn load(bytes: &[u8]) -> Font {
    Font::from_bytes(bytes, FontSettings::default()).expect("the built-in font reads")
}

/// A canvas of `width` × `height`, filled with `colour`.
pub fn canvas(width: u32, height: u32, colour: [u8; 4]) -> Art {
    Art {
        width,
        height,
        rgba: colour.repeat((width * height) as usize),
    }
}

/// Lays `colour` over the pixel at `(x, y)` by `cover`, 0 to 1; outside the canvas, nothing.
fn blend(canvas: &mut Art, x: i64, y: i64, colour: [u8; 4], cover: f32) {
    if x < 0 || y < 0 || x >= i64::from(canvas.width) || y >= i64::from(canvas.height) {
        return;
    }
    let at = ((y as u32 * canvas.width + x as u32) * 4) as usize;
    blend_pixel(&mut canvas.rgba[at..at + 4], colour, cover);
}

/// Lays `colour` over `pixel` by `cover`, 0 to 1.
fn blend_pixel(pixel: &mut [u8], colour: [u8; 4], cover: f32) {
    let alpha = cover.clamp(0.0, 1.0) * f32::from(colour[3]) / 255.0;
    if alpha <= 0.0 {
        return;
    }
    if alpha >= 1.0 {
        pixel.copy_from_slice(&colour);
        return;
    }
    for c in 0..3 {
        let mixed = f32::from(pixel[c]) * (1.0 - alpha) + f32::from(colour[c]) * alpha;
        pixel[c] = mixed.round() as u8;
    }
    pixel[3] = pixel[3].max((alpha * 255.0).round() as u8);
}

/// How much of the pixel at `(x, y)` a rounded rectangle covers, its corners `radius` tall and
/// `radius * SQUEEZE` wide.
fn rounded_cover(rect: Rect, radius: f32, x: f32, y: f32) -> f32 {
    let (cx, cy) = (x + 0.5, y + 0.5);
    let (rx, ry) = (radius * SQUEEZE, radius);
    // Distance outside the rectangle shrunk by the corners, in the corners' own measure.
    let dx = (rect.x + rx - cx)
        .max(cx - (rect.x + rect.width - rx))
        .max(0.0)
        / rx.max(0.001);
    let dy = (rect.y + ry - cy)
        .max(cy - (rect.y + rect.height - ry))
        .max(0.0)
        / ry.max(0.001);
    if cx < rect.x - 1.0 || cx > rect.x + rect.width + 1.0 {
        return 0.0;
    }
    if cy < rect.y - 1.0 || cy > rect.y + rect.height + 1.0 {
        return 0.0;
    }
    let edge = if radius > 0.0 {
        ((dx * dx + dy * dy).sqrt() - 1.0) * ry
    } else {
        0.0
    };
    let inside_x = (cx - rect.x).min(rect.x + rect.width - cx) + 0.5;
    let inside_y = (cy - rect.y).min(rect.y + rect.height - cy) + 0.5;
    (0.5 - edge).clamp(0.0, 1.0) * inside_x.clamp(0.0, 1.0) * inside_y.clamp(0.0, 1.0)
}

/// Fills a rounded rectangle.
pub fn fill(canvas: &mut Art, rect: Rect, radius: f32, colour: [u8; 4]) {
    let (x0, y0) = (rect.x.floor() as i64 - 1, rect.y.floor() as i64 - 1);
    let (x1, y1) = (
        (rect.x + rect.width).ceil() as i64 + 1,
        (rect.y + rect.height).ceil() as i64 + 1,
    );
    for y in y0..y1 {
        // Only the edges are worked out pixel by pixel: the middle of the row is all covered.
        let (start, end) = covered(rect, radius, y, (x0, x1)).unwrap_or((x1, x1));
        for x in (x0..start).chain(end..x1) {
            let cover = rounded_cover(rect, radius, x as f32, y as f32);
            blend(canvas, x, y, colour, cover);
        }
        for x in start..end {
            blend(canvas, x, y, colour, 1.0);
        }
    }
}

/// The pixels of row `y` within `(x0, x1)` that a rounded rectangle covers wholly, from the first
/// to past the last; `None` if none. A rounded rectangle has no dents, so they run unbroken.
fn covered(rect: Rect, radius: f32, y: i64, (x0, x1): (i64, i64)) -> Option<(i64, i64)> {
    let whole = |x: i64| rounded_cover(rect, radius, x as f32, y as f32) >= 1.0;
    let start = (x0..x1).find(|&x| whole(x))?;
    let end = (start..x1).rev().find(|&x| whole(x))? + 1;
    Some((start, end))
}

/// Draws the outline of a rounded rectangle, `width` thick inside its edge.
pub fn outline(canvas: &mut Art, rect: Rect, radius: f32, width: f32, colour: [u8; 4]) {
    let inner = Rect {
        x: rect.x + width * SQUEEZE,
        y: rect.y + width,
        width: rect.width - 2.0 * width * SQUEEZE,
        height: rect.height - 2.0 * width,
    };
    let inner_radius = (radius - width).max(0.0);
    let (x0, y0) = (rect.x.floor() as i64 - 1, rect.y.floor() as i64 - 1);
    let (x1, y1) = (
        (rect.x + rect.width).ceil() as i64 + 1,
        (rect.y + rect.height).ceil() as i64 + 1,
    );
    for y in y0..y1 {
        // Where the inside covers the pixel wholly, the outline does not reach.
        let (start, end) = covered(inner, inner_radius, y, (x0, x1)).unwrap_or((x1, x1));
        for x in (x0..start).chain(end..x1) {
            let (fx, fy) = (x as f32, y as f32);
            let cover =
                rounded_cover(rect, radius, fx, fy) - rounded_cover(inner, inner_radius, fx, fy);
            blend(canvas, x, y, colour, cover);
        }
    }
}

/// Lays `picture` with its top left at `(x, y)`, by its own alpha, keeping inside `clip`'s rows.
pub fn picture(canvas: &mut Art, picture: &Art, x: i64, y: i64, clip: (i64, i64)) {
    let (width, height) = (i64::from(canvas.width), i64::from(canvas.height));
    let (left, right) = (x.max(0), (x + i64::from(picture.width)).min(width));
    let top = y.max(clip.0).max(0);
    let bottom = (y + i64::from(picture.height)).min(clip.1).min(height);
    if left >= right {
        return;
    }
    let row = ((right - left) * 4) as usize;
    for cy in top..bottom {
        let from = (((cy - y) * i64::from(picture.width) + left - x) * 4) as usize;
        let to = ((cy * width + left) * 4) as usize;
        let pixels = picture.rgba[from..from + row].as_chunks::<4>().0;
        let under = canvas.rgba[to..to + row].as_chunks_mut::<4>().0;
        for (pixel, over) in under.iter_mut().zip(pixels) {
            // Most of a picture is solid, and simply takes the place of what is under it.
            match over[3] {
                255 => pixel.copy_from_slice(over),
                0 => {}
                a => blend_pixel(
                    pixel,
                    [over[0], over[1], over[2], 255],
                    f32::from(a) / 255.0,
                ),
            }
        }
    }
}

/// How wide `text` is drawn at `size` pixels tall.
pub fn width(font: &'static Font, size: f32, text: &str) -> f32 {
    text.chars()
        .map(|c| letter(font, c, size).advance)
        .sum::<f32>()
        * SQUEEZE
}

/// Draws `text` at `size` pixels tall from `x` along the baseline at `y`, keeping inside `clip`'s
/// rows.
pub fn text(
    canvas: &mut Art,
    font: &'static Font,
    size: f32,
    text: &str,
    (x, y): (f32, f32),
    colour: [u8; 4],
    clip: (i64, i64),
) {
    let mut pen = x;
    for c in text.chars() {
        let letter = letter(font, c, size);
        let left = pen + letter.xmin * SQUEEZE;
        let top = y - letter.height as f32 - letter.ymin;
        for gy in 0..letter.height {
            let cy = top as i64 + gy as i64;
            if cy < clip.0 || cy >= clip.1 {
                continue;
            }
            let row = &letter.cover[gy * letter.drawn..(gy + 1) * letter.drawn];
            for (dx, &cover) in row.iter().enumerate() {
                blend(canvas, left.round() as i64 + dx as i64, cy, colour, cover);
            }
        }
        pen += letter.advance * SQUEEZE;
    }
}

/// A letter as drawn, narrowed by [`SQUEEZE`]: how much of each pixel it covers, row by row.
struct Letter {
    xmin: f32,
    ymin: f32,
    height: usize,
    drawn: usize,
    advance: f32,
    cover: Vec<f32>,
}

/// `c` in `font` at `size`, drawn once and kept: the same few letters are drawn over and over.
fn letter(font: &'static Font, c: char, size: f32) -> std::sync::Arc<Letter> {
    type Letters = std::collections::HashMap<(usize, char, u32), std::sync::Arc<Letter>>;
    static LETTERS: std::sync::Mutex<Option<Letters>> = std::sync::Mutex::new(None);
    let key = (std::ptr::from_ref(font) as usize, c, size.to_bits());
    let mut letters = LETTERS.lock().unwrap_or_else(|e| e.into_inner());
    let letters = letters.get_or_insert_with(Letters::new);
    if let Some(letter) = letters.get(&key) {
        return std::sync::Arc::clone(letter);
    }
    let (metrics, coverage) = font.rasterize(c, size);
    let drawn = (metrics.width as f32 * SQUEEZE).ceil() as usize;
    let mut cover = Vec::with_capacity(drawn * metrics.height);
    for gy in 0..metrics.height {
        let row = &coverage[gy * metrics.width..(gy + 1) * metrics.width];
        for dx in 0..drawn {
            // Each drawn column takes the glyph's columns under it, by how much of each.
            let from = dx as f32 / SQUEEZE;
            let to = (dx + 1) as f32 / SQUEEZE;
            let mut sum = 0.0;
            let mut column = from.floor() as usize;
            while (column as f32) < to && column < metrics.width {
                let overlap = (to.min(column as f32 + 1.0) - from.max(column as f32)).max(0.0);
                sum += f32::from(row[column]) / 255.0 * overlap;
                column += 1;
            }
            cover.push(sum * SQUEEZE);
        }
    }
    let letter = std::sync::Arc::new(Letter {
        xmin: metrics.xmin as f32,
        ymin: metrics.ymin as f32,
        height: metrics.height,
        drawn,
        advance: metrics.advance_width,
        cover,
    });
    letters.insert(key, std::sync::Arc::clone(&letter));
    letter
}

/// `text` broken into at most `lines` lines no wider than `room`, the last one cut short with an
/// ellipsis if it does not all fit.
pub fn wrap(font: &'static Font, size: f32, text: &str, room: f32, lines: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let longer = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if width(font, size, &longer) <= room {
            line = longer;
            continue;
        }
        if !line.is_empty() {
            out.push(std::mem::take(&mut line));
        }
        line = word.to_string();
        if out.len() == lines {
            break;
        }
    }
    if !line.is_empty() && out.len() < lines {
        out.push(line);
    } else if out.len() == lines && !line.is_empty() {
        // More words than lines: the last line says so.
        let last = out.pop().unwrap_or_default();
        out.push(format!("{last}…"));
    }
    out.truncate(lines);
    for line in &mut out {
        if width(font, size, line) <= room {
            continue;
        }
        // Cut letters off the end until what is left and an ellipsis fit.
        let mut kept: String = line.trim_end_matches([' ', '…']).to_string();
        while !kept.is_empty() && width(font, size, &format!("{kept}…")) > room {
            kept.pop();
            kept.truncate(kept.trim_end().len());
        }
        *line = format!("{kept}…");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pixel of a canvas worked out one by one, as `cover` says.
    fn one_by_one(cover: impl Fn(f32, f32) -> f32, colour: [u8; 4]) -> Art {
        let mut canvas = canvas(64, 48, [40, 80, 120, 255]);
        for y in 0..48 {
            for x in 0..64 {
                blend(&mut canvas, x, y, colour, cover(x as f32, y as f32));
            }
        }
        canvas
    }

    #[test]
    fn shapes_are_drawn_as_if_every_pixel_were_worked_out() {
        let rect = |x, y, width, height| Rect {
            x,
            y,
            width,
            height,
        };
        let cases = [
            (
                "a pill",
                rect(4.0, 6.0, 50.0, 20.0),
                10.0,
                [250, 250, 250, 255],
            ),
            (
                "square corners",
                rect(3.5, 2.25, 40.0, 30.0),
                0.0,
                [255, 0, 51, 255],
            ),
            (
                "see-through",
                rect(8.0, 8.0, 30.0, 25.0),
                6.0,
                [0, 0, 0, 200],
            ),
            (
                "past the edges",
                rect(-10.0, 30.0, 90.0, 30.0),
                12.0,
                [9, 200, 9, 255],
            ),
        ];
        for (name, shape, radius, colour) in cases {
            let mut filled = canvas(64, 48, [40, 80, 120, 255]);
            fill(&mut filled, shape, radius, colour);
            let want = one_by_one(|x, y| rounded_cover(shape, radius, x, y), colour);
            assert!(filled.rgba == want.rgba, "{name}: filled");
            let mut outlined = canvas(64, 48, [40, 80, 120, 255]);
            outline(&mut outlined, shape, radius, 2.5, colour);
            let inner = Rect {
                x: shape.x + 2.5 * SQUEEZE,
                y: shape.y + 2.5,
                width: shape.width - 5.0 * SQUEEZE,
                height: shape.height - 5.0,
            };
            let ring = |x, y| {
                rounded_cover(shape, radius, x, y)
                    - rounded_cover(inner, (radius - 2.5).max(0.0), x, y)
            };
            assert!(
                outlined.rgba == one_by_one(ring, colour).rgba,
                "{name}: outlined"
            );
        }
    }

    #[test]
    fn a_picture_covers_what_is_under_it_by_its_own_alpha_inside_the_rows_given() {
        let under = [40, 80, 120, 255];
        let picture = Art {
            width: 3,
            height: 2,
            rgba: [[200, 10, 10, 255], [200, 10, 10, 0], [200, 10, 10, 128]]
                .repeat(2)
                .concat(),
        };
        let mut canvas = canvas(4, 4, under);
        self::picture(&mut canvas, &picture, 1, 1, (0, 2));
        let at = |x: i64, y: i64| canvas.at(x, y);
        let half = {
            let mut pixel = under;
            blend_pixel(&mut pixel, [200, 10, 10, 255], 128.0 / 255.0);
            pixel
        };
        let cases = [
            ("solid takes the place", at(1, 1), [200, 10, 10, 255]),
            ("clear leaves it", at(2, 1), under),
            ("half mixes", at(3, 1), half),
            ("outside its rows, nothing", at(1, 2), under),
            ("beside it, nothing", at(0, 1), under),
        ];
        for (name, got, want) in cases {
            assert_eq!(got, want, "{name}");
        }
        let mut below = self::canvas(4, 4, under);
        self::picture(&mut below, &picture, 1, 1, (2, 4));
        assert_eq!(below.at(1, 1), under, "above its rows, nothing");
        assert_eq!(below.at(1, 2), [200, 10, 10, 255], "in them, drawn");
        let mut edge = self::canvas(2, 2, under);
        self::picture(&mut edge, &picture, -2, -1, (-10, 10));
        assert_eq!(edge.at(0, 0), half, "cut off at the canvas's edges");
    }

    #[test]
    fn each_font_draws_its_own_letters() {
        let drawn = |font| {
            let mut canvas = canvas(40, 40, [0, 0, 0, 255]);
            text(&mut canvas, font, 30.0, "W", (2.0, 32.0), [255; 4], (0, 40));
            canvas.rgba
        };
        assert!(drawn(regular()) != drawn(bold()), "bold is bolder");
        assert_eq!(drawn(bold()), drawn(bold()), "and the same each time");
    }

    #[test]
    fn text_is_wrapped_into_the_room_given() {
        let font = regular();
        let room = width(font, 20.0, "a fairly long line");
        let cases = [
            ("fits on one line", "short words", 2, vec!["short words"]),
            (
                "breaks between words",
                "a fairly long line and then some",
                2,
                vec!["a fairly long line", "and then some"],
            ),
            (
                "the last line says there is more",
                "one two three four five six seven eight nine ten eleven twelve",
                1,
                vec!["one two three…"],
            ),
            ("nothing", "", 2, vec![]),
        ];
        for (name, text, lines, want) in cases {
            let got = wrap(font, 20.0, text, room, lines);
            assert_eq!(got, want, "{name}");
            for line in &got {
                assert!(
                    width(font, 20.0, line) <= room,
                    "{name}: {line} is too wide"
                );
            }
        }
    }

    #[test]
    fn a_word_longer_than_the_room_is_cut_short() {
        let font = regular();
        let room = width(font, 20.0, "abcdef");
        let got = wrap(font, 20.0, "abcdefghijklmnop", room, 2);
        assert_eq!(got.len(), 1);
        assert!(got[0].ends_with('…'));
        assert!(width(font, 20.0, &got[0]) <= room);
    }

    #[test]
    fn shapes_cover_what_they_should() {
        let rect = Rect {
            x: 10.0,
            y: 10.0,
            width: 40.0,
            height: 20.0,
        };
        let mut filled = canvas(64, 40, [0, 0, 0, 255]);
        fill(&mut filled, rect, 6.0, [255, 255, 255, 255]);
        let mut ring = canvas(64, 40, [0, 0, 0, 255]);
        outline(&mut ring, rect, 6.0, 2.0, [255, 255, 255, 255]);
        let red = |art: &Art, x, y| art.at(x, y)[0];
        let cases = [
            ("middle of the fill", red(&filled, 30, 20), 255),
            ("outside the fill", red(&filled, 5, 20), 0),
            ("rounded corner left out", red(&filled, 10, 10), 0),
            ("edge of the outline", red(&ring, 30, 10), 255),
            ("middle of the outline left out", red(&ring, 30, 20), 0),
        ];
        for (name, got, want) in cases {
            assert_eq!(got, want, "{name}");
        }
    }
}
