//! The phone's home screen: the points that tell it apart from the phone's other screens, the
//! title's icon grid and its selection ring, and the spot PengTube's icon goes to.

use pengvin_mod::screens::ScreenPoint;

#[cfg(test)]
use crate::art::Art;

/// The phone's screen, in pixels.
pub const SCREEN: (u32, u32) = (512, 1024);

/// The colour of the home screen's top-left icon, around the white symbol in its middle.
const HOME_COLOUR: [u8; 3] = [0x27, 0xb6, 0xd5];
/// The home screen shows when at least this many of the [`POINTS`] around that icon have its
/// colour: the symbol may cover a few of them.
pub const NEEDED: u32 = 5;
const POINTS: usize = 8;
/// How far out from the icon's centre the points lie, as a share of its radii: inside its edge.
const POINT_REACH: f32 = 0.85;
/// How far each channel may stray from the colour (the picture is not exactly the same each frame).
const TOLERANCE: u8 = 24;

/// The icon grid: the centre of the top-left icon and the distances between columns and rows. The
/// title shows [`ROWS`] rows of [`COLUMNS`]; PengTube's icon goes to the first spot of the next row.
const FIRST_ICON: (f32, f32) = (99.0, 373.0);
const COLUMN_STEP: f32 = 105.0;
const ROW_STEP: f32 = 117.0;
pub const ROWS: u8 = 3;
pub const COLUMNS: u8 = 4;
/// The icons are ellipses: half their width and half their height.
const ICON_RADII: (f32, f32) = (37.5, 42.5);
/// The white ring around the selected icon: its colour, the gap between it and the icon, and its
/// width.
#[cfg(test)]
const RING: [u8; 3] = [0xf9, 0xf9, 0xf9];
const RING_GAP: f32 = 4.0;
const RING_WIDTH: f32 = 2.5;
/// The centre of the pill under the icons that holds the selected app's name.
const PILL_CENTRE: (f32, f32) = (256.0, 885.0);
/// The centre of PengTube's spot.
const ICON_CENTRE: (f32, f32) = (FIRST_ICON.0, FIRST_ICON.1 + ROWS as f32 * ROW_STEP);

/// The region read back: the title's icons with their rings and a little around them.
/// `(x, y, width, height)`.
pub const READ: (u32, u32, u32, u32) = (44, 312, 424, 356);

/// The centre of the title's icon at `(row, column)`.
fn centre((row, column): (u8, u8)) -> (f32, f32) {
    (
        FIRST_ICON.0 + f32::from(column) * COLUMN_STEP,
        FIRST_ICON.1 + f32::from(row) * ROW_STEP,
    )
}

fn at(read: &[u8], x: f32, y: f32) -> Option<[u8; 4]> {
    let (rx, ry, rw, rh) = READ;
    let (x, y) = (x.floor(), y.floor());
    if x < rx as f32 || y < ry as f32 || x >= (rx + rw) as f32 || y >= (ry + rh) as f32 {
        return None;
    }
    let i = (((y as u32 - ry) * rw + (x as u32 - rx)) * 4) as usize;
    read.get(i..i + 4).map(|p| [p[0], p[1], p[2], p[3]])
}

/// The point at `reach` around an icon centred on `c`, `along` a turn from its right: `reach` is
/// pixels outside its edge, negative inside.
fn around(c: (f32, f32), along: f32, reach: f32) -> (f32, f32) {
    let angle = along * std::f32::consts::TAU;
    let (a, b) = ICON_RADII;
    (
        c.0 + angle.cos() * (a + reach),
        c.1 + angle.sin() * (b + reach),
    )
}

/// How far `(dx, dy)` from the centre of an ellipse with radii `(a, b)` lies outside its edge, in
/// pixels; negative inside. Close to the edge, which is where it is used.
fn beyond((dx, dy): (f32, f32), (a, b): (f32, f32)) -> f32 {
    let q = ((dx / a).powi(2) + (dy / b).powi(2)).sqrt();
    let slope = ((dx / (a * a)).powi(2) + (dy / (b * b)).powi(2)).sqrt() / q.max(f32::EPSILON);
    (q - 1.0) / slope.max(f32::EPSILON)
}

