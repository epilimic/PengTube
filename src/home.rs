//! The phone's home screen: telling it apart from the phone's other screens, and drawing
//! PengTube's icon into its first free spot, over a region read back from the title's picture.

use crate::art::Art;

/// The phone's screen, in pixels.
pub const SCREEN: (u32, u32) = (512, 1024);

/// The region read back from the screen: it holds the home screen's top-left icon, which tells
/// the home screen apart, and the spot PengTube's icon goes to. `(x, y, width, height)`.
pub const READ: (u32, u32, u32, u32) = (40, 320, 120, 460);

/// The colour of the home screen's top-left icon, around the white symbol in its middle.
const HOME_COLOUR: [u8; 3] = [0x27, 0xb6, 0xd5];
/// The home screen shows when at least this many of the [`POINTS`] around that icon have its
/// colour: the symbol may cover a few of them.
const HOME_POINTS: usize = 5;
const POINTS: usize = 8;
/// How far out from the icon's centre the points lie, as a share of its radii: inside its edge.
const POINT_REACH: f32 = 0.85;
/// How far each channel may stray from the colour (the picture is not exactly the same each frame).
const TOLERANCE: u8 = 24;

/// The icon grid: the centre of the top-left icon and the distance between rows. PengTube's icon
/// goes to the first spot of the fourth row.
const FIRST_ICON: (f32, f32) = (99.0, 373.0);
const ROW_STEP: f32 = 117.0;
/// The icons are ellipses: half their width and half their height.
const ICON_RADII: (f32, f32) = (37.5, 42.5);

/// The region PengTube paints, around its icon: `(x, y, width, height)`.
pub const ICON_AREA: (u32, u32, u32, u32) = (49, 674, 100, 100);

fn at(read: &[u8], x: u32, y: u32) -> Option<[u8; 4]> {
    let (rx, ry, rw, rh) = READ;
    if x < rx || y < ry || x >= rx + rw || y >= ry + rh {
        return None;
    }
    let i = (((y - ry) * rw + (x - rx)) * 4) as usize;
    read.get(i..i + 4).map(|p| [p[0], p[1], p[2], p[3]])
}

/// How many of the points around the top-left icon have its colour, out of [`POINTS`].
pub fn home_points(read: &[u8]) -> usize {
    let (a, b) = ICON_RADII;
    (0..POINTS)
        .filter(|&k| {
            let angle = k as f32 * std::f32::consts::TAU / POINTS as f32;
            let x = FIRST_ICON.0 + angle.cos() * a * POINT_REACH;
            let y = FIRST_ICON.1 + angle.sin() * b * POINT_REACH;
            at(read, x.round() as u32, y.round() as u32)
                .is_some_and(|p| (0..3).all(|c| p[c].abs_diff(HOME_COLOUR[c]) <= TOLERANCE))
        })
        .count()
}

/// Whether the read region shows the home screen.
pub fn is_home(read: &[u8]) -> bool {
    home_points(read) >= HOME_POINTS
}

/// The centre of PengTube's spot: the first of the fourth row.
const ICON_CENTRE: (f32, f32) = (FIRST_ICON.0, FIRST_ICON.1 + 3.0 * ROW_STEP);

/// What the read region shows at [`ICON_AREA`], boiled down to a number that changes when it does:
/// the icon is blended over it, so it is painted again each time this changes.
pub fn under(read: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let (ax, ay, aw, ah) = ICON_AREA;
    let mut hasher = std::hash::DefaultHasher::new();
    for y in ay..ay + ah {
        for x in ax..ax + aw {
            at(read, x, y).hash(&mut hasher);
        }
    }
    hasher.finish()
}

