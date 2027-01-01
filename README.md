<p align="center"><img src="art/logo.png" width="720" alt="4K for Potatoes"></p>

**Your PC can't run GTA VI in 4K? Its photos can still be 4K.**

Save a photo in Photo Studio as usual. Next to the normal photo you get a second one, twice as wide and twice as high:
3840x2160 if you play at 1080p. It is put together from small pieces that the game drew one after the other. No AI
upscaling of the finished photo, and no hotkey.

Your graphics card never has to draw a whole 4K picture at once. Each piece is as big as your normal screen, so it only
takes longer. Made and tested on an RTX 2060 SUPER with 8 GB, playing at 1080p.

**[Download](https://github.com/affifuddin-hazam/4K-for-Potatoes/releases)**

> **0.1.3 is a test version.** Earlier builds saved 4K photos in the game, in dry weather and in the rain. New since then
> and tested outside the game only: frame generation at 4x, photos with your own settings when the graphics card's memory
> is full, and a setting that keeps DLSS on in dry weather. Players report that 0.1.1 starts on Tequila 1.1.0 and under VISE.

## Before and after

The same moment, the same spot, cut out at full size. The normal photo is enlarged to match.

![Jason leaning on a car, before and after](art/before-after-face.jpg)
![A licence plate, before and after](art/before-after-plate.jpg)
![Jason smoking in a burning trailer, before and after](art/before-after-fire.jpg)

The whole 4K photos, as JPEG: [one](art/full-face.jpg), [two](art/full-plate.jpg), [three](art/full-fire.jpg). The
mod saves PNG files of about 9 to 22 MB. In the third, a launcher message in the corner was
painted over; the mod now waits until that is gone.

## What to expect

| | Dry | Rain or wet ground |
|---|---|---|
| Time | about 1.5 minutes | 2.5 to 3 minutes |
| Pieces | usually 16 | 25 |
| Drawn with | every pixel by the game, DLSS off | your own settings, DLSS stays on if you use it |

- If the graphics card has too little memory left in dry weather, the photo is made as in the rain.
- Hold still until it says **4K photo saved**. The messages show inside Photo Studio.
- Photos go to `Pictures\Grand Theft Auto VI`, with `4K` at the end of the name.
- If the pieces do not fit together, you keep the normal photo and it tells you why.

## Requirements

- GTA VI, build 1.0.2.1. On any other build it stays off and says so in `Photo4K.log`.
- [ViceHook](https://github.com/0x000NULL/vicehook/releases/latest) in your launcher's `mods` folder, or [VISE](https://github.com/letilav0/VISE), which has its own (a player reports that the mod loads there).

Copy `Photo4K.asi` from the zip's `mods` folder into your launcher's `mods` folder, next to `ViceHook.dll`. With VISE: into its `plugins` folder. If your launcher makes 4K photos itself, the mod stays off.

## Known problems

- FPS counters and warnings that a launcher draws over the game can end up in the photo. Turn them off first.
- Things that move, such as fire, smoke and rain, can differ a little from piece to piece.
- Frame generation at 4x is supported since 0.1.3, but not tried with that build yet. If you keep only the normal photo, turn it off for the photo.
- The game froze once during a photo. The cause is not known.

## Settings

All optional. Write them into `Photo4K.ini` next to `Photo4K.asi`, without `PHOTO4K_` (for example `keep_dlss = 1`), or set
them as environment variables. `PHOTO4K_KEEP_DIR` and `PHOTO4K_FORCE` are environment variables only.

| Name | What it does |
|---|---|
| `PHOTO4K_KEEP_DLSS=1` | dry weather too is drawn with your own settings, DLSS stays on: 25 pieces, about as long as in rain |
| `PHOTO4K_PIECES` | pieces each way, 2 to 5; 0 turns the mod off |
| `PHOTO4K_SETTLE_MS` | how long each piece waits before it is taken (3000) |
| `PHOTO4K_SHARPEN` | 0 to 1 (0.5) |
| `PHOTO4K_RAW` | keep the pieces of this many photos |
| `PHOTO4K_KEEP_DIR` | where to keep them |
| `PHOTO4K_FORCE=1` | also run beside a launcher that makes 4K photos itself |

## Build

Needs Rust and the Visual Studio 2019 Build Tools (the path is at the top of `build.cmd`).

- `build.cmd` makes `out\Photo4K.asi`
- `build.cmd tests` builds the tests
- `host\suite.sh <test program>` runs them, `host\menus\build.cmd` checks that the menus are found
- `host\` checks the hooks against your own copy of the game's program, without running it

## Licence

GPL-3.0-or-later. What it is built on is in [CREDITS.md](CREDITS.md).
