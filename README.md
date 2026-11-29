# pacarrs

**Pac-Man Arrangement (1996), reconstructed as native Rust.**

[![CI](https://github.com/bkmnst/pacarrs/actions/workflows/ci.yml/badge.svg)](https://github.com/bkmnst/pacarrs/actions/workflows/ci.yml)
[![License: BSD-3-Clause](https://img.shields.io/badge/license-BSD--3--Clause-blue)](LICENSE)

A standalone port of the arcade game from Namco Classic Collection Vol. 2.
The game logic runs as native code, with reconstructed ND-1 graphics and sound
hardware. The 68000 and H8 interpreters are development tools used to compare
behaviour against the original program; they stay out of the game binary.

The implementation covers boot, attract mode, one and two player games,
continue, high scores and the ending. Windows, macOS and Linux frontends are
included. See [implementation status and verification history](docs/games/pacman-arrangement.md)
for the evidence and [sound research](docs/research/sound.md) for accuracy limits.

## Run

You need your own **`ncv2.zip`** ROM set, or its six loose files.
ROM sets are never distributed with this project. Files are identified by
checksum, so renamed files work.

Install stable [Rust](https://rustup.rs/) (1.85 or newer), then:

```sh
git clone https://github.com/bkmnst/pacarrs.git
cd pacarrs
cargo run --release -- --roms /path/to/ncv2.zip
```

On Linux, install the development packages first:

```sh
sudo apt-get install build-essential pkg-config cmake libasound2-dev libudev-dev \
  libx11-dev libxext-dev libxcursor-dev libxi-dev libxfixes-dev libxrandr-dev \
  libxrender-dev libxss-dev libxtst-dev
```

The default frontend uses SDL3. The optional legacy desktop uses winit,
softbuffer, CPAL and gilrs; its build prerequisites and settings are documented
in [the frontend guide](docs/frontend.md):

```sh
cargo run --release -- --roms /path/to/ncv2.zip
```

Without `--roms`, use `NCV2_ROM_PATH`, `rom_path` in `settings.toml`, or put
`ncv2.zip` beside the executable or in `roms/`. Settings and EEPROM saves live
beside the executable (beside the `.app` on macOS). Free play is enabled by default.

## Controls

| Action | Keyboard (P1) | Gamepad |
| --- | --- | --- |
| Move | Arrow keys | D-pad / left stick |
| Buttons 1–3 | Z / X / C | South / East / West |
| Start | Enter | Start |
| Coin | 5 | North (Y / Triangle) |
| Pause menu | Esc | Select / Back |

Keyboard keys refer to physical positions, independent of the active layout.
The keyboard preset controls P1; gamepads support both players. Standard older
bindings migrate automatically; custom keyboard bindings are preserved.
F11 or Alt+Enter toggles fullscreen. Esc or Select/Back opens the SDL3 pause
menu; QUIT, window close or Cmd+Q/Alt+F4 exits. See [the player guide](crates/pacman-arrangement/PLAYING.md)
for settings, saves and platform packaging.

## Development

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

ROM-dependent tests return early when local ROMs or captures are absent.
[Development and verification](docs/development.md) explains how to run them,
record replays and diagnose differences. Read [the porting guide](docs/porting-guide.md)
before changing reconstructed game logic.

| Component | Purpose |
| --- | --- |
| `pacman-arrangement` | Game library, native executable, hybrid verification runner |
| `ncv2-core` | Shared ND-1 board, scheduler, boot, EEPROM and system routines |
| `ncv2-graphics` | YGV608 graphics decoding and rendering |
| `ncv2-audio` | Native H8 sound driver, C352 synthesis and resampling |
| `ncv2-input` | Cabinet controls and hardware port encoding |
| `ncv2-rom` | ROM discovery, ZIP loading and validation |
| `ncv2-desktop`, `ncv2-sdl3` | Desktop frontends |
| `ncv2-tools` | ROM inspection and graphics tools |
| `ncv2-oracle`, `ncv2-h8-oracle`, `ncv2-testkit` | Development-only interpreters and differential harness |

## Origins and license

Extracted from [ncv2rs](https://github.com/bkmnst/ncv2rs) with a fresh Git
history, focused on Pac-Man Arrangement. Shared library names retain the
`ncv2-` prefix for the original hardware platform. See [provenance](docs/provenance.md)
for the source revision and extraction scope.

Independent preservation project, unaffiliated with Bandai Namco.
Source code is [BSD-3-Clause](LICENSE); this license does not cover the game
or its ROM data. Existing application icons are ROM-derived and documented
[separately](crates/pacman-arrangement/assets/icon/README.md).
MAME and other dependency credits are retained in [third-party notices](THIRD-PARTY-NOTICES.md).

Build the optional legacy frontend with
`--no-default-features --features desktop,audio,gamepad`.

VIDEO defaults to native 7:9, with optional arcade 3:4 correction. INTEGER or
SMOOTH filtering also applies to the pause menu. PRACTICE opens world/boss
selection directly.
Free Play and corrected names default to ON in windowed play;
Run-Ahead defaults to OFF and remains optional;
headless/oracle runs retain original gameplay.