/// Whether a read shows the home screen, by the rule PengVIn applies on the card to [`points`].
pub fn is_home(read: &[u8]) -> bool {
    let hits = points()
        .iter()
        .filter(|p| {
            at(read, p.x as f32, p.y as f32)
                .is_some_and(|got| (0..3).all(|c| got[c].abs_diff(p.colour[c]) <= p.tolerance))
        })
        .count();
    hits as u32 >= NEEDED
}

/// How many of [`RING_SAMPLES`] rays out from each of the title's icons cross white where its ring
/// would be, row by row. Each ray looks over a band a few pixels either side of the ring, so an icon
/// or a ring a little off the grid is still seen.
pub fn ring_hits(read: &[u8]) -> [[u8; COLUMNS as usize]; ROWS as usize] {
    let (from, to) = (RING_GAP - 2.5, RING_GAP + RING_WIDTH + 3.0);
    let mut hits = [[0; COLUMNS as usize]; ROWS as usize];
    for (row, line) in hits.iter_mut().enumerate() {
        for (column, count) in line.iter_mut().enumerate() {
            let c = centre((row as u8, column as u8));
            *count = (0..RING_SAMPLES)
                .filter(|&k| {
                    let along = k as f32 / RING_SAMPLES as f32;
                    let steps = ((to - from) * 2.0) as usize;
                    (0..=steps).any(|step| {
                        let (x, y) = around(c, along, from + step as f32 * 0.5);
                        at(read, x, y).is_some_and(|p| p[..3].iter().all(|&v| v >= 200))
                    })
                })
                .count() as u8;
        }
    }
    hits
}

const RING_SAMPLES: usize = 12;

/// The title's icon with the white ring around it, as `(row, column)`, if a read shows one.
pub fn selected(read: &[u8]) -> Option<(u8, u8)> {
    let hits = ring_hits(read);
    (0..ROWS)
        .flat_map(|row| (0..COLUMNS).map(move |column| (row, column)))
        .map(|(row, column)| (hits[row as usize][column as usize], (row, column)))
        .filter(|&(count, _)| usize::from(count) >= RING_SAMPLES * 2 / 3)
        .max_by_key(|&(count, _)| count)
        .map(|(_, spot)| spot)
}

/// The points around the home screen's top-left icon, inside its edge, with the icon's colour.
pub fn points() -> Vec<ScreenPoint> {
    let (a, b) = ICON_RADII;
    (0..POINTS)
        .map(|k| {
            let angle = k as f32 * std::f32::consts::TAU / POINTS as f32;
            ScreenPoint {
                x: (FIRST_ICON.0 + angle.cos() * a * POINT_REACH).round() as u32,
                y: (FIRST_ICON.1 + angle.sin() * b * POINT_REACH).round() as u32,
                colour: HOME_COLOUR,
                tolerance: TOLERANCE,
            }
        })
        .collect()
}

/// Where a picture of `width` x `height` goes, centred on PengTube's spot: `(x, y, width, height)`.
pub fn icon_rect(width: u32, height: u32) -> (u32, u32, u32, u32) {
    let x = (ICON_CENTRE.0 - width as f32 / 2.0).round() as u32;
    let y = (ICON_CENTRE.1 - height as f32 / 2.0).round() as u32;
    (x, y, width, height)
}

/// Where a name pill of `width` x `height` goes, centred on the title's: `(x, y, width, height)`.
pub fn pill_rect(width: u32, height: u32) -> (u32, u32, u32, u32) {
    let x = (PILL_CENTRE.0 - width as f32 / 2.0).round().max(0.0) as u32;
    let y = (PILL_CENTRE.1 - height as f32 / 2.0).round().max(0.0) as u32;
    (x, y, width, height)
}

/// The title's white ring around a selected icon, on a canvas just big enough for it.
#[cfg(test)]
pub fn ring() -> Art {
    let margin = (RING_GAP + RING_WIDTH + 1.0).ceil();
    let width = (2.0 * (ICON_RADII.0 + margin)).ceil() as u32;
    let height = (2.0 * (ICON_RADII.1 + margin)).ceil() as u32;
    let (a, b) = ICON_RADII;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let (dx, dy) = (
                x as f32 + 0.5 - width as f32 / 2.0,
                y as f32 + 0.5 - height as f32 / 2.0,
            );
            let off = beyond((dx, dy), (a, b)) - RING_GAP - RING_WIDTH / 2.0;
            let cover = (RING_WIDTH / 2.0 - off.abs() + 0.5).clamp(0.0, 1.0);
            let [r, g, b] = RING;
            rgba.extend_from_slice(&[r, g, b, (cover * 255.0).round() as u8]);
        }
    }
    Art {
        width,
        height,
        rgba,
    }
}

