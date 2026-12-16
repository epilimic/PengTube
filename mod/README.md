# PengTube

YouTube on the title's phone. Select PengTube's icon on the phone's home screen and press A or
Enter to open it.

## Needs

`yt-dlp` and `ffmpeg`, from your distribution's packages.

## What it does

- Searches YouTube and lists what it finds, with thumbnails.
- Plays a video with its sound at the top of the screen, with a bar showing how far it has played.
  When it ends, the next one in the list plays.
- Turns the video sideways to fill the whole screen.
- The penguin icon beside the search box searches for penguins: 500 searches, each once before any
  comes again. The first opening each time the game starts does this by itself.
- **Keep playing when closed** lets the sound play on while PengTube is closed. Otherwise the video
  pauses, and goes on when you open PengTube again.
- PengTube opens again as you left it.

## Controls

| Keyboard | Controller | What it does |
| --- | --- | --- |
| Up, Down | D-pad up, down | Move the highlight |
| Left, Right | D-pad left, right | Move between the penguin icon and the search box |
| Enter | A | Choose: type a search, search, or play a video |
| Space | X | Pause or play |
| R | Y | Fill the screen with the video, and back |
| Esc, Backspace | B | Leave the full screen, keep the old search, or close PengTube |

Typing a search needs a keyboard: Enter searches, Esc keeps the old one. While the video fills the
screen, only R, Space and Esc (Y, X and B) work.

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
