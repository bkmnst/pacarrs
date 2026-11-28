# High-region implementation ledger

> Research retained from ncv2rs. Measurements below describe the original
> experiments. For current portable setup, see [development](../development.md);
> any `.deps/env.sh` in command examples is an optional local path setup.


All 144 entries in the supplied recording inventory are native. Two were
already implemented (`0xb6bc6`, `0xb6e3c`); this branch adds the remaining
142 and the spawned input-mask task `0xb0064`. No supplied handler remains
unported.

## Implemented handlers

| Handlers | Commit |
|---|---|
| `0xaf5ee` | `d7dfdb1` |
| `0xb8e44`, `0xb8df6` | `9be5dd9` |
| `0xb3994` | `939a4fa` |
| `0xb2d60`, `0xb2ddc` | `ff3f262` |
| `0xaf576`, `0xaf58a`, `0xaf900` | `e39dc77` |
| `0xb9450`, `0xb94bc` | `45e238d` |
| `0xb2806`, `0xb287c`, `0xb28c2`, `0xb2908` | `941441e` |
| `0xb519e`, `0xb6392`, `0xb63fc` | `638c8ec` |
| `0xb9880`, `0xb998e`, `0xb99aa`, `0xb9a06` | `479a791` |
| `0xb6048`, `0xb60c6` | `9972b22` |
| `0xb5446`, `0xb5728`, `0xb59da`, `0xb5a4e` | `abbddae` |
| `0xb1e84` | `63bb9b6` |
| `0xb76c6`, `0xb77da`, `0xb89bc` | `53c7337` |
| `0xb2b48` | `ad5cda8` |
| `0xb3886`, `0xb38f8`, `0xb35ce` | `b1ca0cc` |
| `0xb027a`, `0xb02f2`, `0xb0526`, `0xb06a8`, `0xb09fe`, `0xb0a76`, `0xb0cb2`, `0xb0e34` | `01ff4e8` |
| `0xb364a`, `0xb3658`, `0xb370a`, `0xb3732`, `0xb3740`, `0xb37e6`, `0xb3cb8`, `0xb3cc6`, `0xb3ce0`, `0xb3cee` | `f0e8244` |
| `0xb7f36`, `0xb8398`, `0xb885c`, `0xb88c8`, `0xb8924`, `0xb89ae` | `e20b77c` |
| `0xb2cbe`, `0xb5474`, `0xb5f58`, `0xb8d8c`, `0xb9400` | `04ead34` |
| `0xb7b4a` | `956ef93` |
| `0xb928c` | `d2ceec6` |
| `0xb6e06`, `0xb6e3e`, `0xb700e`, `0xb7086`, `0xb70c8`, `0xb7154`, `0xb71c8`, `0xb767c` | `7b56725` |
| `0xb783a`, `0xb78ca`, `0xb7a10`, `0xb7a52` | `a8f5f38` |
| `0xb5124`, `0xb4fdc`, `0xb505a`, `0xba5ba`, `0xb9df0` | `bcd96ba` |
| `0xb51c8`, `0xb536e`, `0xb549e`, `0xb5646`, `0xb572a`, `0xb58d2`, `0xb59dc` | `2e6ce22` |
| `0xb9b32`, `0xb9e22`, `0xba00a`, `0xba1e6`, `0xb9ef2`, `0xba0e2`, `0xb9f62`, `0xba152`, `0xba32e`, `0xb9fec` | `f1061a5` |
| `0xaf9d6`, `0xafaee`, `0xafb1e`, `0xafc34`, `0xafe2e`, `0xafe5e`, `0xaff68`, `0xb00ca`, `0xb0064` | `48a01fd` |
| `0xb2a98`, `0xb2aa4`, `0xb958c`, `0xb9660`, `0xb9836`, `0xb9526`, `0xb953a`, `0xb8d60`, `0xba5a4` | `c1a57df` |
| `0xb7e42`, `0xb7e80`, `0xb8a3c`, `0xb8a58` | `1362873` |
| `0xb5b74`, `0xb5ce6`, `0xb5d2e`, `0xb5d6a`, `0xb5da0`, `0xb5ea0`, `0xb61ae` | `70f9ee9` |
| `0xb30fa`, `0xb3134`, `0xb32a2`, `0xb3342`, `0xb33b4`, `0xb4066`, `0xb4296`, `0xb42bc`, `0xb44ce`, `0xb44f4`, `0xb475a`, `0xb4780`, `0xb495a` | `b4164a1` |

The expiry family also implements dependency helper `0x8943e` outside the
assigned range, without registering its low-region successor handlers.
Shared affine helper `0x2d42` lives in `ncv2-core::system::affine`; the callers
supply the sine/cosine pair using the existing `0x2bee` implementation.
The pickup also adds shared sound-parameter helper `0x14722` in `ncv2-core`.
The strip family adds needed direct-entry helpers `0x9315e` and `0x931b0`;
other new callers reuse depth helper `0x9320a`, sprite converter `0x8911c`,
the ghost renderer and score helper `0x93cd2`. The result-row family adds
needed text helper `0x84202` and BCD helper `0x8532c`. Pursuit also implements
the ROM-source palette case of `0x84d38` in its high-region caller. The final
ending scene adds completion helper `0x980fc` and shared statistics writers
`0x14d22`/`0x14d58` in `ncv2-core::system::stats`. Existing low-region handler
RAM and control flow were not changed for these helpers.

