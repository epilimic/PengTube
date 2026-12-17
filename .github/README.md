# PengTube

A YouTube app for the in-game phone, as a native PengVIn mod.

## Needs

- PengVIn with mod ABI v1.4, which adds screens and programs for mods
  (2935). On an older PengVIn,
  PengTube loads but shows nothing on the phone.
- [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) and `ffmpeg`, from your distribution's packages.
  YouTube often breaks older `yt-dlp` releases, so keep it up to date.
- To paste links into the search box: `wl-clipboard` on Wayland, or `xclip` or `xsel` on X11.

## Install

### From the launcher

With a PengVIn whose Mod Browser has **Sources**, open the Mods page, choose **Browse**, then
**Sources**, and paste `https://github.com/epilimic/PengTube`. PengTube shows up in Browse; install it
from there. The launcher builds it on your machine and offers updates when this repository changes.

### From a release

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

`mod.toml` and the in-game `README.md` sit at the top of the repository so the launcher can build
PengTube from a link. Keep `version` in `mod.toml` the same as in `Cargo.toml`; a test checks it.

PengTube builds against `pengvin-sdk`, the public copy of PengVIn's mod SDK on Radicle
(`rad:zxHwvJLY7bLvyEcEKrSHoU3uhKys`), pinned to a release commit in `Cargo.toml`. To move to a new
release, change that `rev`.

## Build from source

```bash
./package.sh
```

The mod is the folder `target/PengTube`. Copy it into your mods folder.

## Using it

Its features and controls are in [README.md](https://github.com/epilimic/PengTube/blob/main/README.md), the page the Mods page shows for
PengTube.

## Credits

The idea of a YouTube app on the phone comes from
[scorpion-youtube-phone](https://github.com/therealencryptedstudios/scorpion-youtube-phone) by
therealencryptedstudios, written for another runner. PengTube is written from scratch for PengVIn.

The text is drawn in DejaVu Sans, under the Bitstream Vera licence in
[fonts/LICENSE](https://github.com/epilimic/PengTube/blob/main/fonts/LICENSE).

The penguin in the icon is Tux, by Larry Ewing (lewing@isc.tamu.edu) with The GIMP.

## Licence

GPL-3.0-or-later, like PengVIn. See [LICENSE](https://github.com/epilimic/PengTube/blob/main/LICENSE).
