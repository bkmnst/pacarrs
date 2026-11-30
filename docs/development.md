# Development and verification

Use stable Rust 1.85 or newer and a C compiler for the development-only H8
oracle. Linux default desktop builds need `build-essential`, `pkg-config`,
`libasound2-dev` and `libudev-dev`. SDL3 also needs CMake, a C++ compiler and
the X11 development packages listed in `.github/workflows/ci.yml`.

## Local data

```sh
export NCV2_ROM_PATH=/absolute/path/to/ncv2.zip
# Optional: the handover frame directory itself.
export NCV2_HANDOVER=/absolute/path/to/captures/arg-handover/frame-00965
```

ROM sets, captures, EEPROMs, dumps and generated audio stay local. Historical
research command examples may source `.deps/env.sh`; create that private file
to export your own paths if convenient. None of the builds requires a sibling
checkout, an absolute path from the original author, or this setup file.

MAME captures can be generated with `tools/mame/run.sh` and `capture.lua`.
The handover used by `tests/session.rs` is frame 965, before Arrangement launches:

```sh
NCV2_ROM_DIR=/path/to/roms NCV2_CAPTURE_DIR=captures/arg-handover \
NCV2_CAPTURE_FRAMES=965 \
NCV2_INPUTS='560-566|:DSW|Coin 1;630-636|:P1_P2|1 Player Start;820-826|:P1_P2|1 Player Start;900-906|:P1_P2|P1 Button 1' \
tools/mame/run.sh
```

Historical capture measurements used MAME 0.276. Other capture tests use
`NCV2_CAPTURES` and `NCV2_ARG_SEQ`; see each test's setup
for the expected directory format.

## Checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p pacman-arrangement --no-default-features
cargo check -p pacman-arrangement --no-default-features --features sdl3
cargo test --release -p pacman-arrangement --test session -- --nocapture
cargo test --release -p pacman-arrangement --test native_replays -- --ignored --nocapture
```

The last command runs the longer one and two player cold-boot replays.
CI has no ROMs: its passing tests validate compilation and data-independent
behaviour. Run with local ROMs for differential verification. Oracle crates
must remain development dependencies; CI checks normal and build dependency
trees for every production crate.

## Headless runs

Both runners accept `--no-audio` to disable device playback while continuing
the sound model. The desktop `audio` setting also controls playback. Build
with `--no-default-features --features desktop` to omit legacy device audio and gamepad support.

Use `--headless N --wav FILE` to write N frames of mixed front-left/right
output as 85,333 Hz, stereo, signed 16-bit PCM before host resampling.
For example:

```sh
cargo run --release -p pacman-arrangement --bin pacman-arrangement -- \
  --headless 2200 --inputs play.txt --wav play.wav --eeprom replay.eeprom
```

Both runners accept `--headless N`, an optional `--inputs FILE` and
repeatable `--snapshot FRAME FILE`. Snapshots are taken after the numbered
frame. Frame 0 shows the boot state. The inputs file specifies complete held
states in four columns, with a 1-based frame number followed by hexadecimal
P1, P2 and coin masks. A state stays held until the next row and `#` starts
a comment. P1 and P2 bits 0–7 are right, left, down, up, buttons 1–3 and
Start. Coin bits 0–1 are slots 1 and 2. A coin counts once per press.

```sh
cat > play.txt <<'EOF'
1   00 00 02  # insert a coin
2   00 00 00
300 80 00 00  # press P1 Start
301 00 00 00
800 02 00 00  # hold P1 left
850 08 00 00  # hold P1 up
900 01 00 00  # hold P1 right
EOF

cargo run --release -p pacman-arrangement --bin pacman-arrangement -- \
  --eeprom replay.eeprom --headless 900 --inputs play.txt \
  --snapshot 132 title.png --snapshot 900 maze.png
cargo run --release -p pacman-arrangement --bin pacman-arrangement -- \
  --headless 0 --snapshot 0 boot.png
```


## Reporting bugs from play

Use the development runner to check native calls against the 68000 oracle:

```sh
cargo run --release -p pacman-arrangement --example hybrid -- \
  --roms ncv2.zip --record play.inputs --dumps ncv2-mismatches
```

Both runners accept `--record FILE`, including windowed play. The file records
one line per attempted frame with the actual controls used. Replay it with
`--headless N --inputs play.inputs`; inputs are held until the next line.
The format is `FRAME P1_HEX P2_HEX COINS_HEX [SERVICE]` (frames start at 1;
optional service value is 0 or 1). The starting EEPROM is saved as
`FILE.eeprom`; replay with `--eeprom FILE.eeprom` (on a copy, since the run
saves to it) and the same ROMs to reproduce the session.
For example, add `--snapshot 240 frame.png` to inspect replay frame 240.

The hybrid recovers from machine-state, inherited-register and outgoing-residue
mismatches by retrying the call on the oracle from its incoming state. Every
mismatch writes a `.ncv2dump` and prints its path, even when the handler has
already been reported. Without `--dumps`, the directory is `ncv2-mismatches/`
beside the EEPROM file. Dumps contain pre-call RAM, complete VDP port state,
EEPROM, graphics bank, native register residue, oracle incoming registers,
handler/task addresses and frame number. They represent the 68000 call boundary;
H8 execution is suspended for the oracle comparison. The live instructions-exit
sound reset is checked with immediate acknowledgement, then executed with sound.