Registering the pickup's inherited D3 exposed missing outgoing D3 values in
existing services and handlers. Commit `4e2c3bc` forwards those values, with
changes to existing execution paths confined to `Machine::residue`. Its
commit message lists the affected routines. Existing differential tests were
extended, and new direct tests cover root initialization and board services.

## Verification

- Differential tests in `tests/high_*.rs` use generated state, not dumps;
  the script tests additionally read real command positions from ROM.
- Coverage reports no missed instructions in the implemented high-region
  routines (2,257 unique original PCs across the earlier differential runs;
  another 536 instructions in the pickup/effect region `0xb1e84..0xb27d6`).
- Instruction coverage includes collision helpers `0xaf6fc/0xaf75a`, the
  shared ending animation entry `0xb903a`, and affine helper `0x2d42`.
- The zero-scale affine service is also compared directly at interpolated
  angles: its two high-region callers alone mask a wrong zero-divisor fallback.
- The first nine caught mutations: collision radius 4 to 3, animation reset 4 to 5,
  effect depth decrement 6 to 5, affine zero divisor 1 to 2, missing matrix
  negation, origin shift 9 to 8, pickup collision countdown 116 to 115,
  particle count seven to six, and freeze duration 480 to 479. Each was restored.
- Later family coverage: counter/departure 215 instructions, target motion
  97, raster 42, paired transitions 847, strip handlers 149, and bounce/burst
  711 of 714 traversed instructions. These counts overlap shared suffixes.
  Two burst instructions are behind contradictory Y intervals. The third is
  the existing flight cap, unreachable from its new fixed-speed initializer
  and covered by its existing direct test.
- Eighteen further mutations were caught and restored: counter threshold,
  contact boundary, stream stride; target arrival radius, acceleration and
  DIVU overflow; raster repeat, fractional delta and timer boundary; paired
  transition arrival interval, lift acceleration and blocked-cell count;
  strip tile scaling, clipping and rise boundary; bounce speed cap, signed
  burst offset-byte extension and particle count.
- The continuation, pursuit, marker, counter stream, maze-return and ending
  continuation groups add eighteen more caught/restored mutations. Their
  oracle tests cover all new instructions: pursuit 184, counter stream 465,
  return 176, and the five ending continuations 110 traversed instructions.
  Marker post-pickup retirement cannot kill immediately after seven successful
  child allocations; the already-ported direct wait test covers that suffix.
- The result-row tests cover all 600 traversed instructions. Companion actors
  cover 515 of 518: the three shared parent-retirement instructions cannot
  follow ten successful child allocations and have a direct existing test.
- Arc tests cover all 479 instructions in the new paths, including signed
  remainder packing and zero-divisor faults. The approach/return and
  acceleration/shake families cover all 393 instructions in their new paths.
- The ending presentation and shared bookkeeping tests cover all 402
  traversed instructions. Earlier scene setup and results cover all 1,259.
  Every real scene-script command is also tested with zero/one free task
  blocks; direct board stops verify both odd-address CPU-fault paths.
- Thirty more distinct mutations were caught and restored: result cap,
  zero suppression, decimal divisor/carry; companion radius, acceleration,
  stream stride, wait-frame code and D7 toggle; arc arrival, height shift,
  input mask, pulse D7 and signed remainder; approach effect, aperture and
  direction; acceleration launch, spark cutoff and initial step; ending
  fade, special glyph and object count; bookkeeping counter/game caps;
  scene fade, signed winner comparison, byte D1 forwarding, overflow cursor
  and odd-target fault PC. Total: 75 caught/restored deliberate mutations.
  The special-glyph mutation initially survived an 8-bit tile fixture; the
  corrected 16-bit tile fixture catches it.
- Original overflow is tested by stopping the oracle directly at `0x8426a`
  and comparing the native CPU-fault halt as well as machine state.
- Final checks passed: `cargo build --release --workspace --all-targets`,
  `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets --release -- -D warnings`,
  `cargo test --workspace --release`, and
  `cargo test --release -p pacman-arrangement --test session -- --nocapture`.
  The explicit session completed 3,600 frames at 95.9% native calls, with
  eight oracle handlers.

Full 86,327-frame recorded replay (all 142 new inventory ports):

- `hybrid recovered 0 mismatched calls`
- `native share of handler calls 87.3%; 146 handlers ran on the oracle:`
- No divergence dumps.

The only entries at/above `0xaf000` in the printed oracle list are the three
native hooks. The printed list counts
oracle verification of native VBlank hooks (`0xb3886`, `0xb6392`, `0xb63fc`):
these hooks are registered and run natively, with their writes checked on
every invocation and interrupt register preservation modeled.

## Remaining handlers

None in the supplied 144-entry inventory. This report covers the recorded
package; it does not claim all statically discovered unobserved game handlers
are implemented.
