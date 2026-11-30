# Pac-Man Arrangement

Status: **complete (v0.1.0).** The collection's system layer and every
Arrangement task handler reached in play are native. The `pacman-arrangement`
binary runs the whole game without the oracle: attract, instructions, demo,
1 and 2 player games, continue and its timeout, name entry and the ending.
Five recorded sessions (the 2026-11-24 full clear plus synthetic continue
and two-player runs) replay natively with frames identical to the
oracle-checked hybrid run, and the hybrid reports no mismatches on them. The
`hybrid` example shares the front end and checks each native call against
the dev-only oracle. See the
[runner commands](../../README.md#run).

## How the game runs on the original board

Everything in the collection is a set of cooperative *tasks* run once per
frame by the system scheduler (`ncv2_core::system`, routine `0x265e`). A
task is a 128-byte block in shared RAM with a handler address at `+28`;
handlers change that address to move between states. Tasks of kind 3 are
*objects*, which the sprite builder (`0x13fd6`) draws. The full system layer
is documented in the module docs of `crates/ncv2-core/src/system/`.

The main loop (`0x24e4`) does the following each frame:

1. Waits for the VBlank interrupt (`0x2408`). The interrupt uploads the
   sprite table, scroll, VDP register shadow and dirty palette groups, and
   advances the play statistics.
2. Runs the statistics-queue reset (`0x14c1e`) and the sound mailbox
   (`0x14792`).
3. Runs every task (`0x265e`).
4. Exchanges the handshake word with the sub CPU (H8), then copies the input
   words (`0x400004..0x400008`: P1 held, P1 newly pressed, P2 held, P2 newly
   pressed; bit 0 right, 1 left, 2 down, 3 up, 4-6 buttons, 7 start).

The H8 shares all 64 KiB of RAM. It owns the sound driver's work areas
(`0x40cb00..`, `0x409500..`, `0x40a0xx..`) and acknowledges the sound reset
request (`0x400580 = 0x5a5a`). The runners attach the native timer driver
and C352 to the live shared image. Sound advances at each emulated video
boundary independently of the input exchange, including skipped main passes.
The video duration follows the YGV608 CRTC registers. A synchronous sound
reset advances to the next timer dispatch and resumes the main routine only
after the driver's final zero write at H8 `0x156e`; initialization command
`4000` follows completion. Main-CPU-only differential tests keep their
scripted sub CPU and existing immediate acknowledgment.

The hybrid example produces the coin chime, start tune and gameplay sounds.
Device playback uses a bounded stereo queue and the existing resampler;
`--no-audio` and builds without device audio still run the complete model.
Use `--headless N --inputs FILE --wav output.wav` for a deterministic
85,333 Hz PCM capture. See [sound research](../research/sound.md) for the
clock policy, oracle checks and MAME sample-placement limitations.

### Handover from the collection shell

The shell's game-select task picks a game and mode; fp@(192) = 1 selects the
Arrangement. The shell's sequencer task `0x255b0` (block 4) then calls the
Pac-Man entry `0x3440e`. With fp@(192) set, that entry calls `0x855e4`,
which spawns the Arrangement root task (kind 2, handler `0x85628`, later
`0x8536c`) as the sequencer's child. The shell waits until the task has no
children and then returns to its menu.

In MAME this happens at frames 966-968 with the input script used for
`captures/arg-handover` (coin at 560, Start at 630 and 820, Button 1 at 900).
Capture `frame-00965` is the state just before the handover.

**Live-in state.** The oracle's `Board.live_in` and `live_in_pc` recorded
1,552 RAM bytes read before the first write in 3,574 frames from frame 965.
That window includes the launch, the instructions scene, play and the
Arrangement root's removal. It ends before the next shell screen. The
6,000-frame run recorded 2,018 bytes, which includes additional reads by
the collection after the game. To reproduce the shorter inventory with
first-reading PCs, initial bytes and video port activity:

```sh
source .deps/env.sh
NCV2_FRAMES=3574 cargo test --release -p ncv2-core \
  --test arrangement_explore -- --ignored --nocapture
```

| Measured area | Provenance |
|---|---|
| `0x400000..01`, `0x400003..07`, `0x40000c`, `0x400018..1b` | Main/H8 handshake, status and input words, watchdog and H8 coin totals. The main loop writes the handshake at `0x24f4`. The H8 supplies inputs and totals. The watchdog read is the read phase of `CLR` at `0x24ee`. The captured cabinet already accepted one coin in slot 2. |
| `0x4004fc..ff` | Two words of a shared sound command and acknowledgement (inferred). H8 startup clears them, observed at H8 PCs `0x11d0` and `0x11d6` in the local boot trace. Shell sound code such as `0x2df1e` writes the strobe and command at `0x4004fc..503`. At `0x3fbb6` the instructions scene checks that the two words agree before issuing its own command. The capture has two equal nonzero words and the cold board has two equal zero words. |
| `0x4006a0..a3`, `0x4006f0..f1`, `0x40071c..1d`, `0x400794..9f`, `0x4007a2..a3`, `0x4007a6..ad`, `0x4007b0..b1`, `0x4007ba..bb` | `0x19cd2` loads the saved statistics area. `0x19906` and the RAM clear at `0x17a56` initialize the transient part. The VBlank runs bookkeeping at `0x19934`. The reset enables IRQ1 at `0x17b44` and `0x14c1e` clears the event queue. The first read of `0x4007ba` is the read phase of the queue terminator `CLR.W` at `0x14ccc`. |
| `0x400802..27`, `0x400cb2..b3` | `0x200a` zeroes the frame counters, input shadow, hooks and RNG. `0x2408` and `0x265e` advance the counters. `0x26e8` advances the 16-bit seed by `5*x + 1` each scheduler pass, with one additional step during the system root's first pass. `0x85628` adds the sum of the first 1 KiB of EEPROM to the seed and takes the game clock from the VBlank count rounded down to a multiple of 16. |
| `0x40082c..43`, `0x400848..89`, `0x40089c..9d`, `0x405304`, `0x405306..451`, `0x409000/9030/9060/9090` (3 bytes each) | Reset sets the video globals and initial palette group, and `0x26f0` builds and uploads the shadow. The shell updates its display, sprite and scroll state through the same services. The palette reads in `0x858b6`'s successor are the read phases of clears. The longer trace also reaches video modes that read fp@(158..172). |
| `0x4008be..c1`, `0x4008c8..c9`, `0x4008cb`, `0x4008ce..cf`, `0x4008d4..d5`, `0x4008e2..e5`, `0x4008ee..ef`, `0x4008f2..f5` | Game ID and mode come from the shell selection. `0x25b7a` clears the shell/start flags before the selected game launches. `0x2178..0x229a` expands coin and cabinet settings from EEPROM, and `0x1410c` and `0x14172` initialize and maintain credits. The captured start latches and credit display reflect the earlier coin and menu navigation. |
| `0x400902..07`, `0x40092e..31`, `0x400944..49`, `0x400a20..23` | Arrangement operator options come from settings at `0x40064c..51`. `0x14e6a` loads 216 score bytes at fp@(294) if the flag and checksum match. `0xb168c` checks the primary and secondary score signatures and initializes absent tables from ROM. The secondary table at fp@(544) starts in zeroed RAM. The longer run reads more of `0x400926..9fd`, clears the flags at `0x400a12` and `0x400a92` in other game paths, and checks the zero-initialized flag at `0x400a50` before initializing scores. |
| `0x400b3e..3f`, `0x400b44..45`, `0x400b48..53`, `0x400b58..5d`, task blocks `0x400d00..404cff` | `0x32ce` numbers and links all 128 blocks. `0x26c0` installs the coin task, VDP shadow task and sprite builder, then becomes the steady-state board root. The original also installs the sequencer and rotates the free FIFO as it allocates and removes shell tasks. Allocation reads free-block links and child counts. `0x33f4` preserves locals, so `0x95434` and `0x9558c` read prior occupants' words at +0x4a and +0x26. The capture has two nonzero +0x4a words on the measured path. Cold blocks begin zeroed. |
| `0x400b60..9f` | `0x14664` clears sound requests and channel state, sets the mute word from the cabinet option and waits for H8 acknowledgment. `0x14792` flushes requests. The shell's stage `0x25a8c` also queues its selected-game sound. |

The capture has VDP mode 3, its shell name/sprite/scroll/palette tables and
graphics bank 2. The trace's first reads of VDP ports 0, 4 and 5 were on
frames 7, 7 and 6 respectively. Their first writes were on frames 6, 0
and 0. This is port-level tracking. The frame comparison checks the
contents of all four VDP tables from frame 6 of the aligned comparison,
when the Arrangement first enables the display. The earlier frames
are blanked on both paths. `0x2a26` writes the graphics bank from fp@(46). The launcher root
clears that shadow for the Arrangement and the trace writes banks 2 and 0.
CRTC registers R39–46 come from reset at `0x178f4` and the EEPROM position
settings at `0x229c..0x22c2`. The capture loader seeds the modeled mode
and page-size registers. The comparison fills in the omitted CRTC bytes
by executing the original reset with the captured EEPROM.

**Standalone boot.** `pacman_arrangement::boot(&roms, saved_eeprom)` returns
the machine at a VBlank wait with the board tasks installed and the
`0x85628` kind-2 task ready to run. It attaches the game directly to the
system root. It reads the task name, option descriptors and palettes from
the caller's ROM set. The EEPROM argument is an optional logical 2 KiB
AT28C16 array. The erased-chip path seeds the settings and statistics
through the rules of `0x18cb0`, `0x19730` and `0x19cae`. Saved settings
follow the validation, position clamps and checksum behavior of
`0x19764`. A valid saved score payload is restored. At launch, the
cabinet has no held input or coin history, the free list is fresh, the
frame counts and initial RNG seed are zero, and the VDP contains its
blank power-on state and reset palettes. The H8 is modeled as ready
with reset acknowledged. Idle and play time advance with subsequent
frames, and the caller provides input and coin pulses through the
board's normal interfaces. The tested game reads EEPROM offsets
`0x000..0x3ff` when seeding the RNG at `0x8586e`. The original later
writes score data through `0x14e26` and statistics through `0x19cae`.

The reset and launch tests compare against the original routines. The
736-frame capture comparison aligns the scripted input, the historical
coin pulse, the RNG seed and the VBlank clock at launch. It compares
active tasks and their payloads in scheduler order, translating known
task pointers to account for the two free-list histories. The remaining
differences are the waiting shell task, free blocks and allocation
history, elapsed pass and idle counters, H8 scratch and acknowledged
meter values, prior sound commands, and the shell video before the
first Arrangement uploads. The separate 3,600-frame test uses the
unaligned default boot with a scripted coin insertion. It reaches play
and the game-over exit, returning to the board tasks at the end of the
session.

### Headless display verification

The runners draw the live name, sprite, scroll and palette tables with the
YGV608 register values and graphics bank at the end of each frame. The
comparison used fresh EEPROM images and rendered both capture sets with
`ncv2-inspect render` and the same ROMs and renderer. The native binary
rendered a solid green boot image before its first scheduler pass. The hybrid
replays below also booted natively and ran the scheduler from reset.

- **Handover.** A slot-2 coin pulse on frame 1 reproduced the credit already
  present in the MAME session. Runner frames 7–31 and
  `arg-handover/frame-00975` through `frame-00999` matched at all
  64,512 pixels per frame, including the first visible title animation,
  ghost sprites, start prompt and credit count.
- **Start.** Holding P1 Start on runner frames 134–140 reproduced the
  transition to the instructions screen. Runner frames 138–141 matched
  the blank transition in `arg-start/frame-01106` through `frame-01109`.
  Runner frames 143–144 matched `frame-01111` and `frame-01112` at
  all 64,512 pixels, including the purple patterned background,
  instructions heading, high score and coloured walls. Earlier title
  animation frames differed, and the instructions first appeared one
  frame earlier in the cold run.
- **Play.** A later Start pulse at frame 300 and direction changes from
  frame 800 produced a visible maze, HUD, moving sprites and eaten dots by
  frame 900. This was a separate 1,200-frame cold session, outside the
  capture ranges above.

For example, with `NCV2_ROM_PATH` and `NCV2_CAPTURES` set, run the aligned
script from the repository with fresh output paths.

```sh
printf '1 00 00 02\n2 00 00 00\n134 80 00 00\n141 00 00 00\n' > start.txt
cargo run --release -p pacman-arrangement --example hybrid -- \
  --eeprom start.eeprom --headless 144 --inputs start.txt \
  --snapshot 7 boot-title.png --snapshot 143 boot-instructions.png
cargo run --release -p ncv2-tools --bin ncv2-inspect -- \
  render "$NCV2_ROM_PATH" "$NCV2_CAPTURES/arg-handover/frame-00975" -o mame-title.png
cargo run --release -p ncv2-tools --bin ncv2-inspect -- \
  render "$NCV2_ROM_PATH" "$NCV2_CAPTURES/arg-start/frame-01111" -o mame-instructions.png
cmp boot-title.png mame-title.png
cmp boot-instructions.png mame-instructions.png
```

### Register leaks

The scheduler saves only D0/A0 around a handler. Every other register
reaches the next handler, and the last handler's registers reach the next
frame. In the session, `NCV2_DETECT_LEAKS=1` replays oracle handler calls
with inherited registers scrambled by two complementary masks. The combination restoration handler `0x8d104` is native and declares
D1 bit 31: its level-128 call to `0x844f0` tests the inherited sign bit.
An oracle experiment scrambling each register group, then each D1 bit,
confirmed this exact mask. Ghost movement `0x898cc` is native and declares D1
bits 0–7, full D4/D5 for the full item-record-pool fallback, and D7
bits 16–31. Its entry wrappers declare the forwarded full D1. The native movement handler `0x90b4e`
declares D1 bit 31 (through `0x90a78` / `0x844f0`) and D7 bits 16–31
(the longword spill at `0x9159e`). Its differential tests also compare
these inherited bits on return. The native palette fader,
`0x84d98`, declares D1 bit 31 as its sole inherited input and the session
checks that bit against `Machine::residue` before every call. The root's
per-frame handler `0x8536c` preserves that bit. Its ring rotation writes
only the low byte of D1, and `0x94fc6` also preserves the upper bytes.

- `0x898cc` (ghost) stores the low byte of D1 at `0x8994e`. When
  `+58 < 497`, it stores the byte left by the previous handler (normally
  `0x9321c`).

## Quirks

- Mirror contact (`0x8c0c4..0x8c10e`) pauses and clears movement caches on
  the source ghost at task +124. The mirror keeps its own `0x8e314` handler;
  assigning the ordinary collision handler to kind 48 reaches invalid sprite
  family data on a subsequent frame.
- The original boss constructor (`0x88384` -> `0xb6d74`) bypasses the ordinary
  ghost countdown and assumes a palette-group table from the preceding maze.
  A direct practice boot must wait for round screen setup before allowing it
  to run. This host-only delay selects the same boss palette as round 22 -> 23.

- Freeze-eaten ghost `0x8c63c` saves its current code into the high sprite
  byte, then continues at `0x8c64a`. The animation wraps the low nibble to
  frame 4, never 0; the frozen interval uses the bob-table offset without
  the ordinary attribute adjustment. Expiry restores the saved handler.

- The ghost-family selector at `0x8ba38` contains direct `0x8bb38` entries
  in addition to sprite-family constructors. During a turn (`+101 != 0`,
  `+54 != 2`) these go directly to rotation without reading a sprite table.
  Oracle tests cover both frame parities, frame wrap, minimum-frame wrap,
  and clearing the turn flags on the target frame.

- Freeze-item follower `0xb2e6a` adjusts the byte at `+48`, after copying
  the parent's priority word, by two. A word adjustment changes the wrong
  byte. On expiry it resets palette buffers from the ROM and restores
  ghost art, keeping returning-eyes offsets separate from ordinary ghosts.

- Timed effect `0xb2908` masks D0 to 63 before its later mask to 127.
  Both sound requests therefore use the same 64-count cadence, rather
  than independent 64- and 128-count cadences.

- Ending palette task `0xb94bc` computes a new intensity in D1 without
  writing it back to task +78. It reverses the direction at 129 and 240,
  and transforms 14 colours for its requested count of 13.

- Collision handler `0xaf5ee` retains inherited D4/D5 coordinates when the
  linked-object head at `0x406e88` is null. Its `0xaf6fc/0xaf75a` helpers
  allocate effects with `0x33f4`, retaining unused object fields. Allocation
  overflow parks the task, then the RTS at `0x8426a` consumes saved register
  data; the native implementation records this as `Halt::CpuFault`.

- Scrolling object `0xb6bc6` wraps the first integer coordinate to nine
  bits but wraps the second only at the signed -296 boundary. It changes
  only D1's low byte when advancing animation, preserving the inherited
  upper 24 bits. The countdown uses signed subtraction flags: an incoming
  `0x8000` expires despite its decremented value being `0x7fff`.
- Boost particle allocation failure at `0x90d96`, reachable through the
  slope handlers' ordinary-movement tail, retains the transformed input
  byte in D5. The early return must publish it before collision setup.
  Verified by a differential full-pool case.

- Mirror collection `0x96036` preserves row bit 5 with mask `0x1f003f00`
  when erasing an item tile. A five-bit row mask changes both the selected
  tile and VDP R#1. Verified by differential tests and replaying live-call
  mismatches after correcting the mask.
- The mirror power-item fallback at `0x963fc` cannot execute from this
  caller: the sound code in D0 remains in `0x100..0x1ff`, so its right
  shift by four always gives a nonzero pulse. All other instructions in
  the newly ported handler paths are exercised by differential tests or
  the recorded session; this fallback remains statically checked.
- Map animation `0x9f192` subtracts six from the X position twice when
  phase 12 first installs `0x9f1f2`; later departure calls subtract six
  once. The animation delay uses a signed byte comparison, including the
  subtraction overflow at `0x80`. Verified by differential tests.
- Ending setup `0x8ede2` calls the register-saving background entry `0xa6dc2`.
  If that entry cannot allocate its task, the diagnostic's RTS at `0x8426a`
  consumes saved D0 as an odd return PC before the MOVEM frame is
  restored. Its low word is 25; the incoming high word is retained. The
  native path halts there; its RAM/VDP state is checked against the oracle
  stopped immediately before that RTS.
- Ending follower setup `0x8f636` clears the upper word of D7 before
  allocating any followers. Allocation failure retains the remaining loop
  count; differential tests compare randomized incoming register residue.
- Dash tile-kind comparison `0x8d552..0x8d560` retains the map index's high
  byte when loading the tile into D0.b. The word shift therefore suppresses
  the extra slowdown when those retained bits are nonzero.
- Trail emitter `0x8d6ee` uses `spawn_keep` and leaves the child's direction
  byte at +64 untouched, even though `0x8d7a4` reads it. Differential tests
  preserve and compare the uncleared block contents.
- Revival animation `0x89536` includes a zero-attribute record branch, but
  the five fixed ROM streams at `0x89652`, `0x8969e`, `0x89703`, `0x89768`
  and `0x897cd` contain only attributes 1 and 2 before their terminators.
  The zero-attribute branch is preserved but has no reachable record in
  these streams (verified by walking the ROM records).
- Ghost particle `0x8cac8` overwrites its addition of three to +124 with
  the old +124 value shifted right three bits. Its +78 countdown is never
  reloaded; inversion occurs when the prior signed byte is at most one,
  including the negative half of each wraparound cycle.
- Recovery rotation `0x8ca06` clears `global(108)` and `global(112)` at
  `0x8caac`/`0x8cab0`, rather than the object's own position history.

- Ghost entry turn `0x88dd6` uses full-register MOVEQ when wrapping
  candidate frames; inherited D4/D5 high words are cleared on those branches.
- Combined ghosts entering fright use the ROM byte lookup at `0x892fa`,
  including during entry turns and exit movement. A zero entry retains the
  previously masked frame.
- Ghost wall probing at `0x8b63e` adds six to a byte, wrapping at Y=250;
  dash entry bypasses coordinate publication but retains tentative positions
  in D4/D5 and the map row in D1.
- Player speed adjustment `0x90ea6` skips the RAM write when the temporary
  speed equals the target, even after the frightened-speed increment of five.
  Early collision exits also retain the D1 byte produced by SMI at `0x90f26`.

- Prompt approach `0x95776` tests visibility against start flags masked to
  three bits; subsequent prompt states test the full word. Bit indices 3
  and 4 therefore remain invisible during approach even when those flags are set.

- Rejoin wait `0x94ebe` decrements the timer even after clearing it for a
  restart request. Its signed `BLE` observes subtraction overflow: input
  `0x8000` expires despite storing `0x7fff` after the decrement.

- Shared fade-in task `0x3726` retains task +62 on initialization; fade-out
  `0x36dc` sets it to `0x4000`. Both use wrapping word arithmetic and signed
  clamps, then call register-preserving palette scaler `0x3590`. Direct oracle
  tests cover nonzero initial accumulators and word overflow.

- Bonus score glyph selection `0xa68aa` compares the masked word
  `D1 & 0x0f00` with `0x7650` at `0xa6a92`; that equality cannot hold.
  Invalid scores draw the ROM diagnostic then loop at `0xa6dc0`.
  A failed glyph allocation draws and parks the parent, then faults at
  the unbalanced RTS `0x8426a`. Bounded oracle comparisons check both
  paths and their outgoing register residue.
- Bonus collision `0xa673a` accepts wrapping coordinate differences
  from -3 through +2 on both axes. It retains the incoming high words
  of D4/D5 when loading its own position. The exercised scene has
  a ghost list; with an empty list the original instead uses inherited
  D3/D4/D5. Direct tests supply and check that empty-list input too; the
  session checks forwarding on its normal ghost-backed scene.
- Item pickup `0xb1e84` also uses inherited low words of D3/D4/D5
  when the ghost list is empty. D3 then controls its collision countdown.
  Its seven effect branches include seven-particle allocation, a duplicated
  dispatch target, signed palette indices and a silently optional freeze
  sprite. Allocation paths that save A5 or registers fault at `0x8426a`
  after drawing and parking; invalid score glyphs loop at `0xa6dc0`.
  Generated direct-board tests cover those halts and outgoing residue.
- Target motion `0xb2b48` retains the dividend on either unsigned division's
  quotient overflow, including the divide after logically shifting a negative
  sine. A zero span faults at `0xb2bd4`. Its allocation overflow has a balanced
  return and parks normally; marker helper `0xb91c0` instead saves registers
  and faults at `0x8426a` on the same overflow service.
- Paired shape transitions `0xb02f2`/`0xb0a76` preserve a DIVU dividend
  on quotient overflow and fault on a zero span at `0xb03d2`/`0xb0b5e`.
  Completion of compression selects another ROM stream and recomputes the
  height after clearing it. Their final map searches give opposite sides
  priority and retain the three-iteration fallback. Oracle tests cover every
  instruction in both transition sequences.
- Strip handlers `0xb3658` and `0xb3cc6` call the player sprite entries with
  inherited D5 as the art mode. Their two-by-two VDP tile writes include
  register reads and byte wrapping; generated comparisons check those port
  operations as well as task RAM.
- Burst `0xb8398` repeats Y in its second wide arrival test. Its intervals
  around 124 and -128 cannot both match, so the speed-128 branch is
  unreachable. Burst offsets sign-extend the low byte of each ROM word
  before shifting. Marker search `0xb9a50` loops at `0xb9a7e` if the chosen
  map row has no marker; its saved-register overflow faults at `0x8426a`.
- Raster uploader `0xb3886` is installed in the VBlank hook slot. Its normal
  routine leaves D1/D7 scratch values, while the interrupt restores the
  incoming task registers. Both entry contracts are compared to the oracle.
- Counter stream `0xb71c8` increments +74 twice in phase zero, once in the
  other three phases. Its ordinary task-allocation overflow has a balanced
  return; setup `0xb6e3e` retains its earlier allocations and count increment
  when a later allocation fails. Generated tests cover all four dispatch
  branches and each setup capacity boundary.
- Ending letter motion `0xb5124` decrements its word timer before moving,
  then decrements it again through `0xb519e` on arrival. A delay of two
  can therefore advance the offset animation on the landing invocation.
- Result-row initializers `0xb51c8`, `0xb549e` and `0xb572a` silently
  continue to draw their captions when their optional icon cannot be allocated.
  Score drawing `0xb5a50` displays seven packed digits, skips the highest
  nibble, and forces the final zero even when every earlier digit is zero.
  The third row doubles its packed award with decimal carry before crediting
  it; generated cases check the carry and the separately capped total score.
- The three ending companions compute a sprite frame in their synchronized
  wait states (`0xb9ef2`, `0xba0e2`, `0xba2be`) but omit its store; their
  colour still cycles. Effect helper `0x95b08` toggles its D7 colour three
  times even when allocations fail. The new companion callers forward that
  low word, preserving the incoming high word, and compare it to the oracle.
- Contact helper `0xb8c30` uses BPL and then BLE from the same byte decrement.
  An initial byte `0x80` becomes `0x7f`, passes BPL, and still takes the
  handler-replacement path because BLE observes signed overflow. Generated
  oracle cases check this boundary.
- Lettering allocation `0x9861a` parks its controller on exhaustion,
  retaining the objects already allocated. This direct jump has a balanced
  stack and returns normally. All eight failure positions are oracle checked.

- Continue grayscale `0x94f22` transforms its source in place; A1 is unused.
  It floors each weighted RGB component separately before combining them.
  The continue animation `0x94c5e` / `0x94d2c` replaces only D1's low
  word while decelerating, but clears all of D1 when the speed becomes negative.
  The timeout fade copies 21 palette bytes; the countdown copies 28.
  Exhausted timeout allocation `0x985b6` leaves A5 at its parent: the caller
  rewrites that parent's handler and timer, then faults on the odd longword
  read at `0x94a74` when its source pointer was zero. An oracle comparison
  checks the writes and the native halt.

- Intermission effects `0x87a12` / `0x87a98` use signed subtraction flags
  for the byte delay: decrementing `0x80` to `0x7f` still draws. Spinning
  `0x87996` zero-extends its speed before shifting, and preserves D1
  bits 16–31 during frame updates unless the frame wraps. Randomized
  oracle comparisons check these boundaries and outgoing residue.
- Combined ghost animation `0x8cfbe` parks its parent on allocation
  exhaustion, leaving the stream pointer and spawn counter unchanged.
  This jump has a balanced stack and returns normally. `0x8d104` rotates
  on alternate ticks; its byte subtraction tests N alone when resetting
  the delay. Word speed addition wraps before the unsigned 496 clamp.
  Randomized oracle comparisons include these boundaries.

- Ghost combination `0x8cd1a` rotates only on odd game-clock ticks and
  merges only when its full flag byte equals three. `0x8ce58` saves and
  restores the partner's colour as a word, while later palette selection
  sign-extends the ROM colour byte (verified in the listing).
- Attract title setup `0x85a8e` stores `0x1948` at `0x407010` before
  comparing that fixed buffer offset with `0x4300`; its early return is
  unreachable. The first moving lettering copy on the left receives
  priority word 8, while the second receives it on the right. Task
  exhaustion silently skips these lettering objects; later named actor
  allocations draw the diagnostic and park the title task.
- End-of-game ranking `0xb1980` compares packed scores as signed longs,
  while `0xb1926` uses an unsigned comparison when resolving the two
  players' final ranks. Zero score digits format as eight spaces.
  These cases and all stage suffix branches are checked against the oracle.

- Intermission display `0x86978` forwards D1's upper 24 bits and replaces
  only its low byte with the coin price through `0x871c0`. Free-play price
  255 skips the numeric counter entirely. Debug score output `0x86c6e`
  compares its digit bytes as signed values, and subtracts 192 again
  when character remapping carries. ROM lookup `0xb1aa6`
  masks the character index to seven bits.
- Instructions sprites `0x3f6c8` / `0x3f74a` copy the full word at +48
  and increment it, including its high byte; the low priority byte lives
  at +49. They toggle visibility on their initialization call too.
- Instructions score `0x3f7ca` expires on unsigned countdown underflow,
  after 61 updates from its initial value of 60. Its position advances
  by a quarter pixel on the final update before task removal.
- Scene setup `0x3e396` clears only the first RGB triplet after loading
  the sixteen palettes. Rectangle drawing `0x3fcfe` preserves its data
  registers; the caller's low words in D4/D5 remain zero/one.
- The `0x3e396` exit resets sound synchronously. The hybrid example
  checks the 68000 teardown with the scripted acknowledgement, then
  replays the verified exit with the attached H8.
- Eating a ghost replaces D5's low word with the score-table offset
  (`0x8c23a`). The streak cap clears the high word too. The fifth-ghost
  branch (`0x8c6a6`) leaves its count of vulnerable ghosts in D5.
- Combined frightened ghosts use the shared movement and collision tails too.
  The `0x8c148` catch path awards the score twice, counts two catches, and adds
  "x2" glyphs at `0x8c458..0x8c57a`; its player-speed comparison counts the
  second catch before the global streak is incremented. The boosted collision
  tail `0x8c990` leaves the sprite bank in D1.w even when its frame needs no
  change. These paths are checked by constructed movement fixtures for
  `0x898cc`, `0x89890` and `0x8989e`, alongside frightened and returning-eye states.

- Fatal native execution is recorded in `Machine::halt`. Object expansion
  `0x9e8c6` writes the 251st record, draws the ROM diagnostic and parks at
  `0x9e990` before writing that cell's map byte or the final count words.
  Effect allocation failures `0x95f10` / `0x936f0` draw and park the task
  through `0x84234`, then halt at its unbalanced RTS (`0x8426a`), which
  consumes saved D1 / D0 as an address. Bounded oracle tests compare RAM and
  VDP before these fatal transfers. Tasks cease while VBlank uploads and
  frontend presentation continue; the frontend reports the halt once.
- Palette loader `0x843da` consumes its nonzero count only on selected
  banks; zero instead scans all sixteen mask bits and advances ROM source
  over unselected banks. Nonzero-pattern oracle tests cover short counts.
- Prompt movement loads the target into D1's low word before testing for
  crossing, preserving its upper word; crossing sign-extends and swaps.
  Scatter loads acceleration into the low word. Outgoing residue is checked
  after every native handler on the union of all known reader bits.


- Independently ported ghost movement blocks preserve the original XOR
  velocity (`speed ^ -1` gives `-speed-1`), signed countdown overflow at
  `0x89dfa`, and the full-byte neighbour lookups at `0x8b68a..0x8b838`.
  Those neighbour lookups differ from the initial tile lookup, which
  shifts the tile byte right by three. The last neighbour probe omits
  the zero-byte guard. Differential block tests verify these operations.
  These blocks now form the native handlers `0x898cc`, `0x89890`, and
  `0x8989e`, including steering and kind-specific action entries.
  The original block tests execute 720 of the 721 listed
  instructions in the newly translated ranges (the exception is the
  exhaustion jump at `0x8cce6`). The ranges are `0x893a2..0x89406`,
  `0x89988..0x899e0`, `0x89d5e..0x89fde`, `0x8b3fa..0x8ba1a`, and
  `0x8cb12..0x8ccee`, with exclusive upper bounds.
- Ghost round-end particle allocation at `0x8cc76` follows the existing
  `task::overflow` path when all blocks are occupied. This exhaustion
  branch is implemented but unverified, as are other ports' exhaustion
  paths. Round-end particle spawning with available blocks is checked
  directly against the oracle.
- Tile animation initialization `0x96786` clears task word +56 twice,
  leaving +58 stale. Negative upload records advance by two bytes rather
  than six. Both behaviors are checked by randomized oracle comparisons.
  Its diagnostic guard is statically unreachable: `(task + 106) - task`
  is always 106, below the 124 limit for valid task addresses.
- Tile animation `0x968e8` uses the old flags to decide whether to draw
  on the tick that starts an animation. Its VDP longword write reaches
  two adjacent 8-bit ports; only the high byte of each word is delivered.
  Randomized comparisons cover all four animation stream dispatches.
- Round item selection `0xb1c90` can decrement `0x406f9e` twice on the
  special round branch before substituting the fallback item. Verified
  with randomized oracle cases including zero, one and two remaining.
- Round control `0x97350` preserves the palette helper's register-save
  behavior and forwards its final D1 to the following ghost task. Its
  frame clocks saturate at 65535. Session leak detection and randomized
  timer, completion and item states verify the port. Allocation failures
  use `task::overflow`; paths requiring the full task pool remain unverified.

- Ghost movement entry `0x898cc..0x8997c` preserves inherited D1 below
  speed 497 and copies its low byte to +98 on frightened-state entry.
  At speed 497 or above it replaces D1's low word with the ghost kind
  before the store. The standalone native entry prefix is checked against
  an oracle run stopped at `0x8997c`; the full native handler also passes
  the session with register-leak checks.
- Collision pause `0x8c114` clamps unsigned countdowns of 41 or above to
  12 before decrementing. A zero countdown wraps to 65535. On expiry,
  its transition reset uses a signed comparison against 8. Its sprite
  tail enters at `0x8ba2a`, preserving depth rather than recomputing it.
  Verified by the session and randomized boundary cases for the two
  instructions the session misses.
- Disappearance `0x93a8c` adjusts only the sound code's low byte in
  two-player mode: player zero subtracts one, player one adds one.
  Its waiting path preserves all of D1 through `0x936a4`/`0x936f0`;
  the statistics path instead leaves the full register equal to one.
  Animation `0x93b18`/`0x93bb4` replaces only D1's low byte, including
  its terminal byte. All four disappearance entries declare the forwarded
  inherited register and randomized oracle comparisons check full D1.
- Disappearance countdowns branch using the signed subtraction flags.
  An initial word of `0x8000` expires despite the wrapped result `0x7fff`.
  Differential cases verify this edge and the parent-life decrement.
- The terminal frame of `0x93bb4` restores chained ghost state/speed
  asymmetrically: kind zero retains state 3 at +95 and takes the word at
  `0x406f60`; nonzero kinds clear state 3 at +95 and +54, restoring speed
  only when +54 was 3. Randomized terminal-frame cases verify both paths.
- Continue setup `0x93dda` emits eight score nibbles, suppressing leading
  zeroes except the last digit. D1 holds the OR of only the first seven
  nibbles on early returns. Two-player exit `0x94d94` preserves full D1.
  The palette conversion `0x94f22` writes back through A0 even though A1
  is also supplied. Verified by randomized oracle comparisons.

- Frightened-state restoration `0x891fa` restores the saved state byte,
  clears +99/+100, and leaves D1's low word equal to the old sprite bank.
  Special ghost kinds 32–44 use `0x8931a`: sprite codes below 192 and
  reduced frames above 11 leave the original code in D0, even though D3
  changes. Its later comparison against 80 cannot succeed after masking
  D3 with 31. Verified by direct randomized oracle calls (all 58
  instructions in `0x891fa` and 19 reachable instructions in `0x8931a`);
  the eight instructions behind that impossible comparison remain unexecuted.
- Item overlay retirement `0x9398a` clears bit 7 at A0+4 on a tight
  collision. Same-call entry from `0x937f8` still has the item-record
  pointer in A0. Scheduled entry instead has the scheduler object-list
  cursor in A0. The native entries retain this distinction.
- Item overlay collision uses asymmetric player X windows (0..3), and
  centered chain-object X windows (-2..1). The latter leaves D1 two
  larger than the coordinate difference. Randomized differential calls
  verify this register side effect as well as memory and video.

- Overlay `0x9321c` leaves all 32 bits of D1 unchanged. Its visibility
  cycle writes only the low byte of +52; the offscreen early return clears
  the whole word. The sprite correction for facing 2 uses a signed height
  and a different clamp for parent kinds above 16. Verified by randomized
  differential calls.

- In `0x88dd6`, matching sprite banks skip initialization of D4 and D5.
  The following equality checks use their inherited low words. The native
  handler declares those inputs and the session checks their values.

- Entry turn `0x88dd6` compares the full sprite word against 15 when
  rotating backwards, whereas `0x88ed8` compares its low nibble against
  15. The bank-mismatch path also compares its adjusted frame (including
  the bank) against 11. These arithmetic quirks are preserved.
- On catching the fifth ghost, `0x8c6a6` uses D0 left by the score-sprite
  allocation (3), rather than the points value. The boost duration becomes
  one after the shift and minimum. Randomized differential calls caught
  and verified this distinction.

- Entry continuation `0x88cb8` consumes five-byte ROM animation records,
  then changes to `0x898cc`, creates the `0x90a00` child and immediately
  runs the shared ghost sprite and interaction tail. The initializer
  `0x88bc8` now shares that decoder. Verified by the session.
- The ghost entry tail ports specialize to the five kinds constructed by
  `0x88384`, `0x88856` and `0x889e6` (0, 4, 8, 12 and 16). Allocation
  failure uses `task::overflow`; full-pool paths remain unverified and
  are deliberately excluded from the differential cases.

- The shared service boot entry `0x17a30` clears `0x400600..0x410000`,
  including its own saved stack words. It keeps two statistics timers
  and the continuation in registers during the clear. Reading valid EEPROM
  can subsequently replace the continuation. The entry tail-jumps to that
  address.
- The service erase entry `0x198d4` writes 512 words of `0xffff`, then
  falls through into the same fill again. The EEPROM writer skips matching
  bytes, so the second pass produces zero chip writes. Settings restore
  `0x19764` repairs invalid options first and defers any checksum repair
  until a subsequent validation.
- Service text uses the low 8 bits of each coordinate for VDP register
  writes while advancing the full 16-bit cursor. The `0xfd` control
  advances one column without issuing a VDP write.

- Allocation failure in `0x95f10` and `0x936f0` jumps to `0x84234`
  while MOVEM-saved registers remain on the stack. The overflow routine's
  RTS therefore consumes saved register data as its return address.
  Prior direct oracle calls at the live-task limit reproduced an F-line
  trap at `0x00008e` for `0x95f10` and exception vector 12 for `0x936f0`.
  Native ports now draw the overflow message, park the task and record
  a CPU-fault halt at the unbalanced RTS. Bounded oracle comparisons in
  `tests/fatal_paths.rs` verify all pre-transfer RAM and VDP writes;
  execution does not continue through the corrupted return address.
- Movement uses wordwise XOR with the direction vector, rather than
  multiplication: a vector of -1 complements the speed, so its magnitude
  is one larger. Its minimum 256-unit Y probe can be replaced with the
  original subpixel step after collision resolution. Verified by the
  randomized movement differential test.
- The bumper helper `0x95b08` leaves D7's low word equal to the player's
  colour XOR 1. The caller uses that value for its next coordinate probe.
  `0x95f10` returns 376 in D0 when its incoming speed is below 376, even
  on frames without a spawn. Both register side effects are verified by
  differential calls through `0x90b4e`.
- The transition at `0x91598` spills the full D2/D7 longwords into scratch
  RAM. D2's upper word contains the tentative Y fraction, and D7's upper
  word can come from the previous handler. Randomized tests vary those
  inherited D7 bits and check the RAM spill and returned residue.
- Item effect `0x936f0` obtains its colour byte from the configuration
  pointer at `0x406b62`, which points into ROM during the session. The
  native helper reads ROM through `Program` and also supports RAM-backed
  configurations used by its routine tests.


Original behaviour reproduced on purpose. Each entry says how it was
verified.

- The palette fader `0x84d98` sets only the low byte of D1 before calling
  `0x844f0`. At level 128, inherited bit 31 selects the wide copy. It
  copies one extra 16-colour block when the request has a full block. Its
  nonzero tail `r = count % 16` copies `4 * ((r - 1) / 4) + r % 4`
  colours using integer division. A 16-colour request thus writes 32
  colours. An 8-colour request writes 4. The handler marks the requested
  group dirty even when the write spans two groups. It zeroes D0–D7 on
  return. Verified by
  the ROM paths at `0x84736`, `0x848d4`, and `0x851dc`, and by the
  randomized palette routine and handler tests.
- The bytewise paths of `0x844f0` decrement the block count both at the
  loop head and at the bottom. They process half the full 16-colour
  blocks rounded up. A nonzero remainder processes one extra colour
  because of the jump table entry points. For example, a request for
  32 colours writes 16, and a request for 33 writes 18. Verified by the
  ROM paths at `0x84514`, `0x8490c` and the palette routine test.
- In `0x84d98`, a target byte of `0xff` forces a refresh using the
  current level and replaces the target with that level. Values 129
  and above are incremented as a byte for the transform only.
  Queue commands run after the fade and write palette bytes without
  setting dirty bits. A zero code word ends the stream and the handler
  then clears `0x406b22..0x406b62` (exclusive end). Verified by the
  ROM and the randomized palette handler test.
- The handlers at `0x9ee28` and `0x9ece4` inherit D1 bit 31 through their calls to
  `0x9ef24`. The word write at `0x9ef46` preserves that bit for
  `0x844f0`. At level 128, a set bit copies one RGB colour to
  `0x4068b7` and a clear bit copies two. A probe of the original handler
  flipped each bit of D1–D7 individually on this path. Only D1 bit 31
  changed the resulting RAM outside the stack.
- The name-table fills `0x842d2` (plane A) and `0x842ba` (plane B)
  reset R#1 after every 64 writes, including the last row. In 8-bit
  64×32 mode, the last tile advances the hardware pointer to the other
  plane. The routine returns with R#1 selected and X auto-increment
  enabled. Verified by the randomized plane-fill test and a subsequent
  name-table write.
- The upward text loop at `0x841ce` uses the caller's R#0 selection. It
  decrements the full byte read from R#0 after each tile. A decrement
  from zero therefore writes `0xff`, which also changes the plane and
  auto-increment bits. Verified by the randomized upward tile test.

- The transition helper `0x9ef24` can kill its own task and return to
  `0x9ee28`, which continues writing task locals. In particular the ramp
  byte becomes `0xff` after the kill. Verified by randomized differential
  tests with no live children.
- The arriving object's `0x9f03c` masks the full Y position to 24 bits
  after moving, and snaps only the integer words on arrival, preserving
  fractional coordinates. Verified by the session and the randomized
  minimum-speed test.
- Transformation particles (`0x95434`, `0x9558c`) retain fractional
  coordinates from reused task blocks: `spawn_keep` does not clear locals.
  Only the integer coordinate words and animation counter are initialized.
  Verified by randomized transformation/particle differential tests.
- The transformation delay uses a signed byte subtraction with overflow
  flags: an initial `0x80` proceeds even though the stored result is `0x7f`.
  Verified by the randomized transformation test.
- Prompt exit speed (`0x959f2`) wraps as a word. Its signed comparison
  against 32767 cannot take the clamp instruction at `0x95a00`.
  Verified from the instruction and randomized overflowing exit speeds.
- Transformation palette pulsing (`0x90a78`) preserves inherited D1 bit
  31 into `0x844f0`; handlers `0x953c8` and `0x953e4` declare that input.
  Verified by differential tests with both bit values. Prompt target
  arrival (`0x957f8`, `0x95904`) sign-extends and swaps D1; native code
  records that value for subsequent readers.

- Score snapshot handler `0x906a0` changes its continuation to `0x906aa`,
  bypassing the phase-4 snapshot check on subsequent calls. Player-two
  counter destinations are `0x406f14` and `0x406f18`, despite its score
  delta buffer being four bytes after player one. Verified by randomized
  differential tests of both player indices.

- Player start `0x900d4` writes the complete credit-redraw address into
  D1 in phases 0 and 8 before replacing its low word with the player index.
  Other phases preserve the inherited upper word. This affects the next
  palette fader; verified by the session's inherited-register check.
- Player spawn `0x9042e` dispatches on four times the byte-wrapped
  `2 * playing[0] + playing[1]`. Values above 12 draw eight diagnostic
  hexadecimal digits instead of spawning. A zero dispatch leaves the
  handler unchanged. Verified by randomized oracle comparisons.
- The player-start text sequences use stacked return addresses to continue
  after inline ROM strings. Both text rows run before score initialization
  (`0x900d4`) or life display/spawning (`0x90314`). Verified by the session
  and randomized differential tests for both players.

- Round setup `0x9ddc6` builds the random seed from the round's low byte
  repeated in both bytes, XORs with `0xabcd`, then rotates right three.
  Verified against all 23 ROM round descriptors with randomized state.
- Object-record construction `0x9e8c6` compares a value masked with `0xe0`
  against `0xb0`; the special record path is therefore unreachable. Its
  overflow diagnostic parks forever at `0x9e990` after drawing text.
  An exploratory 251-object oracle call exhausted its 50-million instruction
  limit; the listing confirms the self-loop. Valid round data stays within
  the 250-record limit; the native helper asserts that precondition.
- In `0x9e1e4`, allocation failures for the optional objects at
  `0x9e450..0x9e62e` are skipped; other object allocation failures park the
  parent. Verified with consistent task lists leaving 1..23 free blocks.
- The special renderer `0xbaad8` writes 8 and then 9 to fp@(64), leaving 9.
  Its tile stamps leave R#0 selected, and the outer loop decrements the
  currently selected register. The first colour comparison reads the
  preceding `0x40808a` value. Verified by randomized differential rendering
  with both `0x408028` settings and randomized tile colour bits.

- Entry effect `0x88d2c` decrements its timer as a signed byte with
  overflow flags: an initial `0x80` takes the reload/rotation path. It
  rotates the full four sprite bytes left by eight bits. Verified from
  the listing; the session exercises both timer branches and retirement.

- Ghost construction `0x88384` initializes five shared pointers even while
  its countdown is pending. It sets the sprite kind word at +20 and then
  overwrites all eight name bytes from ROM. Replacement `0x889e6` similarly
  overwrites the last name word with the relative task offset. Verified by
  randomized differential tests, including exhausted allocation pools.
  Release helpers preserve D1's upper word while replacing its low word
  with half the signed spacing; replacement search can first load the
  full candidate pointer. Randomized comparisons also check the full D1
  result for subsequent inherited-register readers.
- The ghost setup missing-marker diagnostic returns to a self-loop at
  `0x8843c`. The native implementation asserts that a marker exists;
  ordinary round data supplies one. Verified from the recursive listing.
- Entry initializer `0x88bc8` receives stream `0x8eb22` and a zero byte
  timer from both constructors (`0x88892`, `0x88a6a`). It consumes the first
  five-byte record. The second child's priority copy overwrites the first copy's decrement.
  Verified by randomized allocation comparisons. Terminal animation processing and its tail dispatch
  are reached on later calls to `0x88cb8`, which is now native.
  Both entry points share the native decoder. Verified by the constructor
  listings, session, and randomized allocation tests.

- Ghost steering keeps six packed cell bytes at task +108..+113. A repeated
  cell can set the signed recovery byte at +100 to -1 and the distance
  timer to 60. Equal absolute target distances choose the vertical
  preference; frame-selected escape preferences have their own ordering.
  Direct oracle comparisons verify the tie, all exit masks and cell-history
  branches.
- The kind-36 action at `0x89b4c` subtracts the ghost's X from itself.
  Its range check therefore uses only Y distance. This is preserved and
  checked through the original kind dispatch and special entry.
- The full 250-record item pool branches from `0x8d9d0` into the movement
  targeting body with inherited D4/D5 and an exit mask equal to the
  direction. Its return resumes the caller at `0x89c18`, which then enters
  normal movement. Four direct oracle cases verify this fallback with
  explicit inherited coordinates; this is distinct from task exhaustion.
- Movement's leaked registers include fraction words moved by SWAP and
  the longword shift used for maze probes. Sprite turning, bobbing and the
  player overlay also change D4/D5. Setup `0x88384` now retains its spawn
  coordinates in those registers. The session checks the declared inputs;
  differential tests additionally check the newly needed output bits.

- Tile animation `0x968e8` leaves D4=1 and D5=0xe0 after scanning
  records, with D5 bit 16 tracking the last selected shared stream.
  Phase 8/12 and divider >3 exits preserve both registers. Initialization
  `0x96786` first sets D4=1 and the low word of D5 to 0xe0, preserving
  D5's upper word if its tail tick returns early. These values reach ghost
  movement through release `0x88856`/retry `0x889e6`, which preserve D4/D5
  on every exit (including allocation failure). Listings and differential
  tests verify these outputs; the 3,600-frame session and standalone boot
  exposed the missing animation writes.

- The mirrored arc setup (`0xaf9d6`/`0xb00ca`) packs the signed DIVS
  remainder before an arithmetic long shift, then negates only the low word
  for negative results. The motion phase uses a logical shift of an extended
  signed sine and retains the dividend on DIVU quotient overflow. Generated
  oracle cases verify these details and the zero-divisor CPU faults.
- Arc finishers (`0xafc34`/`0xaff68`) can create `0xb0064` on their parent
  to mask input for six frames. Allocation overflow parks that parent and
  returns before the actor's remaining resume fields are written. The arc
  callers also forward D2 and D7 from `0x90a78`; its early palette paths
  retain a ramp value in D2 and always leave D7's low word at 128.

- The paired approach paths `0xb2b48` and `0xb9660` share their geometry,
  but use acceleration 4/6, height offset 8/4, and different allocation
  names. Their zero-span DIVU faults occur at `0xb2bd4`/`0xb96ec`.
  The return's arrival window is the signed-wrap interval [-5, 4].
- The short shake `0xb8a58` emits sparks while its signed phase is at most
  three. Allocation uses its parent; overflow parks that parent and exits
  before advancing the shake's phase or timer. The pre-bounce animation
  `0xb7e80` launches only when sprite 66 meets a two-frame delay.

- The ending presentation delays `0xb5b74`, `0xb5ce6`, `0xb5d2e`,
  `0xb5ea0` and `0xb61ae` advance only when the decremented word equals
  zero. They differ from the signed countdowns used by the result captions.
  `0xb5ce6` saves the scheduler's current object-list pointer at task +62;
  later setup replaces it before normal script execution.
- Completion helper `0x980fc` leaves D1 at one for both statistics calls.
  The second player's call changes D0 to one, selecting a different mapped
  game ID in `0x14d22`. The native code retains that original argument quirk.
- In scene script `0xb33b4`, a failed direct allocation continues with the
  command's arguments as subsequent commands. A failure in called helper
  `0xb3a52` instead replaces A0 with the overflow message address. Real ROM
  command positions with zero/one free blocks verify address errors at
  the odd table lookup `0xb33ba` or the jump to an odd target `0xb33be`.
  The native halts immediately before those faulting instructions.
- Surrounding-object helper `0xb6c4c` has a balanced overflow return. Its
  caller `0xb5b74` continues clearing the fade values and scheduling the
  next delay, retaining the parked handler as its saved continuation.

## Verification

How to port and verify a handler: `docs/porting-guide.md`.

- `crates/ncv2-core/tests/oracle_frames.rs`: one original frame run by the
  oracle from MAME capture N reproduces every byte the 68000 writes in
  capture N+1 (`captures/arg-seq`, frames 1800-1806). The native system layer
  with oracle task handlers reproduces the oracle frame exactly (RAM, VDP,
  EEPROM).
- `crates/ncv2-core/tests/oracle_system.rs`: randomized differential tests
  of every native system routine. These were mutation-checked: each mutant
  tried was caught.
- `crates/pacman-arrangement/tests/session.rs`: a whole game session
  (3600 frames from the handover capture, wandering joystick, Start every
  1200 frames) runs on the oracle. Every frame is also run natively: the
  native system layer plus native handlers, with the oracle running the
  handlers not yet ported. Each native handler call is checked against the
  oracle on the same state, and registers are carried between handlers as
  on the real CPU. Options: `NCV2_DETECT_LEAKS=1`,
  `NCV2_WATCH=FRAME:ADDR,...`, `NCV2_LIST_HANDLERS=1`.

## Status

Native: the system layer and the system tasks `0x26e8` (random generator),
`0x271a` (VDP shadow), `0x13fd6` (sprite builder) and `0x14172` (coins and
credits). Arrangement ports include the root handlers `0x85628` and
`0x8536c`, and the palette fader `0x84d98`. Player movement `0x90b4e` is native,
including its collision, item, score and same-call slope paths.

The list above is historical. As of v0.1.0 every handler reached by the
recorded sessions is native; the per-region packages below record how each
group was ported and verified. A handler that is not ported stops the native
binary with its address, and the hybrid example runs it on the oracle.

### Movement verification (`0x90b4e`)

The 3,600-frame session compares all 1,734 calls of this handler with the
oracle. The native handler share is 35.7%. The randomized differential test
`player_movement_uncovered_paths_match_original` covers recovery searches,
boosts, every bumper dispatch, item types and BCD score boundaries,
subpixel corners, and shared slope completion paths. It compares RAM,
VDP, EEPROM and the inherited D1/D7 output bits. All allocations succeed.
The three caught and reverted mutations were: boost decrement 28 to 27,
Y position mask `0xffffff` to `0xffff`, and dropping D7's inherited upper
word from the `0x9159e` spill.

Generate the session and additional routine coverage with:

```sh
NCV2_COVERAGE=/tmp/player-session-cov.txt cargo test --release -p pacman-arrangement --test session -- --nocapture
python3 tools/re/m68k.py cover /tmp/player-session-cov.txt 90b4e
NCV2_MOVEMENT_COVERAGE=/tmp/player-random-cov.txt cargo test --release -p pacman-arrangement --test routines player_movement_uncovered -- --nocapture
```

Following the reviewed pointer dispatches (`m68k.scan(0x90b4e,
tasks=True)`) gives 2,676 handler instructions; the session and additional
tests together execute 2,626. The 50 excluded instructions are:

- The two overflow jumps at `0x90d96` and `0x92628`, deliberately untested
  under the allocation-failure decision above.
- The fallback at `0x92850`: the preceding word shift of sound code
  296–298 always produces 18, so its zero branch cannot be taken with
  either player selector.
- 47 instructions in the shared round-end tail, including its own
  overflow jump. Entry `0x90b4e` reaches this tail only with phase 4;
  the phase-16 and phase-minus-one branches cannot be taken. The entry
  also initializes +78 to 5, +79 to 4, +74 to 0 and +76 to 8 before
  this first step. Their first increments/decrements cannot reach the
  later animation/particle branches. Subsequent calls run handler
  `0x9341e`, which is now native.

The ordinary `cover` command also includes callees and does not follow
these pointer dispatches; its combined report is 2,202/2,281 instructions.
The shared helpers' other callers and the system routines retain their
existing differential tests.

### Ghost entry verification (`0x88cb8..0x88fd2`)

The native entry states are `0x88cb8`, `0x88d6c`, `0x88dd6`, `0x88e96`,
`0x88ed8` and `0x88fd2`. Their same-call tails include `0x8911c`,
`0x89850`, `0x8ba1a`, the base-family selectors `0x8ba78`/`0x8ba80`,
`0x8bb38`, `0x8be1c`, `0x8bf2c`, `0x8c148`, `0x8c6a6`, `0x8c7a0`,
`0x8c81c`, `0x8c86e`, `0x8e476` and `0x8e4ce`. The `0xa68aa` call is
specialized to its fixed incoming 0x1000 packed-BCD points. Existing native
`0x90a00`, `0x936f0` and `0x93cd2` implementations are shared rather than
copied; the score helper now also accepts its owning player controller.

The 3,600-frame session passes with a native handler share of 36.9%; none
of the six addresses remains in `NCV2_LIST_HANDLERS`. Leak detection was
run once before porting. The D4/D5 low-word inputs of `0x88dd6` are also
declared and checked by subsequent session replays.

`ghost_entry_continuations_uncovered_match_original` adds 320 randomized
states, comparing entry states and shared sprite/state helpers against the
oracle. These exercise signed timer boundaries, sprite-bank changes,
movement fractions, phase gates, caught and boosted-player collisions,
multiple player slots, disappearance and the fifth ghost's effect on a
mixed ghost chain. Comparisons also check full returned D1, D7's upper
word, and forced inherited D4 candidates.

Combined session and additional-test coverage reaches 271 of the 277
instructions in the six entry states, and 641 of 673 when including the
shared state/sprite selection blocks (reviewed pointer dispatches followed
with `m68k.scan(..., tasks=True)`). The entry-state exclusions are:

- `0x88e70`: the entry target's low nibble is 1 or 7. Decrementing the
  adjusted target therefore cannot produce the negative result needed
  for this instruction.
- `0x89048..0x89058`: current-task kinds 32 and above are outside the five
  constructor kinds (0, 4, 8, 12 and 16) supported by these entry ports.
  The remaining shared-block exclusions likewise select or adjust those
  later ghost families. Those current-task variants are unverified here.

Allocation failure remains unverified and follows `task::overflow`; no
new differential case fills the task pool. Three deliberate mutations
were caught and reverted: reversing the alignment Y step, changing its
turn timer reload from 3 to 4, and changing the rightward release direction
from 1 to 2.

Coverage can be reproduced with `NCV2_COVERAGE` on the session and
`NCV2_ROUTINE_COVERAGE=/tmp/entry-random.txt NCV2_MOVEMENT_COVERAGE=1` on the
filtered routine test. Union those address files before running
`python3 tools/re/m68k.py cover FILE 88cb8 88d6c 88dd6 88e96 88ed8 88fd2`.
The ordinary `cover` listing also includes existing system callees and
reset/error paths; it does not follow the sprite pointer dispatches.

Final hygiene checks passed: `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings` and
`cargo test --workspace`, including all four `tests/boot.rs` tests.

### Overlay and disappearance verification (`0x9321c..0x93a26`)

Native handlers: `0x9321c`, `0x937f8`, `0x9398a`, `0x93a26`.
The overlay includes dispatch tails `0x93378`, `0x93384`, `0x93390`;
item overlays share native collision/removal and retirement tails.
Disappearance reuses the existing movement helper. The only called system
routine on valid task states is the existing native task removal `0x344c`.
No board helpers were duplicated. The reset reachable from removal of a
parent with live children is outside these childless object's states.

The 3,600-frame session passes with 55.9% native handler calls, with none
of these four entries left on the oracle. Leak detection still identifies
`0x898cc` and `0x8d104`. The overlay forwards all of D1, declares its full
input for the session's predecessor check, and tests compare the complete
returned register. This exposed missing low-word/byte residue updates in
the shared palette pulse, walking sprite and movement sprite selectors;
these now retain their original D1 values.

The additional differential tests are `player_overlay_uncovered_matches_original`
(240 states), `item_overlay_uncovered_matches_original` (360 states), and
`item_retirement_uncovered_matches_original` (180 states). They exercise
uncovered facing/height/mode combinations, both player slots, linked
objects, asymmetric collision edges, countdown expiry, and the scheduled
A0 cursor quirk. Combined coverage reaches 97/97 instructions in `0x9321c`,
all nine dispatch-tail instructions, 169/169 in `0x937f8` (including its
same-call retirement), 52/52 in `0x9398a`, and 22/22 in `0x93a26`.
Disappearance needs no additional randomized test: the session covers all
its instructions.

Coverage reproduction: use `NCV2_COVERAGE` on the session;
`NCV2_ROUTINE_COVERAGE=/tmp/overlay-random.txt NCV2_MOVEMENT_COVERAGE=1`
on the three filtered randomized tests, then union the address files and
run `m68k.py cover` for the four entries (and `93378 93384 93390`). The
ordinary item `cover` output also lists the system removal error/reset
branch and its board callees. Those invalid-parent paths are unverified
here; normal removal retains its existing system tests. These handlers
allocate no tasks, so no new full-pool path is introduced.

Three deliberate mutations were caught and reverted: overlay Y offset 9
changed to 8 (randomized case 5), player removal window `dx < 4` changed
to `dx < 2` (randomized case 124), and disappearance delay 30 changed to
31 (the session catches handler `0x93a26`). An earlier `dx < 3` mutation
survived the original random sample; five explicit edge states now cover
0..4 in that window in the same differential test.

Final checks passed: `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, and
`cargo test --workspace`, including all four `tests/boot.rs` cases and
all 31 Arrangement routine tests. The release session was rerun after
reverting the mutations and passed with leak detection and coverage.

### Disappearance and continue verification (`0x93a8c..0x93dda`)

Native handlers: `0x93a8c`, `0x93b18`, `0x93bb4`, `0x93c92`, `0x93dda`.
New shared routines/tails: `0x936a4`, `0x93f4a`, `0x94200`, `0x94354`,
`0x94d94`, `0x94f22`, `0x95660`, `0x956da`, `0x985b6`, and the first
step of `0x94a08`/`0x94a6a`. Statistics `0x14d58`/`0x14d22` specialize
to their callers' game-zero arguments and read the `0x14db8` mapping from
ROM. The existing tile-effect, text, palette, sound and task helpers are
reused. This work does not translate `0x898cc`, `0x89890`, `0x8989e`, or
`0x8c114`.

The final 3,600-frame session passes with 56.4% native handler calls and
none of the five addresses left on the oracle. Leak detection still lists
`0x898cc` and `0x8d104`; full D1 inputs/outputs of the disappearance and
continue entries are declared and compared.

Four additional differential tests cover paths missed by the session:
`disappearance_begin_uncovered_matches_original` (160 states),
`disappearance_animation_uncovered_matches_original` (240),
`player_continue_uncovered_matches_original` (120), and
`player_continue_update_uncovered_matches_original` (48). Cases include
signed countdown overflow, both player slots, all animation records,
terminal ghost-state restoration, statistics bands, score leading zeroes,
palette conversions, continue selection, credit changes and timeout entry.

Session plus additional-test coverage reaches 66/66 instructions in
`0x93a8c`, 24/24 in `0x936a4`, 105/105 in `0x93b18` (including its
same-call continuation), 65/65 in `0x93bb4`, 14/14 in `0x93c92`, and
571/576 in the recursive listing of `0x93dda`. The five exclusions in that
last listing are three overflow jumps and the two stores at
`0x94bc4`/`0x94bcc`: the latter require the timeout countdown, initialized
to 67, to expire on its first decrement, so cannot execute in this call.
Shared helpers reach 26/26 (`0x94354`), 30/30 (`0x94f22`), 11/11
(`0x95660`), 39/40 (`0x956da`, excluding overflow), and 20/22 (`0x985b6`).
The latter excludes overflow and `0x985da`, whose magic D7 value cannot
come from the preceding letter setup (which leaves D7 equal to 65535).
The two-player text continuations `0x94dfc`, `0x94e30`, `0x94e70`, and
`0x94ea4` are fully covered. Ordinary `cover` also traverses system fatal
and reset paths; those are outside valid task states in these ports.

All full-pool paths use `task::overflow` and remain unverified, as do the
existing tile-effect helper's full-pool stack behavior described above.
No differential case fills the task pool. The optional exit palette-task
allocation failure is retained as a skipped allocation and is likewise
unverified. No remaining behavioral question was found on the exercised
paths.

Three deliberate mutations were caught and reverted: sound code 353 to
354 (begin test, case 0), animation delay reload 3 to 4 (animation test,
case 0), and parent-life decrement 1 to 2 (animation test, case 5).

Reproduce coverage with `NCV2_COVERAGE=/tmp/disappearance-session.txt`
on the session and `NCV2_ROUTINE_COVERAGE=/tmp/disappearance-random.txt
NCV2_MOVEMENT_COVERAGE=1` on the four tests. Union both files and run
`python3 tools/re/m68k.py cover FILE 93a8c 93b18 93bb4 93c92 93dda`;
inspect the helper entries separately to avoid counting system error paths.

Final checks passed: `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, and
`cargo test --workspace`, including all four boot tests and all 36
Arrangement routine tests. The final release session also passed with leak
detection and coverage. Continue setup's final D5/D6/D7 values are checked
against the oracle in its existing randomized test.

### Shared ghost movement verification (`0x89890`, `0x8989e`, `0x898cc`)

All three handlers are native. The shared body includes per-kind action
selection (`0x89a30..0x89d5a`), navigation (`0x89fde..0x8a3e4`), target
acquisition and preference selection (`0x8a3e4..0x8b1c8`), pending turns
and six-cell history (`0x8b1dc..0x8b3d2`). It reuses the independently
verified entry, movement, transition, wall, tile and sprite helpers.
Special-action constructors at `0x8ccee`, `0x8d392`, `0x8d692`, `0x8d960`,
`0x8dd38` and `0x8e01e` are translated through the first tick reached by
these movement entries. Their later scheduled handlers remain separate.
No changes were made to the oracle/testkit crates or the session comparison.
Handlers `0x97350`, `0x968e8`, and `0x96786` remain outside this work.

The 3,600-frame session passes with 65.5% native handler calls, all three
entries absent from the oracle-handler list, and leak detection enabled.
Only `0x8d104` remains in the reported oracle-reader list. The additional
D4/D5 declarations cover the full item-record-pool fallback; fixing the
setup handler's residue made their predecessor checks pass.

For `python3 tools/re/m68k.py flow 898cc`, session and direct-test coverage
execute 1,950 of 2,092 listed instructions. The remaining 142 are:

- 140 instructions at `0x89406..0x89650` belong to later home-animation
  continuations. Entry `0x893a2` writes the countdown to 24 and immediately
  decrements it to 23, so this invocation cannot branch to `0x89406`.
- The redundant branch `0x8a5ee` requires a positive recovery byte with
  tile kind 224; `0x8a41e..0x8a426` has already cleared that byte.
- The task-exhaustion jump `0x8cce6` is implemented through `task::overflow`
  and remains unverified. Exhaustion of all 128 task blocks is not tested.

The copied-player constructor's exhaustion jump `0x8de44` is also
implemented but unverified. Fixed initial animation records are nonzero.
Repeated phase checks and expired timers belonging only to subsequent
scheduled calls are outside the constructors' first-tick coverage.
The 140 continuation instructions are outside the three requested handler
invocations; no instructions remain untranslated in those invocations.

Coverage reproduction: set `NCV2_COVERAGE` on the session command and
`NCV2_MOVEMENT_COVERAGE=/tmp/ghost-blocks.txt` on
`cargo test --release -p pacman-arrangement --test routines ghost_ -- --nocapture`.
Union the files, then run `python3 tools/re/m68k.py cover FILE 898cc`.
The direct tests use explicit registers and constructed task states,
including uncovered near-home, negative recovery, fourth-ghost selection,
turn/history, special-constructor and full-item-pool paths.

Three independent mutations were caught and reverted: changing the target
axis tie from `<` to `<=`; toggling the saved turn direction; and reversing
the free-record bit-7 test. Each failed its corresponding oracle comparison.

Final checks pass: `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, and
`cargo test --workspace` (including all four boot tests and all 58 routine
tests). The final filtered ghost run passes 28 tests with coverage enabled.


### Animation register residue follow-up

`0x968e8` and `0x96786` now forward their outgoing D4/D5 values. The
reported immediate predecessor `0x88856` preserves these registers; its
shared allocation and text/sound callees do too. Release/retry tests now
compare randomized full D4/D5 against returned oracle registers, including
the closed release gate and allocation failure. Animation tests compare
full D4/D5 on scans, paused/killed ticks, divider exits and initialization.
The ghost readers' inherited-register declarations are unchanged.

The 3,600-frame session passes with 73.4% native handler calls; all four
boot tests pass, including play at frame 771 and game-over exit at 3570.
Combined session and routine traces cover all 200 instructions in the tick
listing and 71/82 initializer instructions before its tail tick. The other
11 initializer instructions are the unreachable diagnostic guard body:
`A5+106-A5` is always 106, so the comparison against 124 skips it.
Three deliberate mutations were rejected by the outgoing-register tests:
tick D4=2, missing D5 bit 16, and clearing the initializer's D5 upper word.
All were reverted, and all 63 routine tests pass.
Formatting, `cargo clippy --workspace --all-targets -- -D warnings`, and
`cargo test --workspace` also pass. No oracle/testkit or session-comparison
changes were needed.

Ghost-core inherited-bit audit: 0x898cc/0x89890/0x8989e consume D1.b
(0x8994e, conditional on speed below 497), and full D4/D5 on the
full-placement-pool fallback (0x8d9d0 -> 0x8a990; eventual longword
coordinate stores at 0x8b84a/0x8b84e). D7's preserved high word is
not an input to observable output. Per-bit oracle perturbations cover
frightened entry and the exhausted pool in all four directions; they
confirm high coordinate bits can change RAM, so those masks remain full.

The outgoing-residue audit also requires 0x90b4e to retain the complete
D4/D5 coordinate calculations, including the slope tails at 0x91cec,
0x91e88 and 0x9200c. At 0x90f88/0x90f8a X is saved in A2 and D5 is
cleared to 7 until 0x91666 restores it; the early horizontal-transition
exits must retain that cleared high word. Power-pellet collection clears
D5 at 0x92856 and counts eligible ghosts through 0x928ca. The routine
oracle test checks full outgoing D4/D5, with nonzero incoming words, over
its existing 2,261 cases. RAM/VDP comparisons remain unchanged.

For this audit, the movement routine's instruction coverage reaches the
full-coordinate loads, D5 save/mask/restore, all three slope coordinate
integrators, and the power-pellet D5 clear. Mutation checks reject a stale
D5 high word (case 17), an omitted slope D4 high word (case 12), and removal
of D1 bit 0 from the ghost masks (oracle perturbation assertion).

### Final recorded-session Arrangement handlers

Native entries now include `0x86e76`, `0x9861a`, `0x986c2`, `0x986c4`,
`0x986f4` and `0xa673a`. The transition includes continuation `0x86f4c`
and constructors `0x3e378`, `0x3e942`, `0x8eb96`; bonus collection includes
score-glyph selection/allocation `0xa68aa`. Existing task, text, plane-fill,
score-addition and glyph initialization helpers are reused.

The 3,600-frame release session passes with coverage and leak detection:
95.4% native calls; only shell tasks `0x36dc`, `0x3726`, `0x14dfa`,
`0x255b0`, `0x28d94`, `0x28e96`, `0x327be`, `0x32dce`, `0x32e12`,
`0x32e94` remain on the oracle. Session and direct-test coverage reach
46/46 transition instructions, 40/40 lettering initializer instructions,
1/1 parked instruction, 13/13 falling instructions, 11/11 settling
instructions, and 88/88 bonus handler instructions. The `0x86f4c` flow
including its callees reaches 622/622. Glyph selection reaches 253/254
instructions; `0xa6a9a` is unreachable because of the masked comparison
noted above. Recursive coverage also traverses existing system reset and
life-display routines, independently tested elsewhere.

Four added differential tests use randomized nonzero RAM and assert outgoing
residue: scene transition alternatives and allocation failure; lettering
allocation failure at each of eight positions; bonus collection, overlap,
expiry and empty-list inputs; and bounded glyph allocation faults/diagnostic
loops. Three independent mutations failed their oracle comparisons and were
reverted: collision range -3..+2 changed to -2..+2, collection sound 305
changed to 306, and score-glyph offset 8 changed to 9.

A native cold-boot run requested 2,400 headless frames with slot-2 coin on
frame 1, Start on 134–140 and 300–306, then directional input from frame
800. It stopped at frame 541 on shell handler `0x36dc`, task `0x403900`.
Consequently the requested frame-2400 snapshot was not produced. The script
continues left/up/right/down in 100-frame steps from frame 1000 through
2300, after left at 800, up at 850 and right at 900. Native progress beyond
this shell handler remains unverified by that run.

Final verification passed: `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, and
`cargo test --workspace`, including all four boot tests and all 88
Arrangement routine tests. The release routine suite and four release boot
tests passed separately. No oracle/testkit or session-comparison changes
were made.

### Shared board palette fades

`system::palette_fade` implements `0x3590` (including `0x35ea`),
`0x3624`, `0x3652`, `0x36dc` and `0x3726`. Both handlers are available
through `SystemTasks`; the instructions exit uses the shared spawner.
Direct oracle cases cover random nonzero RAM, explicit incoming registers,
allocation exhaustion, initialization, wrapping arithmetic and both clamps.
Mutation checks caught a component shift of 7 instead of 8, source field +58
instead of +56, and the reversed fade-out clamp; all were reverted.
The direct trace covers every instruction in all six pinned ranges
(15/15, 20/20, 11/11, 11/11, 18/18, 17/17). The 3,600-frame session
passes at 95.9% native calls, with neither fade handler on the oracle.

### Native cold-boot continuation

The 7,200-frame input replays exposed player handler `0x909b4` at frame
821. It uses the existing `0x93020` / `0x9320a` walking-sprite helpers,
or restores the saved handler (+112) and reloads the movement countdown
(+58) when nonpositive. The turn routine test now covers it directly with
random nonzero state and explicit outgoing D1/D4/D5/D7 comparisons.
The session remains clean. Mutations of the saved-handler fallback, zero
countdown reload, and walking-sprite call all fail the direct oracle test
and were reverted.


The joined two-player replay next stopped at frame 2,782 on `0x94ebe`.
`player_continue::wait_rejoin` now implements the wait, countdown and final
score/stage stores. Its direct oracle test covers each player, start-request
presence, positive/zero/negative countdowns and signed overflow, with outgoing
D1/D4/D5/D7 compared. Mutations that ignored decrement overflow, exchanged
player result destinations, and changed the restart countdown all failed and
were reverted.

Final cold-boot replays are saved in `tests/inputs/native-1p.txt` and
`native-2p.txt`. Each completes 7,200 frames natively, including sound, without
an untranslated-handler stop. Both enter play at frame 302; game-over exits
occur at 3,790 (1P) and 3,210 (2P). The standalone host now calls the existing
native launcher `0x855e4` after root retirement; original game handlers still
retire exactly as on the board. This returns to the visible Arrangement
attract flow at frames 3,799 / 3,219. It does not reconstruct the collection's
selection shell. The joined 2P script presses P2 Start, then P1 Start on the
next frame because standalone settings use independent joining; the test
confirms both players start. The ignored `native_replays` test verifies the
same scripts, actual player flags, game-over ordering and return to attract.

Final validation passes: release workspace/all-targets build, formatting,
clippy with warnings denied, the full workspace test suite (including the
exhaustive audio sweep), the final Arrangement package suite, the 3,600-frame
release session, and the ignored 7,200-frame native replay test. The session
remains 95.9% native, with both shared fade handlers absent from its oracle
list. Nine deliberate mutations across the three translation steps were
caught by running oracle comparisons and reverted. No oracle, testkit or
session-comparison code was changed.

### Second instructions scene effects

The native `0x3f49c`, `0x3f51c`, `0x3f59c`, `0x3f5fa`, `0x3f63e`,
`0x3f8c6` and `0x3f94c` handlers implement the second scene's props,
attached sprite, palette rotation, stationary effect and particles
(descriptions inferred). Oracle differential tests exercise initialization,
subsequent updates, parent flags, palette phase, countdown borrow,
particle lifetime boundaries and task-allocation failure.
Verified quirks: the props write only the low byte of their horizontal
offset word. The palette cycle rotates seven RGB triples and marks group
6 dirty. Particles become visible on the update after initialization.
Their two animation phases advance at different rates and preserve the
word/fraction distinctions of the original positions. Mutating the first
prop's initial position by one is detected by the differential test.
The second instructions controller `0x3e960`, Pac-Man `0x3eaa8`, enemy
`0x3edc2` and ghosts `0x3f040`, `0x3f0ae`, `0x3f11c`, `0x3f18a` use
native state machines and the existing scene helpers. The `0x95b08`
effect dependency reuses the existing player-effects implementation.
Outgoing data-register residue is compared against the oracle's consumer
mask. Changing a ghost's initial speed by one is caught by these tests.
Integration limitation: `0x3e960` state 5 invokes `0x14664`, just like
`0x3e396` state 5. The hybrid runner's live-sound reset accommodation lists
only `0x3e396` and the two game-exit handlers. With live H8 sound present,
`0x3e960` therefore compares the H8 reset's shared-RAM effects against an
immediate-acknowledgement oracle. The 86,327-frame recording recovers one
mismatch at frame 2,834; replaying that saved dump passes without live
sound. The protected hybrid runner has not been changed.
### Pac-Man name entry
The name-entry handlers `0x4055c`, `0x40cfc`, `0x40da0`, `0x41178`, and
`0x41302` also belong to Pac-Man in the six-variant census. They implement
the ranking layout, initials, cursor and palette animation (responsibilities
inferred). Their required helpers outside the low range are video setup
`0xb1798`, background allocation `0xb6c4c`, plane fill `0xb628e`, and glyph
conversion `0xb1b30`; existing `0x843da` palette loading is reused. Shared
affine setup `0x2d42` lives in the core angle module and has a separate
oracle test, including division overflow and zero-scale handling.
Verified quirks: the fade selects different product bytes for the two
adjacent palette components. The controller copies the two animated shadow
palette groups on each call; the animation task itself changes only the
shadow after initialization. Allocation failure in `0xb6c4c` parks its
caller, returns normally, and allows the caller's setup to continue.
Changing the cursor position by one is caught by the differential test.
Low-region verification: the 116-test routine suite passes. Its instruction
coverage combined with the 3,600-frame session reaches every instruction
in the nineteen requested handlers. Focused mutations of prop position,
ghost speed and cursor position are all rejected and reverted. This covers
the handlers and their new logic; it is not a claim of exhaustive coverage
of the existing board-service diagnostic/reset closures traversed by the
recursive decoder.
## Region 0x84000..0x8ffff full-game replay package
The 79 oracle-only handlers in this region from the 2026-11-24 full-game
recording are registered natively. Differential cases cover particle/revival
countdowns, ghost effects and allocation failures, dash and placement states,
scene reset, and ending setup/controllers/trajectories. Six deliberate mutations
were detected and reverted: particle timer shift, blink boundary, drift period,
ending fade increment, centring condition, and trajectory script selection.
Combined oracle coverage reaches 2,476 of 2,485 scanned instruction PCs across
these handlers, their shared branch bodies, and the explicitly added helper
entries. The nine excluded instructions have these limits:
- `0x895e0..0x895ec`: the zero-attribute revival record branch has no record
  in any of its five fixed ROM streams, as described above.
- `0x8e29e`: the odd animation-index priority branch cannot be reached from
  `0x8e040`'s cleared index, which advances by two in `0x8e276`.
- `0x8f7d2..0x8f7e2`: the second identical sound handshake cannot become
  equal during the oracle's sequential handler call. The first handshake
  either leaves unequal words alone or writes the unequal pair 0 / 256;
  the intervening sound request only writes the command table. H8
  interleaving between these instructions is not verified here.
- `0xa6dca`: the background helper's early return is outside the ending
  caller's fixed positive index 25. Only the required positive-index entry
  and its allocation-failure exit are claimed by this package.
### Recorded high-region package
All 144 supplied high-region inventory entries are native (142 new ports and
two preexisting background handlers), together with the spawned input-mask
task `0xb0064`. See [the handler and commit ledger](../research/high-region-porting.md)
for the differential coverage, mutation checks and full-game replay result.

### Two-player soak regressions

The deterministic gameplay soak found two previously unregistered branches:
`0x95e5a`, the delayed stop for the second player's join sound, and the
other-player continue chain `0x946fc` / `0x94854`. Both are now native and
covered against the original code. The latter waits for **all** children to
finish, restores the colour palette, clears the retired controller's score
and lives, records its result, and enters the existing rejoin wait. Its
initial banner is printed in the other player's column, as in the original.

Verified countdown boundary: `0x95e5a` decrements task +74 with SUBQ.W/BLE;
expiry includes signed overflow from `0x8000` to `0x7fff`. Testing only the
wrapped result's sign would incorrectly keep the task alive at that boundary.
The expiry stops sound code 396 in both command/state mailboxes before
removing the child task.

The all-rounds extension of the soak also reached `0xaf6d8`, the scheduled
retirement of a high-region object during phase 12, and the complete two-player
comparison scene `0x9875c..0x99a66`. Retirement subtracts five from the signed
word X coordinate and removes the object at or beyond -310. The comparison
scene now has native background setup, counting, decimal score display,
winner/draw animation, win counters, wipe, and return to the round/ending.
The ROM supplies its map, names and animation streams at runtime.

Verified scene quirks: tally fields are incremented after displaying the old
value, including the target value. The second player's winning actor repeatedly
sets the shared winner marker at `0x99566`; the first player's animation does
not. At the 150-frame result-hold cue, `BLE` consumes the sound request's flags:
a delivered positive command holds the scene one more frame, while a muted
request leaves Z set and starts the wipe immediately. These behaviours are
preserved. The new comparison-scene/retirement tests cover all 1,130 decoded
instruction PCs in the new handlers and their new shared helpers, excluding
preexisting system/video service closures.

The dispatch audit additionally registered scheduled continuations `0x93538`,
`0x93592`, `0x8940e` and the bare return `0xb50f8`, and implemented the short
player-object discard entry `0x93cbe`. A direct handler test compares each with
the oracle; calling the same helper only from within its predecessor had
previously left these dispatch holes undetected. The temporary assignment
`0x8d1bc` in `ghost_combine` is replaced by its saved continuation before the
handler yields, so it is not an outstanding scheduled entry.

The spawn-target audit also found the collection demo entries `0x87cd0`,
`0x87d18`, `0x87d42` and `0x87d80`. Their native ports preserve the demo
countdown/fade, prompt colour cycling and the two alternating ROM control
streams. Timed directions retain the cabinet button nibble. Differential
coverage reaches all 80 instruction PCs, including countdown wraparound and
both script choices. Separate idle tests exercise the standalone launch and
the collection's demo launch context; the latter sets the original launch
flag before INIT, rather than changing live gameplay RAM.

Six deliberate mutations were rejected and reverted: join-sound countdown
step, stopped sound channel, continue child-count boundary, object retirement
speed, result tally increment, and wipe duration. The instruction coverage
claims above exclude already-ported system/video fatal-service closures;
inline comparison-scene object-allocation failures are exercised explicitly.

An uninterrupted boss session subsequently won the battle and reached the
final two-player ending results at frame 37,406. This exposed the three result
word arrivals `0xb50a0`, `0xb50be`, `0xb50dc`: winner, draw and loser. Their
native ports keep word wraparound, signed position comparisons and distinct
terminal handlers (the winner/draw wave uses `0x99948`; the loser holds at
`0xb50f8`). All 21 instructions are covered against the original, including
both arrival boundaries and signed coordinate wraparound.
