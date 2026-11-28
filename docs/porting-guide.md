# Porting guide: Arrangement task handlers

How to reconstruct one of the original game's task handlers as native Rust,
and how to prove it exact. Read this before porting anything. The game
document (`docs/games/pacman-arrangement.md`) has the map of the game.

**Work autonomously until done.** A port is a long task. Do not stop after
reading or analysing, and do not hand back partial work: write code, run
the checks, fix, repeat, until every verification step passes. Stop early
only at a concrete blocker you cannot resolve, and report it with
evidence.

## Rules

1. **Exactness.** A native handler must leave the machine (RAM, VDP,
   EEPROM, gfx bank) byte-for-byte as the original does, from any state the
   game can reach. That includes the original's bugs and quirks. Do not fix
   them; document them.
2. **Never fabricate.** In comments and docs, separate what you verified
   (by the oracle, a test or the code itself) from what you infer (names,
   purposes). Mark inferences with "(inferred)". If you do not know what a
   variable is, name it after its address (`UNKNOWN_406F9E`).
3. **No ROM data in git.** Do not copy tables, graphics, text or code bytes
   from the program into source files. Read them at run time through
   `Program` (`program.b/w/l/bytes(address)`). Addresses, small constants
   that are part of the logic (a loop count, a speed, a sound code) and CRCs
   are fine.
4. **The test harness is not yours to change.** Do not edit
   `crates/ncv2-oracle`, `crates/ncv2-testkit` or the comparison logic of
   `tests/session.rs`, do not add tolerances, and do not `#[ignore]` or
   weaken a test. If you believe the harness is wrong, stop and report it
   with evidence.
5. **The oracle is test-only.** Game crates must not depend on
   `ncv2-oracle`, `ncv2-testkit` or any 68000 code at run time
   (`[dev-dependencies]` only; CI checks this).
6. **Readable Rust, not transliterated assembly.** Use named constants for
   RAM variables and task fields (with doc comments), real control flow, and
   helper functions for repeated routines. Register-by-register translation
   is acceptable only where the original's arithmetic is the point (flag
   tricks, wrap-around, byte/word truncation). Keep the original routine
   address in a doc comment on every function (`/// Routine 0x844f0: ...`).

## Environment

Set `NCV2_ROM_PATH` to your local `ncv2.zip` or ROM directory. For the
capture-based session tests, set `NCV2_HANDOVER` to the local MAME capture
directory described in [development.md](development.md). Optional tool paths
are documented at the top of `tools/re/m68k.py`. A private `.deps/env.sh`
may export these variables; no machine-specific setup file is required.

## Tools

`python3 tools/re/m68k.py` decodes the original program exactly
(recursive descent from each block start; a linear listing misaligns on
embedded data):

- `flow 84d98` – listing of a routine, its calls, tail jumps and indirect
  transfers.
- `reach 84d98 900d4` – everything reachable from those entries.
- `raw 882ee-88300` – raw words (data tables).
- `cover FILE 84d98` – listing marked with what the session executed
  (`*`) and what it never did (`-`); `FILE` comes from `NCV2_COVERAGE`.
- `callers 844f0 --from 84d98 900d4` – call sites of a routine.

objdump gotcha: `d(An,Dn)` displacements print in **hex without a prefix**
(`%fp@(24,%d0:w)` is fp+0x24); plain `d(An)` prints in **decimal**
(`%fp@(24)` is fp+24). `movel #765466,...` immediates are decimal. When in
doubt, check the extension word with `raw`.

## How the original runs

- **Tasks.** 128 blocks of 128 bytes at `0x400d00`. Fields: `+2` kind
  (0 free, 1 task, 2 game root, 3 object), `+4` prev, `+8` next, `+12`
  parent, `+16` children, `+20` name (8 bytes), `+28` handler, `+32..`
  locals. Objects (kind 3) also have `+32` Y, `+36` X, `+40/+42` offsets,
  `+44` attributes, `+47` code, `+49` priority, `+50` colour, `+52`
  visible; the sprite builder draws them. Constants for all of this are in
  `ncv2_core::system::{tasks, sprites}`.
- **Calling convention of a handler.** The scheduler (`0x265e`) calls the
  handler with A5 = D0 = the task block, A6 = `0x400800` (the globals,
  `fp@(n)` = `ncv2_core::system::global(n)`), A1 = the handler address and
  A0 = a pointer into the object list. A handler changes `+28` to move to
  another state.
