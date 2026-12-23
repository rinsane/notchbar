# notchbar

Hide the MacBook notch by painting a black band across the top of your wallpaper, exactly as tall as the menu bar.

| Before | After |
|---|---|
| ![before](assets/before.png) | ![after](assets/after.png) |

notchbar builds one image per connected display, at that display's native pixel size, with a solid black band as tall as its menu bar. It then sets each image as that display's wallpaper. The notch disappears into the band and the menu bar reads as one clean black strip. Your original image is never modified.

## Install

```sh
brew install rinsane/notchbar/notchbar
```

Or with Cargo (needs a Rust toolchain):

```sh
cargo install --git https://github.com/rinsane/notchbar
```

macOS only. Works on any Mac, notch or not, and with external displays.

## Quick start

```sh
notchbar                     # apply to your current wallpaper
notchbar ~/Pictures/sky.jpg  # or to any image
```

To undo, pick any wallpaper in System Settings. Your original image is untouched.

## Usage

```sh
notchbar                         # use the current wallpaper of the main display
notchbar ~/Pictures/beach.jpg    # use a specific image
notchbar --no-set beach.jpg      # write the images, leave the wallpaper alone
notchbar --list                  # show each display, its pixel size and menu bar band
notchbar --bar 24 beach.jpg      # 24 pt band on displays that report no menu bar
notchbar --bar built-in=40 --bar lg=28 beach.jpg   # per-display heights
notchbar --out /tmp/walls --no-set beach.jpg       # write somewhere else
notchbar --corner-radius 16 beach.jpg              # curve the band into the screen edges
```

| Option | What it does |
|---|---|
| `[IMAGE]` | Source image. Without it, notchbar uses the current wallpaper of the main display. |
| `--no-set` | Write the images but do not change the wallpaper. |
| `--list` | Print each display's name, pixel size and measured band, then exit. A band of 0 means that display has no menu bar of its own. |
| `--bar N` | Band height in points for displays that report no menu bar. Default 0 (no band). |
| `--bar PATTERN=N` | Band height for any display whose name contains `PATTERN` (case-insensitive). This wins even over a measured menu bar, so it is the way to change the built-in screen. Repeatable. |
| `--corner-radius PT` | Curve the bottom corners of the band into the screen edges with this radius, so the rounded top corners of a full-width window sit flush against it. Default 0 (flat). Around 10 to 16 matches recent macOS windows. |
| `--out DIR` | Output folder. Default `~/Pictures/Wallpapers`. |

Output files are named `<image>-<display>-bar<px>-notchbar.png`. Running notchbar again on one of its own outputs strips the old suffixes, so names never stack.

When it sets the wallpaper, notchbar also deletes older `*-notchbar.png` files in the output folder that this run did not write, then restarts `WallpaperAgent`.

## How it works

For each display, notchbar reads `frame`, `visibleFrame` and `backingScaleFactor` from `NSScreen`.

**Band height.** The menu bar is the gap between the top of the frame and the top of the visible frame:

```
band = (frame.y + frame.height) - (visibleFrame.y + visibleFrame.height)
```

All displays share one coordinate space. The shorter `frame.height - visibleFrame.height` also counts space taken at the bottom (the Dock, for example), and it gives nonsense for a display not placed at (0, 0). A secondary display sitting below the main one has been seen to report 360 pt that way, where the real answer was 0.

**Exact pixels.** Each image is rendered at `frame size x backingScaleFactor`, so the band is a whole number of device pixels and lines up with the real menu bar.

**Fill, not stretch.** The source is cropped around its centre to the display's aspect ratio, the same as the macOS "Fill Screen" option, then scaled with a Lanczos filter.

**Wallpaper caching.** macOS caches the rendered wallpaper by file path. If you overwrite a file and set the same path again, the screen does not change, even though every API reports the new image. So the band height is part of the file name (a different band is always a new path), and `WallpaperAgent` is restarted as the last step. Setting a wallpaper is also read back and retried up to 3 times, because quick back to back sets can be dropped silently.

**Clean-up.** The list of files to keep comes from the paths this run wrote, never from asking macOS which wallpaper is set. Right after a change macOS can report a stale path, and trusting it could delete the file just installed.

**HEIC.** Dynamic wallpapers (`.heic`, `.heif`) hold several images and can decode as fully transparent, which would give an all black result. notchbar first flattens them to PNG with the built-in `sips` tool. Any other format the image decoder cannot read goes through `sips` too.

## License

MIT
