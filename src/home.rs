//! The phone's home screen: the points that tell it apart from the phone's other screens, and the
//! spot PengTube's icon goes to.

use pengvin_mod::session::ScreenPoint;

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

/// The icon grid: the centre of the top-left icon and the distance between rows. PengTube's icon
/// goes to the first spot of the fourth row.
const FIRST_ICON: (f32, f32) = (99.0, 373.0);
const ROW_STEP: f32 = 117.0;
/// The icons are ellipses: half their width and half their height.
const ICON_RADII: (f32, f32) = (37.5, 42.5);
/// The centre of PengTube's spot.
const ICON_CENTRE: (f32, f32) = (FIRST_ICON.0, FIRST_ICON.1 + 3.0 * ROW_STEP);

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

#[cfg(test)]
mod tests {
    use super::*;

    /// Where `(x, y)` lies in the top-left icon: 0 at its centre, 1 on its edge.
    fn reach(x: f32, y: f32) -> f32 {
        let (dx, dy) = (x - FIRST_ICON.0, y - FIRST_ICON.1);
        ((dx / ICON_RADII.0).powi(2) + (dy / ICON_RADII.1).powi(2)).sqrt()
    }

    /// Whether PengVIn would show the icon over `picture`, by the rule it applies on the card.
    fn shows(picture: &dyn Fn(f32, f32) -> [u8; 3]) -> bool {
        let hits = points()
            .iter()
            .filter(|p| {
                let got = picture(p.x as f32 + 0.5, p.y as f32 + 0.5);
                (0..3).all(|c| got[c].abs_diff(p.colour[c]) <= p.tolerance)
            })
            .count();
        hits as u32 >= NEEDED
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
