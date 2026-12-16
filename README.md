# PengTube

A YouTube app for the title's in-game phone, as a [PengVIn](https://github.com/lobomfz/PengVIn) mod.

**Status:** early. PengTube's icon shows on the phone's home screen; selecting it and pressing A (or Enter) opens it.

## Build

```bash
cargo build --release
```

The mod is `target/release/libpengtube.so`. Copy it into your PengVIn Mods folder and turn it on in the Mods page.

## Needs

PengVIn with mod ABI 2.8, which adds screens and programs for mods (the `mods/screens` work, not
yet merged).

[`yt-dlp`](https://github.com/yt-dlp/yt-dlp) and `ffmpeg`, from your distribution's
packages. `yt-dlp` runs through `systemd-run --user` when it is there, since the title's own
programs have no network.

## Using it

PengTube opens on a search box, a switch, and a feed of what the search found. Each time the game
starts, its first opening searches for penguins; after that it opens as you left it. PengTube's
icon at the left of the search box searches for penguins again, and keeps the highlight so it can
be pressed again. Its 500 searches, listed in `penguins.txt`, each come once before any comes
again.

- **Up and down** move the highlight, **left and right** between the icon and the search box;
  **Enter** (or A) chooses what it is on.
- On the search box, **Enter** lets you type a new search; **Enter** searches, **Esc** keeps the old
  one. Typing is keyboard only for now.
- On a video, **Enter** plays it at the top of the screen, and the feed's next video plays when it
  ends. **Space** pauses it, and **R** turns it sideways to fill the whole screen, and back. While
  it fills the screen only R, Space and Esc (or Backspace, or B) work: Esc turns it back.
- **Keep playing when closed** lets the sound play on while PengTube is closed. Otherwise the video
  pauses and goes on when you open PengTube again.
- **Backspace** or **Esc** (or B) closes PengTube. It opens again as you left it.

The switch is kept in `libpengtube-state.txt` beside the mod.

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
icon of the last row, so it should be at least as big as that one and not see-through. It also
heads PengTube's screen, shrunk to fit 492×52 if it is bigger.

`libpengtube-app.png` is the backdrop of PengTube's screen: 512×1024, the phone's screen. The
video plays at x 0, y 172, 512×326.

## Later

- A PengVIn feature for phone apps, so any mod can add its own icon to the phone's home screen
  without doing what PengTube does here by hand.

## Credits

The idea of a YouTube app on the phone comes from
[scorpion-youtube-phone](https://github.com/therealencryptedstudios/scorpion-youtube-phone) by
therealencryptedstudios, written for another runner. PengTube is written from scratch for PengVIn.

The text is drawn in DejaVu Sans, under the Bitstream Vera licence in
[fonts/LICENSE](fonts/LICENSE).

## Licence

GPL-3.0-or-later, like PengVIn. See [LICENSE](LICENSE).
