# Core and SDL3 frontend

The library builds without host window/audio libraries:

```sh
cargo check -p pacman-arrangement --no-default-features
cargo tree -p pacman-arrangement --no-default-features -e normal,build
```

`PacmanArrangementCore` owns the board, input exchange, native task dispatcher
and reusable rendering scratch. Supply validated `RomSet` data from disk,
`RomSet::load_zip_bytes`, or `RomSet::load_candidates`. Call `step` once per
emulated frame; its pixel clocks use the 6,144,000 Hz board clock.
`FrameStep` reports CPU halt state and drained sound faults. Drain raw
85,333 Hz stereo PCM separately. EEPROM persistence belongs to the host.
`step_with_tasks` permits the existing development hybrid dispatcher.

`render_native` writes native unrotated pixels into caller-owned storage.
The output size follows the VDP display state (normally 288×224).
XRGB8888 and ARGB8888 use one u32 per pixel; RGB565 also uses one u32 per
pixel with the packed value in the low 16 bits. Scratch and warning storage
are reused. Legacy allocating render functions retain their previous output.
`render_native_with_lookahead(..., true)` runs one speculative frame with the
last supplied inputs. It clones board, dispatcher and input edge state, detaches
both sound endpoints, renders the future frame and discards the copy. Errors
propagate to the host. Committed stepping, audio, EEPROM and replay recording
continue once per real frame. A halted board renders its current state.

SDL3 is the default. Build the optional legacy desktop with
`--no-default-features --features desktop,audio,gamepad`. SDL3 omits legacy
window and device backends:

```sh
cargo run -p pacman-arrangement --no-default-features --features sdl3 -- --roms /path/to/ncv2.zip
```

SDL3 is built from source and statically linked by default. This needs CMake,
a C/C++ compiler and platform window/audio development packages.
For a system SDL3, depend on `ncv2-sdl3` with `default-features = false`.
Both frontends retain the existing CLI and headless input, PNG and WAV paths.

Settings, EEPROM, screenshots and diagnostics are portable by default: they
live beside the executable, or beside the macOS `.app` (outside the bundle).
The default path never writes to Application Support or another OS config
directory. A successful windowed launch creates `settings.toml` if missing.
Explicit `--settings` and `--eeprom` still override their respective paths.
Old OS-config-directory files are left untouched.

Additional settings.toml fields (omitted fields use defaults):

```toml
# Default: false on macOS, true on Windows/Linux. Explicit values override it.
vsync = false          # macOS example; omit to use the platform default
aspect_mode = "pixel_7_9" # native default; or "crt_3_4"
scaling = "integer"    # or "smooth"
rotation = 90          # 0, 90, 180, 270
crt = false           # optional fixed GPU scanline/RGB-mask profile
run_ahead = false     # optional one-frame speculative presentation
fix_ghost_names = true
skip_intro = false
rumble = true
volume = 100          # 0..100
muted = false
# bezel_path = "/path/to/overlay.png"
stick_mode = "4way"    # or "8way"
stick_deadzone = 0.35
```

Run-Ahead is in the ENHANCEMENTS submenu. It applies to both window
frontends and costs an extra native frame step per presentation. Headless rendering always disables it, even when the
settings file enables it.

The window requests HiDPI on all platforms. Viewport and overlay geometry use
physical renderer output pixels in windowed and fullscreen modes.
The SDL GPU renderer selects the platform backend (normally D3D12 on
Windows, Metal on macOS and Vulkan on Linux), with a standard SDL renderer
fallback if GPU initialization fails. The ARM64 build workflow
uses macOS SDK 26 or newer so AppKit can use the current native window design.
The opaque game texture disables alpha blending. Bezel and OSD textures
retain alpha blending. The OSD uses uniform scaling and the selected filter.

SDL rotates the native streaming textures, alternating two texture slots.
The renderer requests adaptive VSync, falling back to regular VSync. During
active VSync the visible game never adds a host sleep, including iterations
with no game step due: it presents the previous texture and lets the renderer
pace output. With VSync disabled, the host sleeps until two milliseconds
before the board deadline, then spins through the remaining short tail.
Paused windows only sleep. An unavailable/minimized drawable has its own idle delay.
Game deadlines follow the actual duration returned by each board step
(`pixel_clocks / 6_144_000`), including catch-up batches, rather than the monitor's
refresh rate. Slower presentation runs multiple game steps as needed;
faster presentation can reuse the previous frame. Long modal stalls and sleep have bounded
catch-up. The paused game reuses the uploaded texture.