- **System routines** are native already: spawn `0x3350`
  (`tasks::spawn`; carry set = success) and `0x33f4` (`tasks::spawn_keep`,
  which does not clear the block), kill `0x344c`, kill descendants
  `0x34a2`, random `0x26e8`/`tasks::random`, sound `ncv2_core::sound`,
  VDP helpers in `crate::vdp`, game-side spawn helper `crate::task::spawn`.
  Search the source for an address before porting a routine: it may exist.
- **VDP ports.** `0x800000 + 2n` (`machine.vdp.write(n, byte)`). A word
  write to an 8-bit port delivers only the **high byte**.
- **Register leaks.** The scheduler saves only D0/A0, so every other
  register reaches the next handler, and the last one's reach the next
  frame. A few handlers read such a register before writing it. Run the
  session with `NCV2_DETECT_LEAKS=1` to list them. Natively:
  - a handler that reads inherited bits declares them in its `Native`
    entry (`inherited: Residue { d: [0, 0x8000_0000, 0, ...], .. }`);
  - the harness then checks, before each call, that `machine.residue` holds
    the original's value on those bits. If it fails, it names the previous
    handler: that handler (if native) must store what it leaves in the
    register into `machine.residue` before returning. Handlers still on
    the oracle fill `machine.residue` automatically.

## Where code goes

`crates/pacman-arrangement/src/<area>.rs`, one module per game area
(`palette.rs`, `title.rs`, `ghosts.rs`, ...). Each module lists its handlers:

```rust
pub const HANDLERS: &[crate::Native] = &[
    crate::Native::new(0x858b6, attract),
    crate::Native { inherited: D1_BIT31, ..crate::Native::new(0x84d98, main) },
];
```

and `lib.rs` adds the module to `MODULES`. Handler signature:
`fn(&mut Machine, &Program, task: u32)`. All game state lives in RAM, as in
the original; do not keep state in Rust structs.

Subroutines used by several handlers go in the module of their area, or
`task.rs` / `vdp.rs` for general helpers.

## Verification (all required)

1. **Session test.** It replays a whole game on the oracle (title,
   instructions, play, game over, back to the shell) and checks every
   native handler call against the original on the same state:

   ```sh
   cargo test --release -p pacman-arrangement --test session -- --nocapture
   NCV2_LIST_HANDLERS=1 ...   # your handler must no longer be listed
   ```

2. **Coverage.** `NCV2_COVERAGE=/tmp/cov.txt cargo test ...`, then
   `python3 tools/re/m68k.py cover /tmp/cov.txt <entry>`. Every instruction
   the session never executes must be exercised by a randomized
   differential test in `tests/routines.rs`. Use
   `ncv2_testkit::{random_machine, compare_routine, Rng}`, which run the
   original on the oracle and your code from the same random state. Look at
   `credit_display_matches_original` for the pattern. Randomize the inputs
   the routine reads (RAM variables, task fields), constrain them to values
   the game can produce where unconstrained values would crash the
   original, and run enough iterations (hundreds) to hit every path. If a
   path is unreachable or you cannot test it, say so in the report.
   **Tests exist to catch differences from the original, not to add
   numbers.** Every test must compare against the oracle and must reach
   behaviour that nothing else checks: an uncovered path, a boundary, a
   quirk. Do not add tests that compare the native code with itself,
   restate a constant, or repeat what the session already covers. Do not
   pad the case count to look thorough; use as many random cases as it
   takes to hit every path (check with coverage), and no more. One test
   per routine or handler group is usually right.
3. **Mutation check.** Make at least three small deliberate mistakes in your
   port, one at a time (an off-by-one, a wrong field, a missed branch), and
   confirm a test catches each. Revert them. List them in your report.
4. **Hygiene.** `cargo fmt --all`, `cargo clippy --workspace --all-targets
   -- -D warnings` and `cargo test --workspace` are clean.

## Documentation

- Module docs: what the area does, the original routine addresses, the RAM
  variables (verified vs inferred).
- Quirks (behaviour that looks like a bug, register leaks, dependence on
  stale memory): add them to the "Quirks" section of
  `docs/games/pacman-arrangement.md`.

## Report

When done, commit on your branch and report:

- handlers and routines ported (addresses);
- session result (native share, frames), coverage of your routines;
- tests added and mutations tried;
- quirks found;
- anything unverified, and open questions.
