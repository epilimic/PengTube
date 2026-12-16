# PengTube

A YouTube app for the title's in-game phone, as a [PengVIn](https://github.com/lobomfz/PengVIn) mod.

**Status:** early. PengTube's icon shows on the phone's home screen; selecting it and pressing A (or Enter) opens it.

## Needs

- PengVIn with mod ABI v1.4, which adds screens and programs for mods
  ([lobomfz/PengVIn#2935](https://github.com/lobomfz/PengVIn/pull/2935)). On an older PengVIn,
  PengTube loads but shows nothing on the phone.
- [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) and `ffmpeg`, from your distribution's packages.
  YouTube often breaks older `yt-dlp` releases, so keep it up to date.

## Install

1. Download `PengTube.tar.gz` from the
   [latest release](https://github.com/epilimic/PengTube/releases/latest).
2. In PengVIn's launcher, open the Mods page and press **Open folder**. That is your mods folder,
   `~/.local/share/PengVIn/mods` unless you chose another.
3. Extract the download there, so the folder `PengTube` sits in the mods folder:

   ```bash
   tar xzf ~/Downloads/PengTube.tar.gz -C ~/.local/share/PengVIn/mods
   ```

4. Back on the Mods page, make sure PengTube is on, then start the title.
5. Open the phone and pick the PengTube icon after the last app.

To update, extract the new release over the old one. Your settings are kept.

PengTube's log is `.pengvin/logs/PengTube.log` in the mods folder.

## Build from source

```bash
./package.sh
```

The mod is the folder `target/PengTube`. Copy it into your mods folder.

## Using it

Its features and controls are in [mod/README.md](mod/README.md), the page the Mods page shows for
PengTube.

## Your own icon, ring and name pill

Put a PNG in the PengTube folder named after the mod: `pengtube.png` beside `pengtube.so`. It is
fitted to 75×85 pixels, the size of the title's own icons, and blended over the home screen by its
transparency. The phone's screen is stretched sideways in the game, so a picture drawn at 75×85
looks a little tall in an editor but round on the phone.

`pengtube-ring.png` replaces the ring shown around the icon while it is selected. It is used at
its own size, centred on the icon, under it; 91×101 holds a ring like the title's: 88×98 outside,
83×93 inside.

`pengtube-pill.png` is shown while the icon is selected, at its own size and centred where the
title shows the selected app's name (x 256, y 885). It goes over the title's pill for the first
icon of the last row, so it should be at least as big as that one and not see-through. It also
heads PengTube's screen, shrunk to fit 492×52 if it is bigger.

`pengtube-app.png` is the backdrop of PengTube's screen: 512×1024, the phone's screen. The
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
