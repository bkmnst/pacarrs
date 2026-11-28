# Instructions scene port

> Research retained from ncv2rs. Measurements below describe the original
> experiments. For current portable setup, see [development](../development.md);
> any `.deps/env.sh` in command examples is an optional local path setup.


The fifteen requested handlers are native in
`crates/pacman-arrangement/src/instructions.rs`. Each handler was registered,
checked with the full release session and committed before registering the next.
The title handlers at `0x86978..0x87b72` were left to their separate assignment.
ROM palettes, patterns and rectangle bytes are read through `Program` at runtime.

## Handlers and commits

| Handler | Commit |
| --- | --- |
| `0x3dfda` | `cd0144d` |
| `0x3e396` | `d29c151` |
| `0x3e49c` | `e1051f0` |
| `0x3e538` | `bdebd2b` |
| `0x3e670` | `00a0393` |
| `0x3e6d4` | `87b89e3` |
| `0x3e738` | `65ff9cd` |
| `0x3e79c` | `66ceeb5` |
| `0x3f6c8` | `587f598` |
| `0x3f74a` | `90b1cb2` |
| `0x3f7ca` | `e5da32f` |
| `0x3f84c` | `38930f6` |
| `0x3fb8a` | `13cd4c9` |
| `0x3fc46` | `4185882` |
| `0x3fc8e` | `8acb60f` |

Shared scene blocks and helpers: `0x3dea4`, `0x3deb0`, `0x3df54`,
`0x3df80`, `0x3dfc0`, `0x3dfe8`, `0x3e1ac`, `0x3e292`, `0x3ed90`,
`0x3f02e`, `0x3f426`, `0x3f440`, `0x3f462`, `0x3f6ac`, `0x3f72e`,
`0x3f798`, `0x3fb6e`, `0x3fc2e`, `0x3fcfe`.

The module also implements the required call behavior of `0x2dec`, `0x3504`,
`0x3624`, `0x139fc`, `0x13a18`, `0x13dea`, `0x13f50`, `0x146b4`,
`0x146f4`. Existing native task allocation/removal, random, trigonometric,
sound reset, video shadow and upload routines are reused. The rectangle
helper is specialized to the scene's fixed ROM rectangle; its alternate
plane branch is exposed for differential verification.

## Evidence

The final release session passes for 3,600 frames with leak detection and
outgoing residue checks enabled. Native share is 75.9% of handler calls;
48 handler addresses remain on the oracle, with none of the fifteen above
in that list. The session records 13,670 instruction PCs overall.

Within the scene's handler and helper closure in `0x3d000..0x41000`, the
session covers 732 of 794 unique instructions. Three randomized differential
tests cover all 62 remaining instructions, giving 794/794 combined coverage:

- 128 cases for alternate scene setup and both players' skip paths.
- 32 cases for the rectangle helper's plane-A branch.
- 128 cases for alternate palette order and lower-edge colour.

Each test compares RAM/VDP and outgoing residue on `Game::read_anywhere()`.
The tests constrain task links, indices and state combinations to the scene's
valid data layouts. Shared system code outside the scene range retains its
existing differential tests; the coverage denominator does not include reset
and exception code reached only through corrupt task links.

Three deliberate mutations were caught by the new tests and reverted:

1. Alternate graphics base `0xe0000` changed to `0xe0002`.
2. P1 skip-button mask changed from 16 to 8.
3. P2 skip-button mask changed from 16 to 8.

Reproduction (export local ROM and capture paths first; see `../development.md`):

```sh
NCV2_LIST_HANDLERS=1 NCV2_DETECT_LEAKS=1 NCV2_COVERAGE=/tmp/instructions-session.txt \
  cargo test --release -p pacman-arrangement --test session -- --nocapture
NCV2_ROUTINE_COVERAGE=/tmp/instructions-routines.txt \
  cargo test --release -p pacman-arrangement --test routines instructions_ -- --nocapture
cat /tmp/instructions-session.txt /tmp/instructions-routines.txt > /tmp/instructions-all.txt
python3 tools/re/m68k.py cover /tmp/instructions-all.txt \
  3dfda 3e396 3e49c 3e538 3e670 3e6d4 3e738 3e79c \
  3f6c8 3f74a 3f7ca 3f84c 3fb8a 3fc46 3fc8e
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Hygiene checks passed: `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, and
`cargo test --workspace`. The workspace run includes all four `tests/boot.rs`
cases, all three existing fatal-path tests, the new differential tests and the
whole-game session. No oracle/testkit sources or comparison tolerances changed.

## Quirks and limits

The following sprites copy and increment the word at +48, spanning the byte
before priority and the priority byte at +49. Visibility toggles on the same
call that initializes these sprites. Floating scores expire on countdown
underflow after 61 updates and move before removal on the final call.
Scene setup clears just the first palette RGB triplet. Rectangle drawing
preserves the caller's registers; D4/D5 low words left by setup are zero/one.
These details are also recorded in the game document.

Actor names and scene responsibilities are inferred; machine behavior and
coverage counts are established by the oracle checks. There are no uncovered
instructions in the scene ranges above. Malformed task-tree fault paths in
shared system helpers are outside this valid-scene test set; native failures
record `Machine::halt` rather than panicking. No hardware presentation claim
is made by these behavioral tests.
