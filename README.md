# OpenDeck plugin for the Redragon SS-552 (unofficial, untested on hardware)

Lets [OpenDeck](https://github.com/nekename/OpenDeck) see and drive the Redragon SS-552 stream controller
(USB `0200:3001`: 10 LCD keys in two rows of five, 4 knobs, and a touch strip), so Stream Deck plugins can be used with it.

**Status: first draft.** It was written without access to the device, based on the SS550 and AKP03 OpenDeck plugins and
the Mirabox N4 family the SS-552 appears to belong to. The input codes and image format are educated guesses. They can be
corrected from a text file (`ss552.conf`) without rebuilding. Nothing here has been confirmed on a real SS-552 yet.

## What works / what doesn't

| | |
|---|---|
| Detect the device | expected to work (VID/PID taken from a real SS-552) |
| 10 LCD key images | unconfirmed: image size, rotation and key order may need calibrating |
| 10 key presses | unconfirmed: key codes are guessed |
| 4 knob turns and pushes | unconfirmed: codes are guessed from the 3-knob N3/AKP03 devices |
| Touch strip (swipes, soft keys, image) | **not supported yet** |
| Brightness, sleep/wake | implemented the same way as the sibling plugins |

## Install (Windows)

1. Get `opendeck-ss552.plugin.zip` from the GitHub Actions run of this repository (Actions, latest run, Artifacts).
2. Quit the Redragon software (it holds the device exclusively) and close OpenDeck.
3. Open OpenDeck, go to **Plugins**, **Install from file**, and choose the zip. If that doesn't work, unzip it and copy the
   `com.unofficial.opendeck-ss552.sdPlugin` folder into `%appdata%\opendeck\plugins\`.
4. Unplug and replug the SS-552, then restart OpenDeck.

## Calibrating

Plugin logs are in `%appdata%\opendeck\logs\` (OpenDeck's Settings page can open the folder).

0. Open the newest log and look for lines starting `SS-552 HID interface`. They list what the OS shows for the device.
   If a warning says the SS-552 is visible but no interface matches, copy the `usage_page` and `usage_id` of the control
   interface into `ss552.conf`.
1. Press each key and turn and push each knob, one at a time. Each one writes a line like
   `Raw input: code=0x03 state=0x01`. Any code the plugin doesn't know shows as `UNMAPPED INPUT`.
2. Fix the mapping in `ss552.conf` (it's in the plugin folder next to the `.exe`). The comments in that file explain each setting.
3. Restart OpenDeck and check again. Image problems (rotated, scrambled, wrong key) are fixed with `rotation`,
   `image_size` and `image_order` in the same file.

## Building yourself

Rust 1.87 or newer: `cargo build --release`. Package the result as in `.github/workflows/build.yml`.
On Linux, install `40-opendeck-ss552.rules` into `/etc/udev/rules.d/` and reload udev rules.

## Credits

Based on [opendeck-ss550](https://github.com/MMonkeyKiller/opendeck-ss550) by MMonkeyKiller, itself a fork of
[opendeck-akp153](https://github.com/4ndv/opendeck-akp153) by 4ndv, using the
[mirajazz](https://crates.io/crates/mirajazz) library. The icon is from the SS550 plugin.
Licensed GPL-3.0-or-later like those projects (see `LICENSE`).
