# PengTube

A YouTube app for the title's in-game phone, as a [PengVIn](https://github.com/lobomfz/PengVIn) mod.

**Status:** early. PengTube's icon shows on the phone's home screen and can be selected; it doesn't open yet.

## Build

```bash
cargo build --release
```

The mod is `target/release/libpengtube.so`. Copy it into your PengVIn Mods folder and turn it on in the Mods page.

## Your own icon, ring and name pill

Put a PNG next to the mod with the same name: `libpengtube.png` beside `libpengtube.so`. It is
fitted to 75×85 pixels, the size of the title's own icons, and blended over the home screen by its
transparency. The phone's screen is stretched sideways in the game, so a picture drawn at 75×85
looks a little tall in an editor but round on the phone.

`libpengtube-ring.png` replaces the ring shown around the icon while it is selected. It is used at
its own size, centred on the icon, under it; 91×101 holds a ring like the title's: 88×98 outside,
83×93 inside.

`libpengtube-pill.png` is shown while the icon is selected, at its own size and centred where the
title shows the selected app's name (x 256, y 885). It goes over the title's pill for the first
icon of the last row, so it should be at least as big as that one and not see-through.

## Later

- A PengVIn feature for phone apps, so any mod can add its own icon to the phone's home screen
  without doing what PengTube does here by hand.

## Credits

The idea of a YouTube app on the phone comes from
[scorpion-youtube-phone](https://github.com/therealencryptedstudios/scorpion-youtube-phone) by
therealencryptedstudios, written for another runner. PengTube is written from scratch for PengVIn.

## Licence

GPL-3.0-or-later, like PengVIn. See [LICENSE](LICENSE).