Native live SDL audio is device-clocked: the already-booted H8 driver and
C352 move to the SDL callback, which pulls native PCM at exactly one sample
per 192 H8 cycles and resamples at the fixed ND1_SAMPLE_RATE/output_rate ratio.
There is no adaptive pitch correction or video-produced PCM ring in this mode.
Only changed mailbox/owner/parameter/gain words cross a short shared-RAM lock;
the callback uses try_lock and keeps running when video holds the lock.
Reset generations defer subsequent commands until H8 reset completes. H8
ACTIVE bits, reset status, parameter changes and faults return to the game.
Pause fades for approximately 5 ms before pausing the SDL device; resume ramps
back up without resetting the driver or resampler.

Headless, WAV, hybrid and the legacy desktop frontend retain synchronous board
sound and deterministic raw PCM. Queued Playback uses a ±0.15% correction limit,
a 1.5 s fill filter and feedback gain 0.000003. Its existing 16,384-frame ring
starts at 6,800 frames; underrun recovery fades and rebuffers. It is intended to
correct small device-clock differences, not a sustained frame-rate mismatch.
Playback tests cover drift inside this new correction budget and explicitly
require reporting for sustained 1% mismatch; frame-stall immunity is tested on
the device-clocked engine instead.
Native SDL with --no-audio also retains synchronous sound without device playback.
On macOS fullscreen requests a borderless window using
SDL_VIDEO_MAC_FULLSCREEN_SPACES=0 rather than opening a native fullscreen Space.
Whether this avoids Low Power Mode presentation throttling needs a device test.
On macOS a scoped UserInteractive process activity requests timing precision
while playing; pause and exit end that activity. It does not select CPU cores
or disable Low Power Mode.

SDL keys use `bindings`: arrows and R/F/D/G move P1/P2; LCtrl/LAlt/Space
and A/S/Q are buttons 1–3; 1/2 start, 5/6 coin; F11 or Alt+Enter fullscreen,
F9 toggles VSync and starts timing capture, F12 saves a PNG in screenshots/, Escape
pause menu; QUIT, Cmd+Q/Alt+F4 or window close quits. Two SDL gamepads supply D-pad/left
stick, Start and Back (coin). Disconnected controllers are removed before
constructing each frame's controls. CRT is an optional GPU fragment-shader
pass; an optional RGB/RGBA PNG bezel overlays the output.

For host performance diagnosis, press F9 (usually Fn+F9 on a Mac) to toggle
VSync and start `performance.csv` next to the app. Press it again to compare
the original mode in the same log; the title indicates when VSync is off.
`vsync = false` in settings.toml selects that mode at startup. This is an A/B
check for presentation blocking, not proof that an untested device's issue
is resolved. Alternatively launch the SDL binary with `NCV2_PERF=1`.
It writes `performance.csv` beside the configuration, with the build commit,
renderer, game clock, output size, game-step count, and timings for game logic,
native rendering/upload and presentation. Timing samples are aggregated over
two seconds. Each row includes its sampling duration and VSync state. Mode
changes and exit flush shorter pending intervals too. The header identifies
the build profile and audio_backend (device_h8, queued or disabled).
In device_h8 mode audio_queue_ms and audio_drops are zero because there is no
video PCM queue; audio_underruns counts synthesis failures rather than inferred
host-device starvation. Frame intervals include host sleep/wake delays, whereas
frame_ms measures loop work before sleep. Audio fields report approximate
ring fill, cumulative underruns/drops, peaks and full-scale channel-sample
counts. Full-scale samples alone do not prove audible clipping.
No diagnostic file is created
unless requested through F9 or the environment. This separates CPU
cost from output-size-dependent GPU/compositor waiting; it does not measure
GPU execution time directly.

A local capture benchmark is available without changing the game binary:

```sh
cargo run --release -p ncv2-graphics --example render_bench
```

It uses `NCV2_ROM_PATH` and `NCV2_CAPTURES` and prints native rendering time
without ROM loading. These measurements describe the machine running the
benchmark, not a different Mac or its Low Power mode.

## First launch and failures

In SDL3 windowed mode, missing or invalid ROMs open a setup window. Drop your
own `ncv2.zip` onto it. Validation errors appear in the window; another drop
retries. Q, Esc or closing the window quits. A valid path is saved as an absolute
`rom_path` in `settings.toml`, and the game starts in the same process. The ROM
archive remains in its original location, so keep it there. Headless mode keeps
reporting ROM errors on stderr.

Fatal SDL3 windowed errors use a system message box. Live sessions retain a
compact input record and the initial 2048-byte EEPROM even without `--record`.
On a frame error, caught Rust panic or CPU halt, `crash.log`, `crash.inputs`
and `crash.inputs.eeprom` are written beside `settings.toml`, replacing the
previous report. The dialog gives their paths and a replay command with the
attempted frame count. Keep all three files and use the same ROM set. Replay
with `--headless N --inputs crash.inputs --eeprom crash.inputs.eeprom` (copy the
EEPROM first because replay can save changes to it). Presentation failures may require windowed reproduction. Process termination,
power loss and aborts cannot produce these reports.

