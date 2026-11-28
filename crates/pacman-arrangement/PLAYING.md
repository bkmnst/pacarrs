# Playing Pac-Man Arrangement

A native, cross-platform rebuild of Pac-Man Arrangement from Namco Classic
Collection Vol. 2 (Namco, 1996). The game runs as native code; it reads its
graphics, sound samples and data from your own copy of the arcade ROM set.

## ROMs

You need MAME's `ncv2.zip` (or its six loose files). Nothing from it ships
with this program. Put `ncv2.zip` in one of these places:

- the folder with the program (on macOS, the folder with
  `Pac-Man Arrangement.app`), or a `roms` folder next to it;
- a `roms` folder next to `settings.toml` (see below).

Or start the program with `--roms path/to/ncv2.zip`, set `NCV2_ROM_PATH`, or
set `rom_path = "path/to/ncv2.zip"` in `settings.toml`. Files are recognised
by checksum, so renamed files work.

## Starting

- **Windows:** run `pacman-arrangement.exe`. Release builds run without a console.
- **macOS:** open `Pac-Man Arrangement.app`. The app is not notarised; the
  first time, right-click it and choose *Open* (or run
  `xattr -dr com.apple.quarantine "Pac-Man Arrangement.app"`). If it closes
  straight away, run
  `"Pac-Man Arrangement.app/Contents/MacOS/pacman-arrangement"` from Terminal
  to see the error.
- **Linux:** run `./pacman-arrangement`. Needs ALSA and libudev (installed on
  most desktops). For a menu entry and icon, copy
  `pacman-arrangement.desktop` to `~/.local/share/applications/` and
  `pacman-arrangement.png` to
  `~/.local/share/icons/hicolor/256x256/apps/`, and put the program on your
  `PATH`.

## Controls

| Control | Player 1 | Player 2 |
| --- | --- | --- |
| Move | Arrow keys | R / F / D / G (up / down / left / right) |
| Buttons 1–3 | Left Ctrl / Left Alt / Space | A / S / Q |
| Start | 1 | 2 |
| Coin | 5 | 6 |

Gamepads: D-pad or left stick to move, South/East/West for buttons, Select
for coin, Start to join. F11 or Alt+Enter toggles fullscreen; Esc opens the pause menu.

## Settings and saves

`settings.toml` holds key bindings, window scale, fullscreen, audio and the
free-play switch. The board's EEPROM (cabinet settings and high scores) is
saved beside it as `pacman-arrangement.eeprom`.

The default folder is beside the executable on Windows/Linux, or beside
`Pac-Man Arrangement.app` on macOS (outside the bundle). Screenshots go in
`screenshots/` there, and optional timing capture writes `performance.csv`
there. `--settings FILE` and `--eeprom FILE` still select explicit locations.
Old platform-config-folder files are left untouched.

In SDL3 builds, Esc opens the pause menu. Exit with QUIT, window close or Cmd+Q/Alt+F4. F9 (usually Fn+F9 on a Mac)
toggles VSync and starts a performance log for comparison. The title shows
`VSync off` in that mode. Set `vsync = false` in settings.toml to select it
on startup. F12 saves a screenshot.

**Free play** is on by default, so Start begins a game without coins. Set
`free_play = false` in `settings.toml`, or start with `--free-play off`, to
play with credits.

## Reporting problems

Start with `--record play.inputs` to record your controls. The starting
EEPROM is saved as `play.inputs.eeprom`. Together with the console output,
those two files reproduce the session exactly.

## Setup and diagnostics

Build the SDL3 release with:

```sh
cargo build --release -p pacman-arrangement --no-default-features --features sdl3
```

Launch `target/release/pacman-arrangement` (Windows: `.exe`). On first launch,
drop your own `ncv2.zip` onto the setup window. Invalid sets show a reason and
can be replaced by another drop. A valid set starts the game immediately and
its location is remembered in `settings.toml`. Keep the archive at that location.
Q or Esc closes the setup window.

If a live session fails, an error dialog shows the report paths. Send
`crash.log`, `crash.inputs` and `crash.inputs.eeprom` from the settings directory
with your bug report. Each crash replaces the previous report. Do not send ROMs.
The log includes a replay command and frame count; copy the EEPROM before
replaying, since runs can update it.

```sh
pacman-arrangement --headless N --inputs crash.inputs --eeprom crash.inputs.eeprom
```

Windows releases launch without a console. For command-line diagnostics, use
explicit output redirection and wait for completion; debug builds retain the
console. See [frontend documentation](../../docs/frontend.md) for details, settings
and platform notes.

## Optional enhancements

The pause menu offers video, audio, jukebox and arcade DIP options. Changes
are saved immediately. DIP changes reboot the board. Guide or Back+Start also
opens the menu.

`fix_ghost_names`, `skip_intro` and `world_select` default to false. Enable
WORLD SELECT under ENHANCEMENTS before choosing STAGE SELECT. Stage selection
starts a clean practice game and protects the saved EEPROM for the remainder
of the session. Restart the application to return to a ranked session.
Rumble defaults to true and is ignored by controllers without support.
Headless and oracle runs always use the original gameplay.