/// The pixels to paint at [`ICON_AREA`]: `art`, centred on PengTube's spot, blended over what the
/// read region shows there.
pub fn icon(read: &[u8], art: &Art) -> Vec<u8> {
    let (ax, ay, aw, ah) = ICON_AREA;
    let left = (ICON_CENTRE.0 - art.width as f32 / 2.0).round() as i64;
    let top = (ICON_CENTRE.1 - art.height as f32 / 2.0).round() as i64;
    let mut out = Vec::with_capacity((aw * ah * 4) as usize);
    for y in ay..ay + ah {
        for x in ax..ax + aw {
            let under = at(read, x, y).unwrap_or([0, 0, 0, 255]);
            let [r, g, b, a] = art.at(i64::from(x) - left, i64::from(y) - top);
            let a = u32::from(a);
            let mix =
                |c: u8, u: u8| ((u32::from(c) * a + u32::from(u) * (255 - a) + 127) / 255) as u8;
            out.extend_from_slice(&[mix(r, under[0]), mix(g, under[1]), mix(b, under[2]), 255]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The read region with each pixel's colour from `paint(x, y)`, in screen pixels.
    fn region(paint: impl Fn(f32, f32) -> [u8; 4]) -> Vec<u8> {
        let (rx, ry, rw, rh) = READ;
        let mut out = Vec::new();
        for y in ry..ry + rh {
            for x in rx..rx + rw {
                out.extend_from_slice(&paint(x as f32 + 0.5, y as f32 + 0.5));
            }
        }
        out
    }

    /// Where `(x, y)` lies in the top-left icon: 0 at its centre, 1 on its edge.
    fn reach(x: f32, y: f32) -> f32 {
        let (dx, dy) = (x - FIRST_ICON.0, y - FIRST_ICON.1);
        ((dx / ICON_RADII.0).powi(2) + (dy / ICON_RADII.1).powi(2)).sqrt()
    }

    #[test]
    fn the_home_screen_is_known_by_its_first_icon_s_colour_around_its_symbol() {
        let [r, g, b] = HOME_COLOUR;
        let (blue, white, dark) = ([r, g, b, 255], [255; 4], [20, 20, 20, 255]);
        let near = [r + 20, g - 20, b, 255];
        let icon = |inside: [u8; 4], symbol: &dyn Fn(f32, f32) -> bool| {
            region(move |x, y| match reach(x, y) {
                d if d >= 1.0 => dark,
                _ if symbol(x, y) => white,
                _ => inside,
            })
        };
        let cases = [
            (
                "a symbol in the middle",
                icon(blue, &|x, y| reach(x, y) < 0.6),
                true,
            ),
            (
                "near the colour",
                icon(near, &|x, y| reach(x, y) < 0.6),
                true,
            ),
            (
                "a symbol over three points",
                icon(blue, &|x, _| x > FIRST_ICON.0 + 20.0),
                true,
            ),
            (
                "a symbol over half the icon",
                icon(blue, &|x, _| x > FIRST_ICON.0 - 1.0),
                false,
            ),
            (
                "another colour",
                icon([200, 40, 40, 255], &|_, _| false),
                false,
            ),
            ("a blank screen", region(|_, _| white), false),
        ];
        for (name, read, home) in cases {
            assert_eq!(is_home(&read), home, "{name}");
        }
        assert!(!is_home(&[]), "a short read");
    }

    #[test]
    fn the_icon_is_blended_over_the_picture_and_keeps_it_around() {
        let under = [100, 50, 0, 255];
        let read = region(|_, _| under);
        let (ax, ay, aw, _) = ICON_AREA;
        let at_screen = |painted: &[u8], x: u32, y: u32| {
            let i = (((y - ay) * aw + (x - ax)) * 4) as usize;
            [painted[i], painted[i + 1], painted[i + 2], painted[i + 3]]
        };
        let (cx, cy) = (ICON_CENTRE.0 as u32, ICON_CENTRE.1 as u32);
        let cases = [
            ("opaque", [0, 0, 255, 255], [0, 0, 255, 255]),
            ("half see-through", [0, 0, 255, 128], [50, 25, 128, 255]),
            ("see-through", [0, 0, 255, 0], under),
        ];
        for (name, colour, want) in cases {
            let art = Art {
                width: 75,
                height: 85,
                rgba: colour.repeat(75 * 85),
            };
            let painted = icon(&read, &art);
            assert_eq!(at_screen(&painted, cx, cy), want, "{name}: the centre");
            assert_eq!(
                at_screen(&painted, ax, ay),
                under,
                "{name}: a corner outside the art"
            );
        }
    }

    #[test]
    fn the_built_in_icon_is_red_with_a_white_middle() {
        let painted = icon(&region(|_, _| [1, 2, 3, 255]), &crate::art::built_in());
        let (ax, ay, aw, _) = ICON_AREA;
        let px = |x: u32, y: u32| {
            let i = (((y - ay) * aw + (x - ax)) * 4) as usize;
            [painted[i], painted[i + 1], painted[i + 2], painted[i + 3]]
        };
        let (cx, cy) = (ICON_CENTRE.0 as u32, ICON_CENTRE.1 as u32);
        assert_eq!(px(cx, cy), [255, 255, 255, 255], "the play triangle");
        assert_eq!(px(cx, cy - 35), [230, 33, 23, 255], "above the triangle");
    }

    #[test]
    fn what_lies_under_the_icon_changes_its_number() {
        let white = under(&region(|_, _| [255; 4]));
        assert_eq!(white, under(&region(|_, _| [255; 4])), "the same picture");
        assert_ne!(
            white,
            under(&region(|_, _| [250, 250, 250, 255])),
            "a fading picture"
        );
        assert_eq!(
            white,
            under(&region(|_, y| if y < 600.0 { [0; 4] } else { [255; 4] })),
            "a change away from the icon"
        );
    }
}
