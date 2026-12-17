//! PengTube's icon as pixels: the player's own picture, or the built-in red play icon.

/// The icon's size on the phone's screen: the size of the title's own icons. The screen is
/// stretched when shown, so a circle drawn on a square canvas looks round there at this size.
pub const SIZE: (u32, u32) = (75, 85);

/// An RGBA picture, its alpha not premultiplied.
pub struct Art {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Art {
    /// The pixel at `(x, y)`, transparent outside the picture.
    pub fn at(&self, x: i64, y: i64) -> [u8; 4] {
        if x < 0 || y < 0 || x >= i64::from(self.width) || y >= i64::from(self.height) {
            return [0; 4];
        }
        let i = ((y * i64::from(self.width) + x) * 4) as usize;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }
}

/// PengTube's icon, sized for the phone's home screen. PengTube's own pictures are built into it,
/// so nothing beside it can change or lose them.
pub fn icon() -> Art {
    resize(&built_in(include_bytes!("../art/icon.png")), SIZE.0, SIZE.1)
}

/// The ring around PengTube's icon while it is selected.
pub fn ring() -> Art {
    built_in(include_bytes!("../art/ring.png"))
}

/// The pill under the icons that names PengTube while it is selected.
pub fn pill() -> Art {
    built_in(include_bytes!("../art/pill.png"))
}

fn built_in(png: &[u8]) -> Art {
    decode(png).expect("PengTube's own pictures are PNGs it reads")
}

/// Reads a PNG at its own size.
fn decode(png: &[u8]) -> Result<Art, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    // Palettes, grey and 16-bit channels come out as 8-bit RGB or RGBA.
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut pixels = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
    let rgba: Vec<u8> = match frame.color_type {
        png::ColorType::Rgba => pixels[..frame.buffer_size()].to_vec(),
        png::ColorType::Rgb => pixels[..frame.buffer_size()]
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => pixels[..frame.buffer_size()]
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => pixels[..frame.buffer_size()]
            .iter()
            .flat_map(|&v| [v, v, v, 255])
            .collect(),
        other => return Err(format!("unexpected colour type {other:?}")),
    };
    Ok(Art {
        width: frame.width,
        height: frame.height,
        rgba,
    })
}

/// `top` laid over `bottom` by its alpha, both centred on a canvas that holds them both.
pub fn over(top: &Art, bottom: &Art) -> Art {
    let (width, height) = (top.width.max(bottom.width), top.height.max(bottom.height));
    let offset = |art: &Art| {
        (
            i64::from((width - art.width) / 2),
            i64::from((height - art.height) / 2),
        )
    };
    let ((tx, ty), (bx, by)) = (offset(top), offset(bottom));
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..i64::from(height) {
        for x in 0..i64::from(width) {
            let [tr, tg, tb, ta] = top.at(x - tx, y - ty).map(u32::from);
            let [br, bg, bb, ba] = bottom.at(x - bx, y - by).map(u32::from);
            // Alpha is not premultiplied: weigh each colour by how much of it shows.
            let below = ba * (255 - ta) / 255;
            let alpha = ta + below;
            let colour =
                |t: u32, b: u32| (t * ta + b * below).checked_div(alpha).unwrap_or(0) as u8;
            rgba.extend_from_slice(&[colour(tr, br), colour(tg, bg), colour(tb, bb), alpha as u8]);
        }
    }
    Art {
        width,
        height,
        rgba,
    }
}