/// Pixels to lay over the ring bands of every icon in the row of `spot`, the icon the title's
/// ring is around in `read`. `(rect, rgba)`. Around the other icons the band is the read itself,
/// which shows them without a ring, so the title's ring stays hidden while it moves along the row.
/// Around `spot`, each of many rays out from the icon finds where the ring starts and ends on it,
/// and the cover runs across that span from the picture just inside the ring to the picture just
/// outside it, so a ring a little off the grid is covered all the same.
pub fn cover(read: &[u8], spot: (u8, u8)) -> ((u32, u32, u32, u32), Vec<u8>) {
    const RAYS: usize = 720;
    let c = centre(spot);
    let (from, to) = (RING_GAP - 3.0, RING_GAP + RING_WIDTH + 4.0);
    let rays: Vec<_> = (0..RAYS)
        .map(|k| ring_span(read, c, k as f32 / RAYS as f32, (from, to)))
        .collect();
    let (a, b) = ICON_RADII;
    let reach = to + 3.0;
    let (first, last) = (centre((spot.0, 0)), centre((spot.0, COLUMNS - 1)));
    let x0 = (first.0 - a - reach).floor();
    let y0 = (first.1 - b - reach).floor();
    let width = (last.0 + a + reach).ceil() as u32 - x0 as u32;
    let height = (2.0 * (b + reach)).ceil() as u32;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let (px, py) = (x0 + x as f32 + 0.5, y0 + y as f32 + 0.5);
            let column = ((px - FIRST_ICON.0) / COLUMN_STEP)
                .round()
                .clamp(0.0, f32::from(COLUMNS - 1));
            let here = (spot.0, column as u8);
            let c = centre(here);
            let (dx, dy) = (px - c.0, py - c.1);
            let off = beyond((dx, dy), (a, b));
            if here != spot {
                let band = (1.0..=to).contains(&off);
                let pixel = at(read, px, py).filter(|_| band).unwrap_or([0; 4]);
                rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], if band { 255 } else { 0 }]);
                continue;
            }
            let along = (dy / (b + off)).atan2(dx / (a + off)) / std::f32::consts::TAU;
            let k = (along.rem_euclid(1.0) * RAYS as f32).round() as usize % RAYS;
            let Some((start, end, inner, outer)) = rays[k] else {
                rgba.extend_from_slice(&[0; 4]);
                continue;
            };
            let cover = ((off - start).min(end - off) + 1.0).clamp(0.0, 1.0);
            let t = ((off - start) / (end - start).max(0.5)).clamp(0.0, 1.0);
            let mix = |i: usize| {
                (f32::from(inner[i]) * (1.0 - t) + f32::from(outer[i]) * t).round() as u8
            };
            rgba.extend_from_slice(&[mix(0), mix(1), mix(2), (cover * 255.0).round() as u8]);
        }
    }
    ((x0 as u32, y0 as u32, width, height), rgba)
}

