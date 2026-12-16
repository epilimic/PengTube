# PengTube

A YouTube app for the title's in-game phone, as a [PengVIn](https://github.com/lobomfz/PengVIn) mod.

**Status:** early. PengTube's icon shows on the phone's home screen; selecting it and pressing A (or Enter) opens it.

## Build

```bash
./package.sh
```

The mod is the folder `target/PengTube`. Copy it into your PengVIn Mods folder.

## Needs

PengVIn with mod ABI v1.3, which adds screens and programs for mods (not yet merged: it builds on
PengVIn's new mod loader). PengTube's log is `.pengvin/logs/PengTube.log` in the Mods folder.

[`yt-dlp`](https://github.com/yt-dlp/yt-dlp) and `ffmpeg`, from your distribution's
packages.

## Using it

How to use it, and how to give it your own icon, is in [mod/README.md](mod/README.md): the page
the Mods page shows for PengTube.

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