/// `source` at `width` x `height`: each pixel the average of the source pixels it covers (or the
/// nearest when growing), weighted by alpha so transparent pixels lend no colour.
pub fn resize(source: &Art, width: u32, height: u32) -> Art {
    let (sx, sy) = (
        source.width as f64 / width as f64,
        source.height as f64 / height as f64,
    );
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let (y0, y1) = span(y, sy);
        for x in 0..width {
            let (x0, x1) = span(x, sx);
            let mut sum = [0u64; 4];
            let mut count = 0u64;
            for v in y0..y1 {
                for u in x0..x1 {
                    let [r, g, b, a] = source.at(u, v).map(u64::from);
                    sum = [sum[0] + r * a, sum[1] + g * a, sum[2] + b * a, sum[3] + a];
                    count += 1;
                }
            }
            let alpha = sum[3];
            let colour = |c: u64| (c + alpha / 2).checked_div(alpha).unwrap_or(0) as u8;
            let a = ((alpha + count / 2) / count.max(1)) as u8;
            rgba.extend_from_slice(&[colour(sum[0]), colour(sum[1]), colour(sum[2]), a]);
        }
    }
    Art {
        width,
        height,
        rgba,
    }
}

/// The source pixels a destination pixel covers along one axis: at least one.
fn span(i: u32, scale: f64) -> (i64, i64) {
    let start = (f64::from(i) * scale).floor() as i64;
    let end = (f64::from(i + 1) * scale).ceil() as i64;
    (start, end.max(start + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn art(width: u32, height: u32, pixels: &[[u8; 4]]) -> Art {
        Art {
            width,
            height,
            rgba: pixels.concat(),
        }
    }

    #[test]
    fn pengtube_s_own_pictures_are_built_in_at_their_sizes() {
        let cases = [
            ("icon", icon(), SIZE),
            ("ring", ring(), (91, 101)),
            ("name pill", pill(), (269, 65)),
        ];
        for (name, art, (width, height)) in cases {
            assert_eq!((art.width, art.height), (width, height), "{name}");
            assert_eq!(art.rgba.len(), (width * height * 4) as usize, "{name}");
            assert!(art.rgba.chunks(4).any(|p| p[3] == 255), "{name} shows");
            assert!(
                art.rgba.chunks(4).any(|p| p[3] == 0),
                "{name} lets the phone through"
            );
        }
    }
    #[test]
    fn shrinking_averages_and_transparent_pixels_lend_no_colour() {
        let (red, clear_blue) = ([255, 0, 0, 255], [0, 0, 255, 0]);
        let cases = [
            ("all red", [red; 4], [255, 0, 0, 255]),
            (
                "half clear",
                [red, clear_blue, red, clear_blue],
                [255, 0, 0, 128],
            ),
            ("all clear", [clear_blue; 4], [0, 0, 0, 0]),
        ];
        for (name, pixels, want) in cases {
            assert_eq!(resize(&art(2, 2, &pixels), 1, 1).rgba, want, "{name}");
        }
    }

    #[test]
    fn a_picture_over_another_shows_through_where_it_is_clear() {
        let (red, blue, clear) = ([255, 0, 0, 255], [0, 0, 255, 255], [0, 0, 0, 0]);
        let top = art(1, 1, &[[0, 255, 0, 128]]);
        let cases = [
            (
                "opaque over opaque",
                art(1, 1, &[red]),
                art(1, 1, &[blue]),
                vec![red],
            ),
            (
                "clear over opaque",
                art(1, 1, &[clear]),
                art(1, 1, &[blue]),
                vec![blue],
            ),
            (
                "half over opaque",
                top,
                art(1, 1, &[red]),
                vec![[127, 128, 0, 255]],
            ),
            (
                "small over large",
                art(1, 1, &[red]),
                art(3, 1, &[blue; 3]),
                vec![blue, red, blue],
            ),
            (
                "large over small",
                art(3, 1, &[clear, red, clear]),
                art(1, 1, &[blue]),
                vec![clear, red, clear],
            ),
        ];
        for (name, top, bottom, want) in cases {
            assert_eq!(over(&top, &bottom).rgba, want.concat(), "{name}");
        }
    }

    #[test]
    fn growing_repeats_the_nearest_pixel() {
        let source = art(2, 1, &[[1, 2, 3, 255], [4, 5, 6, 255]]);
        let grown = resize(&source, 4, 1);
        assert_eq!(
            grown.rgba,
            [
                [1, 2, 3, 255],
                [1, 2, 3, 255],
                [4, 5, 6, 255],
                [4, 5, 6, 255]
            ]
            .concat()
        );
    }
}