Attach the printed dumps, input recording, initial EEPROM and runner output to
a bug report. Dumps contain RAM images and the default directory is git-ignored;
do not commit them or ROMs. Developers can replay all dumps with local ROMs:

```sh
NCV2_DUMPS=/path/to/dumps cargo test --release -p pacman-arrangement --test dumps
```

Replay checks native RAM, VDP, EEPROM, graphics bank and all outgoing register
bits consumed by native handlers. The test returns immediately when NCV2_DUMPS
is unset. An unresolved dump fails the test with its filename and differences.

## Private practice crash replays

To exercise a private recording from clean stage boots with Skip Intro,
corrected names and Run-Ahead enabled:

```sh
NCV2_PRACTICE_INPUTS=/path/to/crash.inputs \
NCV2_PRACTICE_EEPROM=/path/to/crash.inputs.eeprom \
cargo test --release -p pacman-arrangement --test practice_replays -- --nocapture
```

`NCV2_PRACTICE_STAGES=1,3,7,11,15,19,23` selects internal round numbers.
The test reads the input EEPROM without saving changes. It does not reconstruct
the historical timing of pause-menu actions; recordings still contain cabinet
inputs only. Never commit the private recording or EEPROM.

Boss practice is checked against original handlers and against the palette
selected by progression from round 22. For a local screenshot (PPM format),
set `NCV2_BOSS_SCREEN` when running `cargo test --release -p pacman-arrangement
--test practice_boss boss_practice_palette`. This needs local ROMs.

## Deterministic gameplay soak

With local ROMs, exercise the real window-session step/reset/practice policies
without opening a window or waiting for VSync:

```sh
NCV2_SOAK=1 NCV2_SOAK_OUT=/tmp/pacarrs-soak \
cargo test --release -p pacman-arrangement --bin pacman-arrangement \
frontend::soak::recorded_gameplay_soak -- --exact --nocapture
```

The default matrix has 256 deterministic cases of 12,000 board frames each:
normal starts, all six worlds and Robot Ghost, one/two players, four input
strategies, validated difficulty/life/bonus DIPs, both pitch settings and
synchronous/realtime audio. Agents read the maze and player positions but
change gameplay only through cabinet inputs. Cases also toggle Run-Ahead and
invoke the host's Restart/Stage Select path. Practice must preserve the saved
EEPROM image. The test reports active player frames, visited cells/rounds,
death-handler calls, phase changes and executed handler addresses so an idle
attract-mode loop cannot pass as gameplay coverage.

`NCV2_SOAK_FRAMES`, `NCV2_SOAK_CASES` and `NCV2_SOAK_CASE` select duration,
matrix size or one case. `NCV2_SOAK_ALL_ROUNDS=1` expands the initial-stage
axis to all 23 rounds using the practice setup adapter, including rounds that
the pause menu does not expose. Its full four-strategy matrix has 736 cases;
`NCV2_SOAK_CASES=184` covers every round with both player counts, both initial
Run-Ahead settings and both audio paths using the random strategy.
Set `NCV2_SOAK_RESET_EVERY=0` for uninterrupted
sessions (default: reset every 6,000 frames). Rendering normally samples every
sixteenth committed frame, including a speculative frame while Run-Ahead is
on; set `NCV2_SOAK_RENDER_EVERY=1` to render every frame. Audio advances every
committed frame regardless of render sampling. `NCV2_SOAK_SHARDS=4` with
`NCV2_SOAK_SHARD=0` through `3` splits cases across four processes; each writes
its own summary under the same output directory.

Failures save `crash.inputs`, initial `crash.inputs.eeprom`, `case.txt`,
`actions.txt` and `failure.txt` in a case directory. The action journal records
host resets, selected stages and Run-Ahead changes; replay uses that journal,
not the current scheduling code:

```sh
NCV2_SOAK=1 NCV2_SOAK_REPLAY=/tmp/pacarrs-soak/case-0042 \
cargo test --release -p pacman-arrangement --bin pacman-arrangement \
frontend::soak::recorded_gameplay_soak -- --exact --nocapture
```

For a private pre-handler state dump, set `NCV2_SOAK_PROBE=0x946fc` on the
case/replay command. Dumps and recordings contain private runtime data; keep
the output outside the repository and never commit it. The ordinary window
crash recorder still records cabinet controls only.

This complements the original-code differential tests; a soak passing does
not prove every game state is reachable/tested or exercise physical SDL
controllers, device audio callbacks or GPU drivers.

For a long idle check, including both ROM demo scripts:

```sh
NCV2_ATTRACT_FRAMES=60000 cargo test --release -p pacman-arrangement \
  --test attract_soak -- --nocapture
```

This runs four cases: standalone title/introduction cycling and the original
collection's demo launch context, each with Run-Ahead off/on. The collection
context sets its launch flag before Arrangement INIT; it is separate from the
standalone host's normal launch. Each case advances the requested number of
board frames and renders every sixteenth frame. The demo cases must execute
all four demo handlers and both alternating ROM recordings.