/// Where the ring lies on the ray `along` a turn around the icon centred on `c`, searched over
/// `band` pixels outside its edge: the span to cover, with a pixel to spare either side, and the
/// picture just inside and just outside it. `None` where the ray finds no ring.
fn ring_span(
    read: &[u8],
    c: (f32, f32),
    along: f32,
    (from, to): (f32, f32),
) -> Option<(f32, f32, [u8; 4], [u8; 4])> {
    let sample = |reach| {
        let (x, y) = around(c, along, reach);
        at(read, x, y)
    };
    let light = |p: [u8; 4]| u16::from(p[0]) + u16::from(p[1]) + u16::from(p[2]);
    let base = light(sample(from)?).max(light(sample(to)?));
    let steps = ((to - from) * 2.0) as usize;
    let bright = (0..=steps)
        .map(|i| from + i as f32 * 0.5)
        .filter(|&r| sample(r).is_some_and(|p| light(p) > base + 90));
    let (mut first, mut last) = (None, None);
    for r in bright {
        first.get_or_insert(r);
        last = Some(r);
    }
    let (first, last) = (first?, last?);
    Some((
        first - 1.0,
        last + 1.0,
        sample(first - 2.0)?,
        sample(last + 2.0)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where `(x, y)` lies in the top-left icon: 0 at its centre, 1 on its edge.
    fn reach(x: f32, y: f32) -> f32 {
        let (dx, dy) = (x - FIRST_ICON.0, y - FIRST_ICON.1);
        ((dx / ICON_RADII.0).powi(2) + (dy / ICON_RADII.1).powi(2)).sqrt()
    }

    /// The read region with each pixel's colour from `picture(x, y)`, in screen pixels.
    fn region(picture: &dyn Fn(f32, f32) -> [u8; 3]) -> Vec<u8> {
        let (rx, ry, rw, rh) = READ;
        let mut out = Vec::new();
        for y in ry..ry + rh {
            for x in rx..rx + rw {
                let [r, g, b] = picture(x as f32 + 0.5, y as f32 + 0.5);
                out.extend_from_slice(&[r, g, b, 255]);
            }
        }
        out
    }

    fn shows(picture: &dyn Fn(f32, f32) -> [u8; 3]) -> bool {
        is_home(&region(picture))
    }

    const BACKGROUND: [u8; 3] = [82, 56, 70];

    /// How far `(x, y)` lies outside the icon at `spot`, in pixels; negative inside.
    fn outside(spot: (u8, u8), x: f32, y: f32) -> f32 {
        let c = centre(spot);
        beyond((x - c.0, y - c.1), ICON_RADII)
    }

    /// The home screen's grid on the background, with the title's ring around `ring`.
    fn grid(ring: Option<(u8, u8)>) -> impl Fn(f32, f32) -> [u8; 3] {
        grid_off(ring, (0.0, 0.0))
    }

    /// As [`grid`], with the selected icon and its ring `shift` pixels off the grid.
    fn grid_off(ring: Option<(u8, u8)>, shift: (f32, f32)) -> impl Fn(f32, f32) -> [u8; 3] {
        move |x, y| {
            let spots = (0..ROWS).flat_map(|r| (0..COLUMNS).map(move |c| (r, c)));
            for spot in spots {
                let (sx, sy) = if ring == Some(spot) {
                    shift
                } else {
                    (0.0, 0.0)
                };
                let off = outside(spot, x - sx, y - sy);
                if off < 0.0 {
                    return HOME_COLOUR;
                }
                if ring == Some(spot) && (RING_GAP..RING_GAP + RING_WIDTH).contains(&off) {
                    return RING;
                }
            }
            BACKGROUND
        }
    }

    #[test]
    fn the_home_screen_is_known_by_its_first_icon_s_colour_around_its_symbol() {
        let [r, g, b] = HOME_COLOUR;
        let (white, dark) = ([255; 3], [20; 3]);
        let icon = |inside: [u8; 3], symbol: fn(f32, f32) -> bool| {
            move |x: f32, y: f32| match reach(x, y) {
                d if d >= 1.0 => dark,
                _ if symbol(x, y) => white,
                _ => inside,
            }
        };
        let cases: [(&str, Box<dyn Fn(f32, f32) -> [u8; 3]>, bool); 6] = [
            (
                "a symbol in the middle",
                Box::new(icon([r, g, b], |x, y| reach(x, y) < 0.6)),
                true,
            ),
            (
                "near the colour",
                Box::new(icon([r + 20, g - 20, b], |x, y| reach(x, y) < 0.6)),
                true,
            ),
            (
                "a symbol over three points",
                Box::new(icon([r, g, b], |x, _| x > FIRST_ICON.0 + 20.0)),
                true,
            ),
            (
                "a symbol over half the icon",
                Box::new(icon([r, g, b], |x, _| x > FIRST_ICON.0 - 1.0)),
                false,
            ),
            (
                "another colour",
                Box::new(icon([200, 40, 40], |_, _| false)),
                false,
            ),
            ("a blank screen", Box::new(move |_, _| white), false),
        ];
        for (name, picture, home) in cases {
            assert_eq!(shows(&*picture), home, "{name}");
        }
    }

    #[test]
    fn the_title_s_selection_is_the_icon_with_the_ring_around_it() {
        let cases = [
            ("the first icon", Some((0, 0))),
            ("inside the grid", Some((1, 2))),
            ("the last icon", Some((2, 3))),
            ("no ring", None),
        ];
        for (name, ring) in cases {
            let read = region(&grid(ring));
            assert!(is_home(&read), "{name}: the home screen");
            assert_eq!(selected(&read), ring, "{name}");
        }
        let shifts = [
            (2.0, 0.0),
            (-2.0, 0.0),
            (0.0, 2.0),
            (0.0, -2.0),
            (1.5, -1.5),
        ];
        for shift in shifts {
            let read = region(&grid_off(Some((2, 0)), shift));
            assert_eq!(
                selected(&read),
                Some((2, 0)),
                "an icon and ring {shift:?} off the grid"
            );
        }
    }

    #[test]
    fn the_cover_hides_the_title_s_ring_wherever_it_goes_along_the_row_and_leaves_the_icons() {
        let spot = (1, 2);
        let [r, g, b] = BACKGROUND;
        let shifts = [(0.0, 0.0), (2.0, 0.0), (-2.0, 1.0), (0.0, -2.0)];
        for shift in shifts {
            let picture = grid_off(Some(spot), shift);
            let read = region(&picture);
            let ((x0, y0, width, height), rgba) = cover(&read, spot);
            let mut ring = 0;
            for y in 0..height {
                for x in 0..width {
                    let (sx, sy) = (x0 as f32 + x as f32 + 0.5, y0 as f32 + y as f32 + 0.5);
                    let i = ((y * width + x) * 4) as usize;
                    let laid = [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]];
                    let under = picture(sx, sy);
                    let column = ((sx - FIRST_ICON.0) / COLUMN_STEP).round() as u8;
                    let off = outside((spot.0, column), sx, sy);
                    if under == RING {
                        ring += 1;
                        assert_eq!(laid, [r, g, b, 255], "{shift:?}: on the ring at {sx}, {sy}");
                    } else if under == HOME_COLOUR {
                        assert_eq!(laid[3], 0, "{shift:?}: on the icon at {sx}, {sy}");
                    } else if column != spot.1 && (2.0..RING_GAP + RING_WIDTH + 3.0).contains(&off)
                    {
                        let [r, g, b] = under;
                        assert_eq!(laid, [r, g, b, 255], "{shift:?}: around icon {column}");
                    }
                }
            }
            assert!(ring > 400, "{shift:?}: the ring was drawn");
        }
    }

    #[test]
    fn the_selected_icon_has_the_white_ring_around_it() {
        let art = Art {
            width: 75,
            height: 85,
            rgba: [1, 2, 3, 255].repeat(75 * 85),
        };
        let ringed = crate::art::over(&art, &ring());
        let (cx, cy) = (i64::from(ringed.width / 2), i64::from(ringed.height / 2));
        let ring = (RING_GAP + RING_WIDTH / 2.0) as i64;
        let [r, g, b] = RING;
        let cases = [
            ("the middle", (cx, cy), [1, 2, 3, 255]),
            (
                "on the ring above",
                (cx, cy - 42 - ring - 1),
                [r, g, b, 255],
            ),
            (
                "on the ring to the right",
                (cx + 37 + ring, cy),
                [r, g, b, 255],
            ),
            ("in the gap", (cx, cy - 42 - 2), [0, 0, 0, 0]),
            ("the corner", (0, 0), [0, 0, 0, 0]),
        ];
        for (name, (x, y), want) in cases {
            assert_eq!(ringed.at(x, y), want, "{name}");
        }
    }

    #[test]
    fn the_name_pill_is_centred_on_the_title_s() {
        let cases = [
            ("even", (200, 40), (156, 865, 200, 40)),
            ("odd", (201, 41), (156, 865, 201, 41)),
            ("the screen's width", (512, 40), (0, 865, 512, 40)),
        ];
        for (name, (w, h), want) in cases {
            assert_eq!(pill_rect(w, h), want, "{name}");
        }
    }

    #[test]
    fn the_icon_is_centred_on_the_fourth_row_s_first_spot() {
        let cases = [
            ("the title's icon size", (75, 85), (62, 682, 75, 85)),
            ("an even size", (100, 100), (49, 674, 100, 100)),
        ];
        for (name, (w, h), want) in cases {
            assert_eq!(icon_rect(w, h), want, "{name}");
        }
    }
}
