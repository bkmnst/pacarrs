# Gameplay soak and crash fixes

2026-11-30. Local ROMs, Linux ARM64, release builds. Recordings, EEPROMs,
pre-handler dumps and raw logs stay private, outside the repository.

## Final results

| Batch | Cases | Committed board frames | Rendered frames | Crashes |
|---|---:|---:|---:|---:|
| World/practice matrix | 256 | 3,072,000 | 192,000 | 0 |
| Every internal round | 184 | 1,104,000 | 69,000 | 0 |
| Every-frame rendering | 64 | 384,000 | 384,000 | 0 |
| Uninterrupted sessions | 16 | 960,000 | 60,000 | 0 |
| Idle title/demo loops | 4 | 240,000 | 15,000 | 0 |

The gameplay batches completed **5,520,000 committed frames**; adding idle
checks gives **5,760,000 frames**, approximately **26.4 hours of board time**
at 60.606 Hz. Speculative Run-Ahead steps are additional and are excluded from
that duration. All final batches had zero crashes and no reported sound
sequence faults.

Gameplay coverage included 374 different committed task handlers, 10,831 death-handler
calls, 6,006 phase changes and 384 host resets. Those batches performed
352,548 additional speculative frames.
Practice cases asserted that the EEPROM image used for the main save stayed
unchanged. The actors read RAM to choose directions but never teleport,
change lives, grant invulnerability or bypass native game handlers.

The long boss/P2 case (ID 63) won the fight naturally under generated cabinet
controls, executed the final results/ending, returned to a new game and
completed 60,000 frames. Another extended P2 case (all-rounds ID 116) completed
24,000 frames and progressed from round 2 through the comparison scene to
round 3. This diagnostic extension is excluded from the totals above.

## Matrix and reproduction

See [development instructions](../development.md#deterministic-gameplay-soak)
for commands, sharding and replaying private failures.

- Default: 256 cases × 12,000 frames, render stride 16, host reset interval
  6,000. Normal starts, all worlds/boss, one/two players, four input policies,
  varied validated DIPs, both pitch settings and both audio paths.
- All rounds: `NCV2_SOAK_ALL_ROUNDS=1 NCV2_SOAK_CASES=184
  NCV2_SOAK_FRAMES=6000 NCV2_SOAK_RESET_EVERY=0`; all 23 internal rounds with
  both player counts, both initial Run-Ahead settings and both audio paths.
- Dense: `NCV2_SOAK_CASES=64 NCV2_SOAK_FRAMES=6000
  NCV2_SOAK_RENDER_EVERY=1 NCV2_SOAK_RESET_EVERY=2000`.
- Long: case IDs 48 through 63, `NCV2_SOAK_CASES=64
  NCV2_SOAK_FRAMES=60000 NCV2_SOAK_RESET_EVERY=0`, render stride 16.
- Idle: `NCV2_ATTRACT_FRAMES=60000`, standalone and collection demo launch
  contexts, each with Run-Ahead off/on. Both alternating ROM demo scripts
  were required to execute. The collection fixture sets its launch context
  before INIT; the standalone host keeps its ordinary launch behaviour.

Gameplay cases toggle Run-Ahead every 5,000 frames. Failures preserve initial
EEPROM, cabinet inputs, case metadata and an explicit host-action journal.
The test's replay consumes the recorded actions. The ordinary window crash
recorder still does not record menu actions.

## Repaired paths

- Second-player join: register/implement the delayed stop of sound code 396
  at `0x95e5a`, including signed countdown overflow.
- Continue by the other player: `0x946fc` / `0x94854`, cleanup, restored palette,
  original result banners and rejoin wait.
- Phase-12 object retirement: scheduled `0xaf6d8` continuation.
- Two-player round comparison: full controller and actor chain
  `0x9875c..0x99a66`, including tallies, winner/draw, lettering, wipe and return.
- Scheduled player cleanup `0x93538` / `0x93592`, discard `0x93cbe`, revival
  entry `0x8940e` and parked ending digits `0xb50f8`.
- Collection demo countdown, prompt colours and timed input streams:
  `0x87cd0`, `0x87d18`, `0x87d42`, `0x87d80`.
- Final ending word arrivals: `0xb50a0`, `0xb50be`, `0xb50dc`. A long boss
  session first exposed the loser word at frame 37,406.

These reconstruct the original behaviour; gameplay enhancement settings and
the headless policy are unchanged. ROM tables, names and graphics are read
at runtime. Oracle/testkit sources and existing differential comparison
logic were not changed.

## Verification

Original-code instruction coverage in the new/re-registered blocks:

| Group | Executed instruction PCs |
|---|---:|
| P2 join sound | 8 / 8 |
| Other-player continue | 159 / 159 |
| Comparison scene and retiring object | 1,130 / 1,130 |
| Short scheduled cleanup/return entries | 22 / 22 |
| Demo handlers | 80 / 80 |
| Ending word arrivals | 21 / 21 |

The direct-dispatch tests compare RAM, VDP, EEPROM, graphics bank and outgoing
register bits consumed by native code. The revival registration also has
direct comparisons, reusing its previously ported implementation. Existing
system/video fatal-service closures are outside the coverage claim; inline
scene object-allocation failures are covered.

Six deliberate mistakes were detected by the tests, then reverted: join timer
step, stopped sound channel, continue child-count boundary, retirement speed,
tally increment and wipe duration.

Validation passed:

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- Desktop Clippy with `--no-default-features --features desktop,audio,gamepad`
- `cargo test --workspace` with local ROM fixtures, plus a final CI-style run
  without external fixtures; focused final native comparisons used ROMs
- Desktop tests with `--no-default-features --features desktop,audio,gamepad`
- 136 routine tests and the added direct-dispatch group
- 3,600-frame original-code session: no mismatches, 95.9% native handler calls
- Existing 7,200-frame cold-boot input replays for both player counts
- Normal/build dependency tree without default features: no runtime oracle

## Limits

The soaks exercise native game logic, rendering and sound simulation without
VSync waits or a physical SDL window. They do not qualify Windows/macOS GPU
or audio drivers, real controller devices or every possible reachable state.
The bots cover many deaths, continuations and transitions; they do not prove
exhaustive game-state coverage or a full uninterrupted clear of every world.
