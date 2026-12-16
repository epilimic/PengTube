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
    let alpha = cover.clamp(0.0, 1.0) * f32::from(colour[3]) / 255.0;
    if alpha <= 0.0 {
        return;
    }
    let at = ((y as u32 * canvas.width + x as u32) * 4) as usize;
    let pixel = &mut canvas.rgba[at..at + 4];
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
        for x in x0..x1 {
            let cover = rounded_cover(rect, radius, x as f32, y as f32);
            blend(canvas, x, y, colour, cover);
        }
    }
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
        for x in x0..x1 {
            let (fx, fy) = (x as f32, y as f32);
            let cover =
                rounded_cover(rect, radius, fx, fy) - rounded_cover(inner, inner_radius, fx, fy);
            blend(canvas, x, y, colour, cover);
        }
    }
}

/// Lays `picture` with its top left at `(x, y)`, by its own alpha, keeping inside `clip`'s rows.
pub fn picture(canvas: &mut Art, picture: &Art, x: i64, y: i64, clip: (i64, i64)) {
    for py in 0..i64::from(picture.height) {
        let cy = y + py;
        if cy < clip.0 || cy >= clip.1 {
            continue;
        }
        for px in 0..i64::from(picture.width) {
            let [r, g, b, a] = picture.at(px, py);
            blend(canvas, x + px, cy, [r, g, b, 255], f32::from(a) / 255.0);
        }
    }
}

/// How wide `text` is drawn at `size` pixels tall.
pub fn width(font: &Font, size: f32, text: &str) -> f32 {
    text.chars()
        .map(|c| font.metrics(c, size).advance_width)
        .sum::<f32>()
        * SQUEEZE
}

/// Draws `text` at `size` pixels tall from `x` along the baseline at `y`, keeping inside `clip`'s
/// rows.
pub fn text(
    canvas: &mut Art,
    font: &Font,
    size: f32,
    text: &str,
    (x, y): (f32, f32),
    colour: [u8; 4],
    clip: (i64, i64),
) {
    let mut pen = x;
    for c in text.chars() {
        let (metrics, coverage) = font.rasterize(c, size);
        let left = pen + metrics.xmin as f32 * SQUEEZE;
        let top = y - metrics.height as f32 - metrics.ymin as f32;
        let drawn = (metrics.width as f32 * SQUEEZE).ceil() as i64;
        for gy in 0..metrics.height {
            let cy = top as i64 + gy as i64;
            if cy < clip.0 || cy >= clip.1 {
                continue;
            }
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
                let cover = sum * SQUEEZE;
                blend(canvas, left.round() as i64 + dx, cy, colour, cover);
            }
        }
        pen += metrics.advance_width * SQUEEZE;
    }
}

/// `text` broken into at most `lines` lines no wider than `room`, the last one cut short with an
/// ellipsis if it does not all fit.
pub fn wrap(font: &Font, size: f32, text: &str, room: f32, lines: usize) -> Vec<String> {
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