Windows release binaries use the GUI subsystem, so double-clicking does not
open a console. `--help` and `--headless N` still parse normally, but Windows
may provide no standard handles; use a shell that explicitly redirects stdout
and stderr to files, and waits for GUI executables (PowerShell `Start-Process
-Wait -RedirectStandardOutput out.txt -RedirectStandardError err.txt`). Debug
builds retain a console for interactive command-line use.

## Audio pitch and sound test API

`settings.toml` accepts `audio_pitch = "arcade"` (default) or
`audio_pitch = "gba"`. The latter raises C352 sample playback by one semitone;
H8 sequencing, video timing and output sample rates stay unchanged. The desktop
applies this setting to both synchronous and device-clocked audio.

A menu holding a `ncv2_audio::realtime::RealtimeControl` can call
`set_audio_pitch(AudioPitch::Arcade)` or `set_audio_pitch(AudioPitch::ConsoleGba)`
while playing. The chip slews the frequency step over 5 ms without restarting
voices or the device stream.

The sound-test API remains available for development, but the shipped pause
menu does not expose it: sequence IDs cover the whole collection and have no
Pac-Man-only catalog yet. A development host can pause gameplay, then call
`play_sound_code(code)` with a raw H8 sequence ID or a game START code, for example `0x10a` or `0x410a`.
Selections use service-test slot zero; a new selection fades out and resets all
previous sequences before starting. `stop_all_sounds()` fades and resets all
voices. Mute and master volume still apply. Audition mailbox feedback is kept
out of the game's shared RAM.

Call `end_jukebox()` when leaving the sound test. `set_paused(false)` also ends
it automatically. Exit performs a clean sound reset; old game music is not
restarted automatically, and new game commands work normally after the reset.
A development host must run callbacks while `is_jukebox()` is true. Callback
code never waits for the control mutex. Multiple selections before the callback receives them select the last
code.

The pause menu includes VIDEO, AUDIO, ARCADE DIPS, ENHANCEMENTS and
PRACTICE. Free Play and `fix_ghost_names` default to ON in the live frontend.
Run-Ahead and `skip_intro` default to OFF. Explicit preferences in existing
settings files remain unchanged. Headless and oracle dispatchers never apply
gameplay enhancements and headless rendering never uses Run-Ahead.
PRACTICE selects a stage directly; there is no extra World Select switch.
Practice freezes the persisted EEPROM until application exit.

The presentation gate holds the previous complete frame during a reset or
stage boot and through skipped instructions. The original board and sound
initialization still execute normally. Speculative presentation also rejects
skipped-instruction frames. This changes presentation only.

The `crt` Cargo feature is enabled by default and includes the isolated
`ncv2-sdl3::crt` module and its shaders. It uses SDL 3.4 GPU render state:
SPIR-V on Vulkan, MSL on Metal and runtime-compiled DXBC SM5.1 on D3D12.
The fixed profile applies subtle scanlines and an RGB mask without curvature.
The UI is drawn after the effect. Unsupported renderers omit the CRT control.

Build SDL without the effect with
`cargo build -p pacman-arrangement --no-default-features --features sdl3`.
Core/portable builds use `--no-default-features` and do not depend on SDL or
OSD at all. A future handheld frontend owns its own screen-fitting policy;
no desktop effects are required by the core. The legacy `scanlines` setting
is retained only for old desktop preferences; SDL uses the boolean `crt`.

`tools/build-crt-shader.sh` regenerates the checked-in SPIR-V using
`glslangValidator` and validates it with `spirv-val`. Neither tool is needed
for normal builds. Windows shader compilation is covered by a GPU-independent
unit test. Linux can test the complete pass with an offscreen Vulkan device.

The SDL host uses the same GPU presentation path with and without the CRT
feature. It explicitly limits frames in flight to one (also the bundled SDL
GPU renderer's existing default), then calls `SDL_WaitForGPUSwapchain` before
polling input each iteration. This moves the wait for prior presenting GPU
commands ahead of input sampling. It does not promise a wait for physical
scanout; image acquisition and the compositor can still add latency.
Non-VSync pacing sleeps before the next input poll. The board's input/video
ordering and speed remain unchanged. Run-Ahead is optional and disabled for
new settings; explicitly saved choices remain in force.

With `NCV2_PERF=1`, `performance.csv` includes `output_wait_ms` separately
from `present_ms`. These measure host waits, not button-to-photon latency.
For a windowed GPU smoke test, set `NCV2_SDL_TEST_VIDEO` to a working SDL
video driver and run `cargo test -p ncv2-sdl3 streaming_renderer -- --nocapture`.
Without that variable the test uses SDL's dummy software driver.
