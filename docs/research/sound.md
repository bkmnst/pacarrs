# ND-1 sound research

> Research retained from ncv2rs. Measurements below describe the original
> experiments. For current portable setup, see [development](../development.md);
> any `.deps/env.sh` in command examples is an optional local path setup.


The H8 sound sequencer runs from timer 0 overflow at approximately 120 Hz.
It consumes a shared-RAM mailbox, schedules notes for the 32 C352 voices,
and writes their registers before strobing the chip. External IRQ5 handles
board I/O independently. The first native milestone should match the
firmware's ordered C352 bus transactions and shared-RAM changes at each
timer tick. The chip and host audio output can then be verified separately.

Addresses are hex. H8 instruction PCs and ROM offsets refer to the World
`ncv2` set's `ncs1sub.1d`. **Verified** here means observed in the named
ROM, MAME model, or Rust source. A trace confirms only the paths it ran.
Semantic names marked **(inferred)** describe how a field appears to be used.

## Hardware

MAME references are relative to the local 0.276 source tree. `ND1` below is
`src/mame/namco/namcond1.cpp`, `C352` is
`src/devices/sound/c352.cpp`, and H8 peripheral references are relative
to `src/devices/cpu/h8/`.

| H8 byte addresses | Mapping and evidence |
|---|---|
| `000000–07ffff` | 512 KiB external program and sequence ROM. ND1 lines 460–464, 602–607. |
| `200000–20ffff` | All 64 KiB of 16-bit shared RAM, also visible to the 68000 at `400000–40ffff`. Equal byte offsets, big-endian words on both buses. ND1 lines 342–348, 460–464. |
| `a00000–a07fff` | C352 16-bit register aperture. ND1 line 464. Only the offsets below have implemented semantics in this model. |
| `c00000–c00001`, `c00002–c00003` | DIP/cabinet and player inputs, respectively. ND1 lines 465–466. H8 reads individual byte lanes at `444a`, `44dc`, `4502`, `454e`. |
| `c00010–11`, `c00030–31`, `c00040–41` | MAME no-op board ports. Firmware writes them in the IRQ5 handler. ND1 lines 467–469, H8 `4430`, `4440`, `45f4`, `460a`, `4612`. |
| `fffd10–ffff0f` | 512 bytes of on-chip RAM in 24-bit mode. Stack starts at `ffff00` and grows down. Firmware also uses this area for scratch, timer state and two dispatch tables. `h83002.cpp` lines 34–38, H8 `1002`, `10e0–1132`, `117c–1192`. |
| `ffff1a–1b`, `ffff1e–1f` | MAME no-op ports annotated for Abnormal Check. ND1 lines 470–471. |
| `ffff20–3f`, `ffff60–9f`, `ffffa8–ad`, `ffffb0–bd`, `ffffc5–da`, `ffffe0–e9`, `fffff2–f9` | On-chip DMA, timers, watchdog, serial, GPIO, ADC and system/interrupt control, respectively. Only the individual registers in `h83002.cpp` lines 40–139 are mapped. Initial writes to `ffffec–ef` and `fffff3` also occur in the ROM (`100a–1022`, `1058`). MAME's peripheral map has no corresponding handlers there. |

ND1 lines 65–79 and 482–498 give the 49.152 MHz master, 12.288 MHz
68000 and 16.384 MHz H8 clocks. The board model holds the H8 in reset at
machine reset. A nonzero 68000 write to `c3ff0a` releases it and enables the
vblank IRQ5 pulses. A zero write disables the pulses. See ND1 lines
290–295, 316–327, 342–348, 474–479. The configured raw screen uses
6.144 MHz, 402 clocks per line and 261 lines initially (ND1 lines 514–520).
The VDP can reconfigure the frame period (`src/mame/namco/ygv608.cpp`
lines 2393–2431). Use emulated time for the sound clock.

### C352 register and voice model

The C352 clock is 24.576 MHz. Division by 288 gives 85,333⅓ output frames
per second nominally. MAME calculates the integer rate 85,333 Hz.
The existing Rust `ND1_SAMPLE_RATE` uses the fractional quotient. MAME
connects front left/right to the speakers at unity gain. The rear DAC
is absent in the ND-1 configuration. See ND1 lines 524–532,
C352 lines 356–369 and `crates/ncv2-audio/src/c352.rs:14–18`.

For voice `v = 0..31`, the base byte address is `a00000 + 0x10*v`.
Each field is a word. The Rust chip API uses **word offsets** measured
from `a00000`.

| Byte displacement | Register |
|---|---|
| `+00`, `+02` | Front and rear target gains. The high byte is left and the low byte right, each an independent unsigned 8-bit level. |
| `+04` | Unsigned 16-bit phase increment. |
| `+06` | Playback flags and status. Busy, key-on, key-off, loop trigger/history, phase inversion, playback format, interpolation and looping flags are defined in `src/devices/sound/c352.h:48–67`. FM and loop-trigger are defined there without corresponding playback behavior in this MAME model. |
| `+08`, `+0a`, `+0c`, `+0e` | Bank, start, end and loop offset. Initial position is `(bank << 16) | start`. The ROM interface addresses 24 bits. |
| `a00400` (absolute) | Global control, readable and writable. MAME stores it and leaves its effect unknown. H8 boot writes `0x0e9f` at `11c4`. Sequencer opcode `02` can change it through `19de–19f8`. |
| `a00404` (absolute) | Full-word strobe to execute pending key-ons and key-offs on all voices. The value is immaterial in the model. The H8 writes it after the voice pass at `29d4`. |

See C352 lines 184–256, 345–354 and `c352.h:16–18`. Voice and control
writes merge active byte lanes. Reads and writes synchronize the stream
first. Key-on resets phase to `ffff`, zeros sample history and four ramped
gains, sets busy and clears key-on and loop history. Key-off clears busy
and key-off. If both were set, the model applies key-on first.

Each output frame advances each busy voice's fractional phase. A carry
fetches one signed linear 8-bit sample expanded to 16 bits, a sample from
the chip-specific µ-law table, or a value from a shared noise LFSR. The
average fetch rate is `output_rate * freq / 65536`. Playback can step
forward or backward, loop within a bank, ping-pong, or link to a new bank.
A nonlooping end clears busy. Noise bypasses ROM position advancement in
the model. A phase half-step/carry moves each current gain one unit toward
its target. This is the chip's volume slew. Longer musical volume envelopes,
panning and pitch changes are implemented by H8 register updates. The chip
linearly interpolates unless the filter-disable bit is set, applies phase
inversion and scales by each current gain, sums across voices, then shifts
by three and narrows each of the four mixes to signed 16 bits. The right
phase bit applies to both right outputs. See C352 lines 62–181, 371–388
and H8 `30b0–32f6`, `3c14–3d5a`.

### ROM layout

`crates/ncv2-rom/src/spec.rs:80–88,110–148` identifies the files by size
and hashes and loads both at offset zero. `RomSet` exposes assembled
`mcu` and `samples` buffers (`crates/ncv2-rom/src/lib.rs:305–310,337`).
Reading and hashing both members in the local ZIP matched MAME ND1
lines 606–607 and 615–616.

| Region | ZIP member | Size | CRC32 | SHA-1 |
|---|---|---:|---|---|
| H8 program and sequence data | `ncs1sub.1d` | `0x80000` | `365cadbf` | `7263220e1630239e3e88b828c00389d02628bd7d` |
| C352 sample bytes | `ncs1voic.7c` | `0x200000` | `ed05fd88` | `ad88632c89a9946708fc6b4c9247e1bae9b2944b` |

The sample file is contiguous, with no load interleave or byte swap.
A bank is a 64 KiB slice addressed by the voice position. The H8 uses wave
descriptors in its own ROM to specify sample format and offsets. Following
the 415 little-endian descriptor pointers from `87fe` to the first
descriptor at `8b3c` finds 307 linear, 105 µ-law and 3 noise entries by the
flags at descriptor `+4`. Masking their bank words to eight bits gives a
maximum bank of 30. The largest direct bank/offset combination among start,
end and loop fields is `1e03ec`, within the loaded sample image. These are
descriptor counts, including aliases, and address bounds for the table
fields. The H8 can adjust start and link playback can affect subsequent
positions. See H8 `3d76–3e22`, `2e54–2e74` and C352 lines 62–115.

MAME mirrors the World set's 2 MiB region through the 24-bit sample
address space (`src/emu/dirom.ipp:66–92`). ND1 lines 624–634 declare a
16 MiB region for `ncv2j` with the same 2 MiB file loaded at zero.
Rust currently keeps 2 MiB and masks by the loaded length for both sets
(`spec.rs:151–155`, `c352.rs:168–173`). Revisit that difference if a
reachable linked or offset path fetches outside the loaded bytes.

## H8 program

### Reproduce the disassembly

A working GNU H8/300H objdump (Debian binutils 2.16.1, arm64) was found
under the adjacent checkout's `.deps/h8300` and run. The identical
source ROM was also inventoried with REA
(`ev_5ff5c488521dd1fb0c37a5fb3ca4fb923ad3565fae78d68b2a0394f4a4ebfa2e`,
archive SHA-256 `b678b649a7f54d2e766650d95ebcc030e12de42c56c8782cd2eb7d06f0c6aa2a`).
Use confirmed instruction entry points for focused listings. Linear output
decodes embedded data as instructions. This objdump can print an unsigned
target for short backward branches. For example, `14f6` is inside an
immediate and `1504` branches back to `14fa`, as follows from the signed
8-bit displacement relative to the next instruction.

```sh
source .deps/env.sh
sound_tmp=$(mktemp -d)
python3 - "$sound_tmp/mcu.bin" <<'PY'
import os
import pathlib
import sys
import zipfile

with zipfile.ZipFile(pathlib.Path(os.environ["NCV2_ROM_PATH"]) / "ncv2.zip") as rom:
    pathlib.Path(sys.argv[1]).write_bytes(rom.read("ncs1sub.1d"))
PY
h8_objdump=${NCV2_H8_OBJDUMP:-h8300-hitachi-coff-objdump}
"$h8_objdump" -D -b binary -m h8300h --start-address=0x1000 --stop-address=0x3e26 "$sound_tmp/mcu.bin"
```

The local tool comes from `binutils-h8300-hms_2.16.1-13_arm64.deb`.
On a host with a matching package in its apt indexes, `apt-get download
binutils-h8300-hms` followed by `dpkg-deb -x` into a private tool directory
is sufficient and requires no root. Check `-i` for `h8300h` support.

### Entry, scheduling and reset

- The vector table uses big-endian 32-bit entries. Vector 0 goes to
  `1000`. Vector 17 (external IRQ5) goes to `016c`, calls `433a`, then
  returns from interrupt. Vector 26 (timer 0 overflow) goes to `00f8`.
  The remaining entries through vector 60 point at one-instruction
  `rte` stubs at `00f4`, `00f6`, `016a`, or `0172`.
  Peripheral vector assignments follow `h83002.cpp:156–164`,
  `h8_intc.cpp:266–272` and `h8_timer16.cpp:291–301`.
- Reset sets up ports and interrupt control, calls `10b6` to initialize
  the sound side, and calls `43ba` to initialize board services. The
  word tables at ROM `3e26` and `3e58` populate on-chip RAM at
  `fffe10` and `fffe40`. The first table has a zero terminator at
  `3e56`. The second has a zero terminator at `3eb8` and holds
  both sequencer opcodes and helper entries. Boot writes command
  `4000` to the first mailbox after checking the sequence table header
  (`113c–115e`). It enables timer 0 and unmasks interrupts. The
  foreground calls the serial service at `46c6` in a loop (`10b0–10b4`).
- `1084–10aa` configures timer 0 at `ffff64` with TCR `83`
  (divide by eight, no automatic clear), TIER `fc` at `ffff66`
  (overflow enable) and TCNT `bd55` at `ffff68`. TSTR at `ffff60`
  starts channel 0. The overflow handler clears TSR bit 2 and reloads
  TCNT before calling `122a` (`0114–0148`). Counting
  `0x10000 - 0xbd55 = 17067` prescaled counts predicts about
  119.998 Hz before handler latency. The exact interval includes IRQ
  entry/reload latency and can depend on overlap with board IRQ5.
  See `h83002.cpp:61–70`, `h8_timer16.cpp:265–301,683–723`.
- `122a` advances a wrapping 16-bit timebase by `0x40`, checks a
  reentry guard, checks reset, latches the high byte of `20058a` and
  dispatches the command scan at `12b6`. That scan runs due sequences,
  then calls the physical voice pass at `28d4`, which consumes queued
  events, advances envelopes, writes registers and strobes `a00404`.
  It then services the raw C352 write queue if its consumer and producer
  bytes differ (`1296–12a6`, `15aa`).
- At `1246` the reset test reads only the high byte of shared word
  `200580`. A byte of `5a` reaches `14dc`, which first writes
  `a5a5`, clears the command words, ownership table and work areas
  listed below, zeros voice flags on the C352 and resets selected voice
  fields. The last shared write clears `200580` to zero at `156e`.
  The guard is cleared and the normal scan is skipped for that tick.
  The 68000 waits for zero (`1469e`) and then posts `4000`
  (`146a6`).

### Mailbox and command IDs

`0x146b4` stages 68000 requests at `400b60 + 2*slot` using a byte
from `1481e + (code & 03ff)`. `0x14792` (Rust `sound::flush`)
scans the 32 staging words from high slot to low. Bit 14 replaces the
mailbox word at `400100 + 2*slot`. Otherwise the writer ORs in just
the high nibble. `0x146f4` writes zero to both slots. The H8 works on the
mailbox in ascending order and never reads the staging slots in the
command scan. `0x14722` on the 68000 writes one big-endian parameter word
at `400200 + 2*(index & ff)`. Individual sequence opcodes read its high
or low byte, or the whole word. There is no common parameter struct attached
to a sound number.

| Mailbox bits | H8 handling |
|---|---|
| `4000` | Start/restart. `140a–14da` detaches the old sequence if active, assigns an owner, changes the mailbox to `(old & 3fff) OR 8000`, sets its due time to the current clock, loads the script PC/bank and resets selected state. |
| `8000` | Running state. The normal update follows the owner word to the owner's mailbox. When the owner becomes inactive, the interpreter takes its shutdown path (`12fe–1332`, `1824–1828`, `23f6–2578`). Completion clears bit 15 and resets the owner word to `0100`. |
| `2000` / `1000` | Level alteration paths (`138c–1408`). Bit 13 takes the accumulator path and clears active when the new count reaches `d000` or higher. Bit 12 adds the byte at `fffdf7` to the selected level with saturation. A fade and an attenuation offset, respectively **(inferred)**. |
| `0800` | Keep a caller-supplied owner word. ROM opcodes `0d/0e` post `4800 OR id` and point the owner at the parent mailbox slot (`1bb0–1c0c`). The normal start path points the slot at itself. |
| `07ff` | Sequence index in the H8 lookup. The 68000 channel lookup uses ten bits, so preserve these masks independently. No bounds check was found in `1452–147a`. |

The offset-zero header word at H8 ROM `8000` is little-endian and points
to `800e`. The index selects three bytes, a little-endian PC word and a
bank byte. This ROM has 677 complete entries in that span, IDs `000–2a4`,
before the next table at `87fe`. There are 441 entries that resolve to a
different target than ID 0, and 236 entries resolving to ID 0's
`00abd0`. ID 0 runs the initialization script. The other 235 entries alias it.
For example the 68000 request `410a` selects sequence `10a` at
`019a44` and `418c` selects `18c` at `01c4ab`. The header's
bank byte is the high address of the script, independent of the sample bank.
Keep the table in the local ROM and derive it at runtime. Friendly names
for all command IDs would require more 68000 caller and gameplay evidence.

### Sequence encoding

The interpreter at `1824–1988` compares the current and due clocks
using a wrapping word subtraction and the sign flag. When a sequence is
due, it restores the saved bank and 16-bit PC. A byte with bit 7 set
advances the PC and loads a wait count from bits 0–6. Subsequent due
passes decrement the count and yield, including the pass that reaches zero. Other bytes index a handler by bits 0–5
and leave bit 6 available to the handler. The mask forms at `1a58`
and `2114` use an eight-bit voice mask, iterating the high bit first.
Their compact form can supply one common byte in place of separate
bytes for the selected lanes. After yielding, `197a–1984` adds a time
increment to due time and stores the script PC. Tempo uses the
multiply at `195a–1968` or a parameter-word source through `196c–1978`.
Stream pointers in commands are little-endian low words with a separate
bank where applicable. Shared RAM fields written by the instructions
use the H8 bus byte order.

The read-only dispatch data at `3e58` establishes the following
opcode families. Names for musical effects are **(inferred)** from the
destination fields and consuming routines. The operand column describes
the forms recovered at the handlers.

| Opcode | Handler | Operands and effect |
|---|---|---|
| `00,05,16` | `198a` | No operands, immediate return to interpreter. |
| `01` | `198c` | LE address selector and byte. Recognizes selectors for the voice and sequence counts at `200582/584`. |
| `02` | `19ce` | LE selector and LE word. Remaps `2400` to the C352 control word and `00dc` to local state at `fffdec`. Other selectors take the generic indirect store. |
| `03,06,07` | `1a10,1afc,1b06` | Field offset, then immediate byte or parameter index. High bit of offset selects a parameter high byte. `06` and `07` also change tempo/level source state. |
| `04,08,0f,1a,1c,1d,28–2b` | `1a50,1b14,1c0e,1caa,1cc0,2704,27c6–2816` | Masked voice-lane field updates. The offset's high bit selects parameter low bytes. Individual handlers have side effects such as selecting a preset pointer, updating a timestamp/selector, assigning a physical voice, or setting a mode byte. |
| `09,0a` | `1b2a,1b46` | One parameter index. Store a pointer derived from `0201 + 2*index` as a sequence state source. |
| `0b,0c` | `1b68,1b90` | Two bytes initialize a fixed-point tempo ramp, or a length byte precedes an inline tempo table. `18c8–195e` consumes these paths. |
| `0d,0e` | `1bd2,1bb0` | Target mailbox slot and LE ID word or parameter-word index, respectively. Start a child sequence and set its owner. |
| `10,11,12,13,14,15` | `25b2,23a0,25ca,266a,23ec,23f6` | Banked jump, call, two counted loop forms, return-or-end, and termination. Jump/call operands are LE PC plus bank. The loop forms carry a count before that triple. Call and repeat stacks live in the sequence record. |
| `17` | `237c` | Copies inline bytes into `200400` until a byte whose low seven bits are zero, then increments `2004fa`. |
| `18,19` | `1c44,1c5c` | Select lane or preset, then a LE mask. The first bit gates a word field, subsequent bits gate individual byte fields. |
| `1b` | `1cde` | Masked voice updates with two formats selected by the sign of the second operand. The alternate format loads words from the parameter area. |
| `1e,1f` | `1db8,1f26` | Operand mode and operation/condition bits select parameter arithmetic and conditional control flow. `1e` supports parameter operands or immediate byte/LE word, saves condition flags and can update a parameter word. `1f` selects one of two banked destinations using comparisons or the saved flags. |
| `20–27` | `2076–20e6` | Field-specific masked events. The shared parser at `2114` reads a mask and per-lane or common operands. Note and voice control events are queued at `21fe–22ec`. Some paths source the operand from a parameter word. |
| `2c,2d` | `282c,1b5c` | `2c` consumes a byte. It selects a helper address in a register but then overwrites the register with a load from the dispatch slot. `2d` clears a state word and enters the byte-field update at `1a10`. |
| `2e` | `2848` | Copies 64 inline bytes to `200180–2001bf` and installs the gain-table helper at `2fd0`. |
| `2f` | `286e` | Mode byte, parameter index and a three-byte address. Modes 0–3 copy a byte or word between the parameter bank and the supplied bus address, in either direction. |

The seven LE header pointers at `8000–800d` locate the command table
and the sample/instrument data. Their consumers establish the following
formats.

| Header offset | Target in this set | Consumer and record format |
|---|---|---|
| `8000` | `800e` | `1452–147a`, three-byte sequence entry. |
| `8002` | `87fe` | `3d76–3e22`, LE pointer to a descriptor with six LE words. These supply a pitch term, C352 bank and flags, and start/end/loop. The start word can have a per-voice offset added. Linked descriptors are followed by the handler at `353c`. |
| `8004` | `9d9c` | `2b2c–2b7c`, LE pointer indexed by a one-based selector. The target begins with a two-byte value and one-byte control, followed by the data read by the selected voice update routine. |
| `8006` | `a616` | `2b80–2bc2`, LE pointer indexed by a one-based selector. `3cb0–3d44` consumes pairs for the level envelope **(inferred)**, with `00` for indexed redirection, `fe` for a hold path and `ff` for termination. |
| `8008` | `a1de` | `2cd4–2db6`, LE pointer indexed by a one-based selector. `37e0–3c12` and related helpers handle panning/mode paths **(inferred)**. |
| `800a` | `aad0` | `2dbe–2e50`, eight-byte records with no pointer indirection. Two bytes are looked up through the curve table at `401c`, and the record initializes fields for the periodic modulation handler `3306`. |
| `800c` | `abc0` | `22f0–237a` selects a 16-byte record with the lane's one-based selector. After the leading byte it tests seven preset/threshold pairs, then uses the last preset as the fallback. A preset byte of zero selects the source lane record. |

### State and event order

The tracker separates a sequence slot, its eight logical lanes and the
32 physical voices. An instrument/voice claim can replace a previous
owner (`1636–1710`, `2704–27c4`). Priorities, queue cursors and
timestamps are observable state. Preserve their wraparound and processing
order even if they are represented by named fields.

| Shared H8 RAM field | Verified layout and use |
|---|---|
| `9500 + 0x50*slot` | Sequence record. `+00` due time, `+0a` command/status, `+10` PC, `+12` bank, `+14–16` depths/indices for subroutine and loop frames, `+18` level state and `+1a` wait count. `+22` starts the three-byte return records and `+34/+44` start the four-byte repeat record groups. See `147e–14b0`, `182c–1988`, `23a0–23ea`, `25ca–2702`. |
| `a000 + 0x100*slot + 0x20*lane` | Logical lane. `+00` wave/event word, `+11` physical voice selector, `+13` allocation/enable, `+16` pointer to physical record, `+18` pointer latched into an event, `+1a` event value and `+1b` mask state. See `140a–14da`, `1636–1674`, `2114–22ec`, `2704–27c4`. |
| `c000 + 0xc0*voice` | Physical voice. `+00` current descriptor index, `+10/+12` descriptor and linked-data pointers, `+14` bank, `+2c` waveform flags, `+34/+35` queue cursors, `+36` next event pointer, `+38` active/status and `+3c` lane pointer. `+18–2f` and `+40–73` include envelope, pitch and pan state. The eight records at `+80 + 8*i` hold due word, event word and two pointers. See `1532–1568`, `224a–22dc`, `28d4–2ab4`, `30b0–32f6`, `3d76–3e16`. |
| `d800–dbff`, `dc00–dfff` | Voice claim priority and lane index by physical voice and sequence slot. `15e8–1634` writes the paired bytes. `16a4–1710` scans priority and reconstructs a winning lane. `23f6–243c` removes a departing slot's claims. |

A due event selects or reuses a wave descriptor and can write start,
end, loop, bank and key flags in separate bus transactions. The voice
update can read C352 busy/loop-history flags, advance linked samples
or software envelopes, and write pitch and up to four gains before the
key strobe. Use `29dc–2e74`, `30b0–32f6`, `353c–3640` and
`3c14–3d5a` as entry points. The gain path uses ROM curves (`411c`
and `415c`) and the pitch path interpolates ROM words at `425c`.

## Shared-RAM contract

The table uses four-digit **RAM offsets**. Add `200000` for the H8 or
`400000` for Rust and the 68000. R and W describe the H8. Address ranges
include both endpoints. Table and record ranges describe their layout.
The probe below records exact byte lanes actually accessed within them.

| Offset | Access and timing | H8 evidence |
|---|---|---|
| `0000–00ff` | W, zero-filled once at boot. | `43ba–43d4` |
| `0000–0001`, `0002`, `0003`, `0004–000b` | IRQ5 R/W handshake word, R/W busy byte bit 6 while IRQ5 runs, W DIP status, W four sampled input words when the handshake requests them. Boot initializes bit 7 at `0002`. The sound tick can also follow an unset owner pointer to `0000`. | `4356–435c`, `4392–4398`, `4412`, `4448–4578`, `12fe–1304` |
| `000c`, `000d`, `000e–000f` | IRQ5 polls board output requests. R/W watchdog byte at `000c`, R `000d`, R word at `000e`. | `441a–4446`, `457c–4618` |
| `0010–0017`, `0018–001f`, `0020–0027` | IRQ5 W ADC result bytes when complete, R/W four coin totals on edges, R/W four meter countdown words in the output cycle. | `4460–44a8`, `45a0–45e6`, `464e–46c4` |
| `0030–0032`, `0034–003f`, `0040–0042`, `0044–004f` | R/W serial channel flags at `0030` and `0040`. R configuration bytes and length/buffer descriptors on request. Boot writes both flags. The foreground configures SCI0/1 and handles buffered transfers through these descriptors. | `43fa–4406`, `46c6–49fa` |
| `0050–0073` | Three 12-byte copy descriptors. IRQ5 R/W status byte, R width mode, BE count, source and destination. Bit 0 requests service. The H8 writes `40` while copying and `80` when done. Source/destination payload is R/W as specified by the descriptor. Word/long paths advance per element, and the default byte path uses `eepmov.w`. The World boot probe saw writes to `6800–6fdf` from this service. | `49fc–4a5e` |
| `00a0–00a5`, `00c8–00c9` | IRQ5 R/W previous input bytes, meter cycle index and output latches. | `4450–4564`, `457c–4600` |
| `00a8–00ab`, `00ae–00b3`, `00b6–00bb`, `00be–00c3`, `00c6–00c7` | Foreground R/W serial transfer pointers and countdowns. Long pointers start at `00a8/00b0/00b8/00c0`, words at `00ae/00b6/00be/00c6`. The pointed-to buffers are R for transmission and W for reception. | `4704–474c`, `47a4–47ec`, `4824–492e`, `49a8–49c4` |
| `0100–013f` | R/W sequence mailbox. Scan on each normal audio tick, W at start/finish/fade and on child start, W all words on sound reset. | `115e`, `12d6–1304`, `13e8–13f6`, `1436–144e`, `14fa`, `1bfe`, `2550–2558` |
| `0140–017f` | R/W 32 owner pointers. Each holds a low H8 address word, normally pointing into `0100–013f`. Read when following owners, write on start/finish or child start. Owner pointers persist across the sound reset loop. | `12fe–1304`, `1436–1440`, `1792`, `1c06`, `2560` |
| `0180–01bf` | W inline curve bytes when opcode `2e` runs, R in the gain path after it installs the new helper. | `2848–286c`, `2fd0–301a` |
| `0200–03ff` | R/W 256 big-endian parameter words. Scripts can use both byte lanes as operands or do arithmetic and copies. Some voice updates read a parameter directly. | `1a24–1a3c`, `1ad0–1adc`, `1b30–1b56`, `1bb0–1bc8`, `1e26–1e78`, `286e–28ce`, `3110–3120` |
| `0400+`, `0420–0425`, `04fa` | W variable-length byte string at `0400` on boot or opcode `17`. Observed `0400–0408`. W six board-identification bytes at `0420` during boot, including terminator. W `ff` at `04fa` at boot and R/W increment after each string copy. | `1134–1138`, `11e6–11e8`, `237c–239e`, `43d6–43ec` |
| `04fc`, `04fe`, `0500 + 4*i` | Raw chip-write queue. Boot zeros both cursor words. Audio tick reads their high bytes, uses consumer `i` to read a BE address/value word pair and writes it to the chip aperture. Increments the consumer byte after each item until it equals the producer. The entry pointer advances by four during the loop without reapplying the byte mask, relevant if the queue wraps. Observed only entry 0 in these probes. | `11d0–11d6`, `1296–12a6`, `15aa–15e6` |
| `0580–0581` | R high byte on audio tick. W both bytes with busy acknowledgment then zero on requested reset. | `1246–1250`, `14e6`, `156e` |
| `0582`, `0584` | R/W voice and sequence counts. Boot sets both to 32. Scripts can update them through opcode `01`. The allocation and voice passes read the voice count. The slot scan reads the sequence count. | `11fa–1206`, `1340`, `16a4`, `19b0–19c8`, `29b0` |
| `0586–0587`, `058e`, `0590`, `0592–0593` | W initial values at boot (`425c`, `02`, `38`, `0000` respectively). Further roles unconfirmed. | `10d4–10de`, `11ca`, `120a–1214` |
| `058a–058b` | W `ffff` on boot. R high byte on normal sound ticks. The latched byte at `fffe04` masks a gain-curve input in the routines at `2fd0` and `301e`. | `11dc–11e0`, `1258–125e`, `2fe6–2fea`, `3034–3038` |
| `9500–9eff`, `9f00–9f3f` | R/W 32 sequence records and 32 physical voice owner words. A reset clears both spans. | `12b6–14da`, `14f4–1512`, `1636–1710`, `1824–1988` |
| `a000–bfff` | R/W logical lane records, eight per slot. Start clears each lane's enable byte and the script and allocation paths populate selected lanes. | `14b4–14d6`, `16d8–1710`, `1a58–1afa`, `2114–22ec` |
| `c000–d7ff` | R/W physical voice state and event rings. Reset touches selected fields at `+00,+34,+36,+38,+3e` of each record. The address `cb00` is voice 14's first event (`c000 + 14*c0 + 80`). | `152c–1568`, `224a–22dc`, `28d4–3e22` |
| `d800–dbff`, `dc00–dfff` | R/W claim metadata. Reset clears `d800–dbff`. The paired lane metadata at `dc00–dfff` is accessed on allocation. | `1516–1522`, `15e8–1710`, `23f6–243c` |
| `e000–efff` | W clear on cold boot. R/W preset records at `e000 + 0x10*index` when a lane references them. | `1194–11a4`, `1c2a–1c40`, `1c5c–1ca8` |

The fixed and indexed accesses above coexist with bus-addressed paths.
Opcode `2f`, the generic store in `02`, the serial buffers and the
IRQ5 copy descriptors can touch additional offsets according to their
operands. The main CPU can populate full shared-RAM pointers for copy
requests. Pointer-based voice/owner accesses depend on the contents of
their tables. The test bus should expose the entire 64 KiB on both
sides. An address whitelist from the observed session would miss valid
board accesses. Full-song paths, other game sessions, service modes and
serial traffic still need coverage.

### Comparison with ncv2-rs

- `crates/ncv2-core/src/sound.rs` models the 68000 staging slots,
  start/OR behavior and stop operation. Its flush is already
  differentially checked against the 68000 ROM by
  `queue_reset_and_sound_flush_match_original` in
  `crates/ncv2-core/tests/oracle_system.rs:186–205`. The H8 contract
  begins once the word exists at `400100`. The parameter-bank routines
  `14722/1473c` operate directly on shared RAM.
- `system/credits.rs:104–118` clears the staging table, mailbox and
  first `0x40` bytes of parameters, writes `40058a` and implements
  a `5a5a` reset request. With board audio attached it waits for the native
  driver's reset completion; CPU-only tests retain immediate acknowledgment. The dev-only 68000 oracle
  also uses a configured clear-on-write acknowledgment
  (`crates/ncv2-oracle/src/lib.rs:130–141,299–307`,
  `crates/ncv2-testkit/src/lib.rs:61–62`). The firmware passes through
  `a5a5` and clears/reroutes its work state before releasing the 68000.
  Reconcile both ends when replacing the shortcut.
- `system/boot.rs:42–46,65–99` models boot with the ready bit set and
  zero elapsed diagnostic time. It passes `406800` as a board buffer.
  The MAME run confirms that the H8 can write that buffer via the
  copy service. The sound workspace `409500`, `40a000` and
  `40cb00` belongs in the same `Ram` image as the core state. The
  existing main-side sound routines have no allocator for that workspace.
- `system/frame.rs:38–43,97–118` calls `SubCpu::exchange` for the
  input handshake after the game tasks. `ScriptedSub` in
  `crates/ncv2-testkit/src/lib.rs:552–567` supplies scripted input and
  clears the handshake. Keep IRQ5 time and inputs independent of timer 0.
  Putting a fixed number of audio ticks behind this hook would miss
  intervals when the main loop stalls or skips.

### Reproduce the runtime evidence

Run [the probe](../../tools/re/ncv2-sound-probe.lua) in an empty temporary
directory with the local MAME 0.276 wrapper. The `R` and `W` lines give
direction, H8 PC, aligned address, byte-lane mask and count. The high
mask byte selects the even address and the low mask byte selects the
odd one. The callback PC can already refer to the next instruction.
`C` counts C352 writes. Separate summaries report started IDs, full-word
key-on formats/banks and reset writes. Use the timestamps for a mean
IRQ rate. The TSV is generated locally.

```sh
source .deps/env.sh
sound_probe="$PWD/tools/re/ncv2-sound-probe.lua"
sound_tmp=$(mktemp -d)
cd "$sound_tmp"
for sound_mode in session sweep; do
    SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy \
        NCV2_SOUND_PROBE_MODE="$sound_mode" NCV2_SOUND_PROBE_OUT="$PWD/$sound_mode.tsv" \
        mame ncv2 -rompath "$NCV2_ROM_PATH" \
        -bench 45 -skip_gameinfo -autoboot_delay 0 -autoboot_script "$sound_probe" \
        -nvram_directory "$PWD/$sound_mode-nvram" -cfg_directory "$PWD/$sound_mode-cfg"
done
```

The 2,200-frame input session observed 4,224 timer polls over a
35.225393-second first-to-last span (119.89 Hz), 24 distinct started IDs
and five `a5a5 → 0000` pairs. It touched 6,362 distinct shared bytes on
reads and 15,550 on writes, including boot initialization and board
I/O. In the title/game runtime it saw linear and µ-law key-ons. The
command sweep derives slots from the actual World 68000 ROM and drives
442 IDs through the original H8. It resets between IDs and starts each
command for a short interval while the main CPU continues to run. The
2,268-frame sweep observed all 442 requested IDs start, 579 starts
including repeats and child starts, and 445 reset acknowledgment pairs.
It recorded 39,448 C352 writes, including 3,913 key strobes. All of those
writes had mask `ffff`. Together the runs accessed 8,566 distinct shared
bytes on reads and 18,882 on writes. The sweep exercises command
acceptance and early sequence effects. Long waits, late loop
branches, simultaneous sounds and title-specific parameter sequences
require dedicated scenarios.

## Verification strategy

A dev-only H8 oracle is feasible. The adjacent `reversenamco` checkout has
an MIT-licensed `libh8300h` fork under `native/third_party/libh8300h`,
with a bus adapter in `native/src/legacy_h8_backend.cpp` and capture replay
in `native/src/h8_state_test.cpp`. The local binaries in `build/native`
produced the following results against the local captures. The ROM SHA-1s
are given above.

| Existing test | Result and scope |
|---|---|
| `reversenamco-h8-eepmov-test` | Passed the fork’s synthetic word-transfer check. The MAME copy fixture below established that `eepmov.w` transfers bytes using a 16-bit count. |
| `reversenamco-h8-state-test --boot` | Matched 135,393 of 135,393 traced H8 instructions with externally injected interrupts. |
| `reversenamco-h8-state-test`, capture 2040 to 2041 | Ended at the captured CPU state with zero internal RAM and C352 register differences. Shared RAM differed at 247 bytes. This is a reference for the core and sound bus. Simultaneous 68000 mutations and device timings need controlled replay for a complete comparison. |
| `reversenamco-c352-state-test`, capture 2040 to 2041 | Found 1,428 output samples of advance with zero dynamic chip-field differences in the sibling C++ model. This verifies one replay of captured chip state. |

The invocation arguments are in that checkout's
`native/CMakeLists.txt:642–671`. The boot test injects interrupt vectors
from a trace. It establishes instruction semantics for that path. Timer
phase, MMIO width, IRQ priority and board interactions still require
verification.

Build the H8 adapter as a dev-only package with its own tests first.
Keep the current 68000 oracle and comparison harness intact. Qualify
the core against MAME with cold boot, one audio interrupt, then a
multi-tick command replay. The minimal controlled bus includes the
H8 program, the two RAM regions and C352 reads/writes. Add reset/vector
entry, timer reload and IRQ5 behavior where the test needs them. Model
the bus at the transaction width of the instruction. A byte-only callback
adapter must reconstruct word transactions accurately, especially the
full-word key strobe and byte-lane merge. Include `eepmov.w` for board
replays. For isolated timer tests, start from a valid H8 reset or
snapshot and inject a single interrupt at a defined boundary. Avoid
using the sibling checkout's instruction-count schedule as the
general timer model.

| Test tier | Compare | What it detects |
|---|---|---|
| Per-command/per-tick differential | Identical initial shared image, driver state and chip state. Replay 68000 mailbox and parameter mutations at specified times. Compare ordered C352 reads and writes with register address, data, width and mask, final 64 KiB bytes, and the exact sequence of intermediate handshake and owner writes. Record the first divergent PC, tick, address and state. | Wrong command handling, ordering, addressing, state and key strobe behavior. An end-state-only compare can miss overwritten registers or transient acknowledgments. |
| Timed chip replay | Apply the event trace to the Rust C352 and MAME from the same voice state and sample ROM. Compare register/voice state and integer samples at the chip output for all four channels at known sample indices. Include long runs, loops, bank crossing and clipping/wrapping boundaries. | Chip decode, stepping, flags, event placement and output differences. Use an independently validated C352 model for reference reads that affect H8 control flow. |
| Full board / host audio | Reproduce a boot and play session with matching set, initial RAM/NVRAM, inputs and time origin. Compare vblank and timer phase, stereo onset, channel routing and duration. For waveform comparison fix host rate, MAME routing and resampling, and align by the first chip event. | Scheduler integration and host playback. Mixed WAV is downstream of MAME's stream resampling, mixer and capture latency, so useful for end-to-end checks and listening. An event trace localizes driver faults more precisely. |

Keep both a live oracle and a small number of reproducible MAME fixtures
generated from local inputs. MAME taps provide an independent check on
the H8 adapter and cover full board timing. An instrumented MAME process
can serve as the initial reference when qualifying the embedded core.
A direct per-tick oracle can then run many deterministic randomized
cases in the regular test suite without starting MAME per case. Preserve
event timing where it changes samples or busy reads. Timestamp MMIO
transactions within a tick for comparison with the full-board model,
even if the first functional tests compare order and values at tick
boundaries.

Coverage should include all accepted IDs at start, plus a sequence
interpreter corpus that reaches each operand mode with valid state.
Replay real parameter and stop mutations, owner cascades, voice stealing,
fade/mute flags, simultaneous starts, resets and command replacement.
Trace reads and writes for all six game variants. Check wraparound in
the timebase, queues and repeat counters. Require first-difference
diagnostics and mutation checks for a wrong operand width, reversed
queue order, and a missing key strobe. Keep local ROMs, captures,
and generated event/audio logs outside git.

### Qualified H8 oracle

`ncv2-h8-oracle` uses the adjacent MIT-licensed `libh8300h` fork for
instruction semantics. It vendors the CPU portion so a normal workspace
test build needs only Cargo and its C compiler. The Rust adapter supplies
the 24-bit map, both RAM regions, C352, timer 0 overflow, and edge-triggered
IRQ5. The C bridge preserves byte lanes and splits long operands into two
16-bit bus beats. The IRQ5 byte-copy probe verified seven separate byte
writes from an odd-length `eepmov.w` descriptor. The previous fork moved
words with the same count. It also read the destination on plain stores,
which would manufacture C352 reads that the probe never saw.

Use `Oracle::new(&rom.mcu, &rom.samples, &shared_ram)` with the initial
64 KiB image. Run through startup with `run_ticks`, then clone the oracle
at a tick boundary to branch a scenario. Write mailbox words and parameters
through `ram_mut()` using big-endian bytes. Call `run_ticks(n)`, read the
result with `ram()`, and drain `take_trace()` for the ordered H8 writes
and C352 reads. Each entry contains tick number, H8 cycle since release,
instruction PC, aligned byte address, value, and lane mask. Use
`run_until`, `set_inputs`, and `pulse_irq5` to replay external IRQ5
edges and input values on the same clock. Both preexisting 68000 test
crates retain their existing behavior. The CI guard checks that none of
the oracle crates enter the shipped dependency graph.

The MAME 0.276 qualifier uses a synthetic 68000 stub in MAME's private
ROM mapping to release the H8 and park the 68000. The probe posts each
main-side write after its pre-scenario RAM snapshot. It then records
raw C352 reads and writes, H8 shared-RAM writes, and TCNT0 reloads. The
Rust test runs its own timer and drives IRQ5 at the known screen timing.
For every bus beat it compares the direction, address, active-lane data,
mask and timer tick in order. It also compares each of the four complete
64 KiB checkpoints.

| World `ncv2` scenario | Timer interrupts in phase | Shared writes | C352 writes | C352 reads | Max absolute timestamp difference (H8 clocks) |
|---|---:|---:|---:|---:|---:|
| Cold boot through idle firmware | 7 | 4,694 | 57 | 8 | 20 |
| IRQ5 input handshake and seven-byte copy to `406800` | 7 | 67 | 7 | 0 | 28 |
| Main writes `5a5a` at `400580`; H8 writes `a5a5`, clears state, then writes `0000` | 4 | 2,050 | 35 | 0 | 22 |
| Start `410a` in slot 0; follow key strobes and busy reads | 10 | 709 | 154 | 36 | 60 |

MAME's TCNT0 reloads were 136,654–136,664 H8 clocks apart. The
oracle counts prescaled cycles and delivers pending IRQs at instruction
boundaries. Its instruction timing accounts for bus beats and decoded
internal cycles. MAME schedules accesses with a prefetch pipeline and
can synchronize at individual bus beats. The clocks above are measured
differences, with a maximum of about 3.7 µs. MAME's tap PC can point
to the next instruction, while the oracle records the issuing PC. The
clock and PC fields are diagnostic in this comparison. The C352 advances
at MAME's integer 85,333 Hz with phase relative to H8 release. Exact
stream phase and PCM output were outside this qualifier. Other timer modes, serial
traffic, ADC IRQs, and board I/O beyond the observed input, idle ADC
and copy paths remain outside the qualification.

Capture and compare from the repository root. The raw logs and RAM images
stay in the temporary directory.

```sh
source .deps/env.sh
sound_probe="$PWD/tools/re/ncv2-sound-probe.lua"
sound_tmp=$(mktemp -d)
(
    cd "$sound_tmp"
    SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy \
        NCV2_SOUND_PROBE_MODE=qualify NCV2_SOUND_PROBE_OUT="$PWD/qualify.tsv" \
        mame ncv2 -rompath "$NCV2_ROM_PATH" \
        -bench 5 -skip_gameinfo -autoboot_delay 0 -autoboot_script "$sound_probe" \
        -nvram_directory "$PWD/nvram" -cfg_directory "$PWD/cfg"
)
NCV2_SOUND_REFERENCE="$sound_tmp/qualify.tsv" \
    cargo test --locked -p ncv2-h8-oracle --test qualification -- --nocapture
```

The same test target exercises the per-tick API with local ROMs and
without MAME. The differential comparison caught all three deliberate
mutations: a wrong word-write lane mask, swapped first bus beats, and
a strobe that was recorded but had no effect on C352 status.

## Native driver design and work packages

Use `ncv2-audio` for the H8-derived **sound logic**. Add sequencer,
voice allocation and timekeeping modules next to the existing C352
and resampler. Keep parameter and command addresses in one board
contract shared with `ncv2-core`. A narrow shared-memory interface can
borrow `Ram::image_mut()` or expose explicit big-endian accesses to its
64 KiB. The driver should receive `RomSet::mcu` for read-only script
and instrument tables and `RomSet::samples` for the chip. Keep
audio-device dependencies in `ncv2-desktop`. Keep the CPU core solely
in the test graph.

The driver owns the timer phase, private firmware-derived state and
C352. The authoritative shared records stay in `Ram`. Advance the driver
to an emulated timestamp with temporary access to shared RAM. At that
boundary it processes reset/mailbox work and drives timed register
events through a chip-bus interface. Use the same interface to record
events during differential tests. Writes by `sound::request`,
`sound::flush`, `sound::stop` and the parameter setter remain the
68000-side interface. A synchronous native reset can explicitly run
the reset operation and resume the waiting 68000 caller at the observed
completion boundary. Define and test that boundary before replacing the
current immediate-ack shortcut. The separate IRQ5 service handles input
and board copies using the existing input exchange for its current
documented subset.

Today `ncv2-audio/src/c352.rs:123–139,224–226` supplies word
register I/O and a four-channel chip tick. The desktop creates a fresh
chip and only advances it in the CPAL callback
(`ncv2-desktop/src/main.rs:101–105`,
`ncv2-desktop/src/audio.rs:14–29`). Move chip progression to the
emulated timeline for deterministic busy reads and key timing.
Emit raw stereo frames from front L/R into a bounded output buffer.
The host callback can drain and resample using the existing resampler.
Audio-disabled/headless runs should still advance the sound model if
game-visible state is enabled. Make save-state boundaries include the
private timers, voice state and PCM phase where needed. Bind the
host buffer lifecycle to session resets without letting underruns alter
emulated time.

1. **Capture and qualify the oracle.** Extend the Lua probe to record
   ordered, timestamped MMIO and pre/post snapshots. Qualify reset,
   timer 0, enough IRQ5 to produce valid input/copy state, and the
   bus adapter against MAME. Reproduce raw writes and RAM changes
   from boot and an isolated mailbox start before translating sound.
2. **Shared state, reset and dispatch.** Establish shared RAM ownership,
   distinguish startup/reset, implement the sequence scheduler,
   mailbox flags, child ownership, parameter access and raw chip queue.
   Compare startup, reset-to-zero, stop/replace and wrapping ticks with
   the oracle. Keep the existing 68000 routine checks passing.
3. **Sequence interpreter and allocation.** Implement the wait/tempo
   model, banked PC, call and loop stacks, then parameter arithmetic
   and conditional forms. Implement lane and physical-voice claims
   and the scheduled event ring. Drive every defined ID with local
   parameters, and test overlaps and replacement at tick boundaries.
4. **Instruments, pitch, envelopes and pan.** Translate descriptors,
   key handling, pitch and gain tables, timed effects and special
   sample paths. Close the remaining differential mismatches and
   compare chip samples under timed replay. Apply the observed word
   or byte widths and exact write order to the existing C352 API.
5. **Frame/desktop integration.** Wire sound advancement into
   system time with a fixed-point or rational clock. Handle the
   relative order of 68000 mailbox writes, IRQ5, timer 0, chip samples,
   pause and reset. Preserve the headless test path. Validate boot,
   shell and all six game variants under replay and confirm stereo
   host playback with the same inputs.

### Step 2 native status

`ncv2-audio::driver::SoundDriver` borrows the assembled `RomSet` and
advances in H8 cycles relative to release. It keeps the timer phase,
wrapping 16-bit music clock, and latched private values. `SharedRam`
borrows `Ram::image_mut()`; mailbox, sequence, lane and physical voice
records are read and written in place. The 68000 sound routines share
the mailbox, parameter and reset offsets with the driver. The driver
owns the C352 through `ChipBus`. `RecordingBus` provides ordered
read/write beats with their lane masks and native timestamps.

Cold release runs sound initialization (`10b6/117c`), the shared
sound reset and the board's initial RAM writes (`43ba`). It copies
diagnostics and reads the sequence table through `RomSet::mcu`.
Mailbox reset (`14dc`) tests the request high byte, drives
`a5a5`, clears the firmware's work areas and all 32 C352 flags, then
writes zero to `400580`. The zero write is the resume boundary for a
waiting main CPU. The requested reset skips the normal tick work and
preserves the raw queue, sequence owner pointers and timer phase.

The ascending scanner (`12b6`) loads three-byte ROM sequence entries
on start and checks signed wrapping due times on later visits. It
handles replacement, both child-start operand forms, owner status
propagation, fade/attenuation and explicit termination without active
lanes. Two firmware details matter for replacement and stop.

- The replacement cascade at `1750` clears each matching slot's
  mailbox active bit and claims, and writes `0100` to its owner.
  Its status clear at `256c` targets the outer scanner's sequence
  record. A child's own active record can survive and follow the
  replacement parent in that same scan.
- An inactive owner reaches `23f6` through a tail jump at `1828`.
  The epilogue discards the scanner return address, skipping the
  rest of the slot and voice pass. The raw queue still drains.
  Opcode `15` enters the same routine with an additional return
  address and resumes the normal slot scan.

The idle voice pass sends a full-word strobe, then the raw queue
drains (`15aa`). A wrap from consumer `ff` to `00` advances to
the next linear entry for the rest of that drain. The driver uses
a nominal 136,656-cycle cadence and places the first dispatch at
168,488 H8 cycles, the first `122a` entry measured in the isolated
World oracle. Cold writes have timestamp zero and timer writes
share the dispatch timestamp for that tick. The C352 advances on
that emulated timeline at 85,333 Hz. Intra-tick bus timing, IRQ5
scheduling, and PCM equivalence remain for the later integration
and replay work.

Run `cargo test --locked -p ncv2-audio --test dispatch` with local
ROMs. It compares all 64 KiB plus ordered, masked C352 beats and
ordered shared writes at each checkpoint, including intermediate
reset and owner writes. Replays cover cold boot through the first
dispatch, idle after the main CPU stops the boot sequence, reset
with dirty work areas and a queued write, stop/replacement with child
owners, child parameter-word and immediate operands, guard points
for lane release and due voice events, register queue wrap, and the
music clock crossing `ffc0 → 0000`. All 677 World ROM table
entries, including aliases, are checked through mailbox start.
The harness stops the oracle at
the matching H8 PC for partial ticks. A wrong chip write mask,
backward raw queue traversal and a missing key strobe each caused a
differential failure when introduced individually.

Natural cold boot reaches sequence 0's `1e` parameter arithmetic
at script address `00abdd` on tick 2. The authentic replacement
case reaches sequence `18c`'s first lane opcode at `01c4ab` on
its next due tick. These replays compare the prefix before the
unsupported handler. The driver reports a boundary before
unimplemented opcodes, wait/tempo work, enabled-lane release at
`2450`, due physical events at `2918`, or active voice updates.
Step 3 continues from these dispatch points with sequence execution,
lane claims and event queues. The frame loop and desktop integration
are scheduled for step 5.

### Step 3 native status

The native interpreter uses shared RAM for the banked PC, wait and due
counters, both repeat stacks, the return stack, parameters, lane records,
claims and event rings. The driver holds the random state and arithmetic
condition bits used at `1db8` and `1f26`. It also holds the sound-control
and gain-helper words referenced by the script bus.

- `1824–1988` processes one due visit per timer interrupt. An ordinary
  wait or yielding event advances the previous deadline. Tempo comes from
  the parameter-word pointer, the rate and tick multiplier, or a rate
  supplied by an inline table or fixed-point ramp. An `ff` table entry
  resets the cursor and sets the count to `fe`.
- `23a0–23f2`, `2580–2702` implement banked calls, returns, jumps and two
  independent loop forms. Repeat `12` jumps while its counter runs, and
  repeat `13` takes its destination when the counter expires. Most PC
  increments wrap the low word, indexed reads can cross a bank boundary,
  and the handlers at `19ce`, `2848` and `286e` advance the full pointer.
- `1db8–2074` implements all ten arithmetic and conditional operations.
  Arithmetic multiply stores the high word and sets carry when the product
  exceeds 16 bits. Conditional operand order follows the firmware's
  comparison of the second encoded operand against the first.
- `1a58–1db6` and `2704–2828` apply per-lane fields, preset records and
  claims. A new lane with the highest priority takes ownership on a tie.
  The release scan keeps the first maximum when restoring a previous
  claimant. `23f6–257c` clears claims, flushes departing voices' pending
  events and performs the observed C352 flag read/modify/write or release
  marker. The compact parameter-word form at `1d3a` decrements a shared
  byte at sequence record minus `021e` and still consumes one index per
  selected lane.
- `2076–237a` updates selected lanes in mask order, then queues events
  for linked lanes. Each entry snapshots its source and level pointers
  and gets the slot's due time plus the lane delay in timer ticks.
  `2918–295e` advances the eight-entry ring using byte cursors. It skips a
  queued event when its successor is strictly overdue and leaves an
  equal-deadline successor pending.
- `2848` installs the script's gain curve and selects its helper.
  `286e` implements parameter copies to and from ROM, shared RAM, C352,
  and the modeled private control, random-state and gain-helper words. An opcode
  boundary identifies a request for unmodeled on-chip state or input
  ports. Undefined opcode or arithmetic selector values likewise stop
  at dispatch.

Step 3 stopped at **event application at H8 `29dc`**. By
then the scheduled-event consumer and next-record pointer have advanced.
The next original operation reads the selected event's source pointer
before decoding the descriptor, note and key/envelope behavior.
Step 3 also stopped an already-active physical voice at `30b0`, the
start of the ongoing voice update.

#### World ROM replay results

Natural boot reaches `29dc` on voice 0 during timer tick 2, starting from
both zeroed and `69`-filled power-on images. Replacing `10a` with `18c`
in the test sequence reaches voice 16 at `29dc` on tick 5. Directed
overlap tests also exercise two claims on the same voice, a losing
third claimant, and restoration of a displaced lane when the winner is
replaced.

The suite starts each of the 677 table entries independently, including
the 235 aliases of ID 0. It uses the 68000's channel table at `1481e` and
an idle, zero-parameter image for each isolated start. Ticks are counted
from the mailbox start, which is tick 1 in this table. Each completed tick
and the prefix of the boundary tick compare all 64 KiB and the ordered
C352 beats and shared-RAM writes against the live H8 oracle.

| Sequence IDs (hex) | Matched through tick | Checkpoint |
|---|---:|---|
| All other IDs in `000–2a4` (664 entries) | 2 | Event application at `29dc` |
| `108`, `153`, `17f` | 2 | Sequence ended |
| `1b4`, `1b5` | 201 | Sequence ended |
| `293` | 6 | Event application at `29dc` |
| `1d6` | 76 | Event application at `29dc` |
| `28c` | 475 | Event application at `29dc` |
| `061` | 721 | Event application at `29dc` |
| `205` | 937 | Event application at `29dc` |
| `204` | 952 | Event application at `29dc` |
| `29d` | 1684 | Event application at `29dc` |
| `2a3` | 2305 | Event application at `29dc` |

The step-3 sweep recorded each ID's slot, matched tick count and
boundary voice. Directed scripts exercise nonzero parameters, bank crossings, tempo modes, claims,
linked and delayed events, ring wrap, and the gain-table install and bus
copies. Game-dependent parameter histories and board input have separate
coverage requirements.

The World sweep and synthetic branch cases executed 1,419 of the 1,421
disassembled H8 instructions in the step-3 routine ranges. The remaining
two instructions at `1d88` and `1d8c` read a common parameter index.
The entry clears the on-chip selector for those instructions, and its
compact path decrements the indexed shared byte described above.

Four individual mutations caused differential failures. The wait test
caught a two-count decrement. The overlap test caught leaving the
displaced lane enabled. The ring test caught consuming an equal-deadline
successor. The arithmetic test caught exchanging the two conditional
destinations. The Arrangement session passed all 3,600 frames with
37.6% of handler calls native.

The ramp test uncovered signed multiplication in the oracle's unsigned
`MULXU.B` and `MULXU.W` helpers. Both helpers now use unsigned
operands. MAME 0.276's instruction definitions confirm these operand
widths and signedness. The corrected oracle also passed the saved MAME
qualification traces.
[MAME 0.276 H8 instruction definitions](https://github.com/mamedev/mame/blob/mame0276/src/devices/cpu/h8/h8.lst#L1382-L1407)

### Step 4 native status

The native voice pass applies the selected ring event at `29dc` and
then performs the same tick's active update at `30b0`. It reads all
instrument and curve data from the local MCU ROM.

- `29dc–2e74` applies note, attenuation and pan events, consumes the
  force-reload bit, and uses the event's captured level pointer.
  Descriptor setup at `3d76–3e22` writes start, end and loop before
  initialization clears flags, then writes bank and the key-on word.
  The skip bit applies the event fields without reinitializing the key.
- `30b0–32f6` tests key-on and busy, reads parameter pitch when enabled,
  steps envelopes, glide and modulation, interpolates the big-endian
  pitch table and combines byte attenuation through the ROM gain curve.
  It writes frequency before front and rear gain words. The strobe at
  `29d4` preserves the high byte left by the final voice path.
- `3c14–3d74` advances the fixed-point level, follows envelope references
  and uses a release countdown to find the next release segment.
  `36be–37d6` advances the pitch envelope and applies its depth.
  `32f8–353a` handles timed pitch modulation and the shared feedback
  register. The odd-address word access at `349c` uses the aligned
  word at `fffe02`.
- `2be4–2db6` and `37e0–3c12` set up and advance static, parameterized,
  and one- and two-axis pan. The two-axis segment setup clears both
  scratch magnitude bytes before the division at `3adc`. The original
  consequently retains a zero first-axis step and selects the second
  axis in this path. On the two-axis selector advance, the timer at
  `3a20` comes from the source pointer's low byte.
- `353c–3640` updates linked wave registers when the C352 signals
  busy and link. The first notification sets loop and start in that
  order. Later notifications test loop history and can change end,
  flags, loop and start. The bit test at `35c4` sees the low byte of
  the dispatch address `353c`, so bit 5 is set.

#### World ROM results

Each isolated start uses the World 68000 slot table and zero parameters.
Tick 1 is the mailbox submission. The replay checks the complete 64 KiB
image, ordered shared writes and ordered C352 reads and writes at every
tick. It ends when the mailboxes, sequence statuses, event cursors and
active voice bytes indicate quiescence, with a hard limit of 8,192 ticks
per ID (about 68.3 seconds). The limit includes the long initial waits
observed in IDs `061`, `29d` and `2a3`.

All 677 IDs matched for 1,801,091 combined ticks. 463 reached
quiescence and 214 reached the cap. The longest quiescent replay
took 1,759 ticks. Add the column header to the base in hex to find
an ID. Entries are decimal matched tick counts through quiescence.
**cap** means 8,192 matches with the ID or a voice still active. The cap
establishes the first 68.3 seconds of those replays.

| ID base | +0 | +1 | +2 | +3 | +4 | +5 | +6 | +7 | +8 | +9 | +a | +b | +c | +d | +e | +f |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `000` | 3 | 1218 | cap | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 |
| `010` | 98 | 513 | cap | 30 | 86 | 181 | cap | 106 | cap | 218 | 51 | 26 | 34 | 513 | 23 | 195 |
| `020` | 219 | 769 | 283 | 995 | 248 | 81 | cap | 121 | 993 | 63 | 18 | 32 | cap | cap | cap | cap |
| `030` | 51 | 17 | 801 | 261 | cap | 164 | 281 | 121 | 121 | 123 | 133 | 131 | 131 | 131 | 131 | 133 |
| `040` | 51 | 87 | 121 | 283 | 121 | 201 | 35 | 99 | cap | 121 | cap | cap | 123 | 103 | 3 | 3 |
| `050` | cap | cap | cap | cap | cap | 387 | 453 | cap | 773 | cap | 562 | cap | 387 | 512 | cap | cap |
| `060` | cap | cap | cap | cap | cap | 385 | 451 | cap | 771 | cap | 561 | cap | 385 | 385 | cap | cap |
| `070` | cap | cap | cap | 878 | cap | 385 | 449 | cap | 771 | cap | 575 | cap | 385 | 510 | cap | cap |
| `080` | 1759 | 877 | 439 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 |
| `090` | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 |
| `0a0` | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 |
| `0b0` | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 |
| `0c0` | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 |
| `0d0` | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 |
| `0e0` | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 |
| `0f0` | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 |
| `100` | 3 | 1218 | cap | 3 | 3 | cap | cap | cap | 2 | 3 | 122 | 58 | 58 | cap | cap | cap |
| `110` | 30 | 30 | 30 | 37 | cap | cap | 91 | cap | 53 | 236 | 209 | 521 | cap | 25 | 3 | 3 |
| `120` | 125 | 3 | 135 | 135 | 135 | 16 | 16 | 16 | 54 | 54 | 54 | 138 | 138 | 138 | 3 | 3 |
| `130` | 54 | 54 | 54 | 57 | 57 | 57 | 90 | 90 | 90 | 3 | 118 | 3 | 56 | 16 | 16 | 16 |
| `140` | 56 | 56 | 56 | 57 | 57 | 57 | 3 | 3 | 103 | 3 | 39 | cap | 142 | 142 | cap | 142 |
| `150` | 173 | 173 | 173 | 2 | 48 | 3 | 76 | 24 | 3 | cap | 3 | 76 | 3 | cap | 3 | cap |
| `160` | 277 | 277 | 277 | 3 | 120 | 3 | 13 | 13 | 13 | 13 | 13 | 13 | 3 | 176 | 176 | 176 |
| `170` | 23 | 23 | 23 | 114 | 114 | 114 | 114 | 114 | 114 | 522 | 3 | 372 | 3 | 3 | 3 | 2 |
| `180` | 656 | 200 | cap | cap | cap | cap | cap | 376 | 3 | cap | cap | 3 | 143 | 3 | cap | 3 |
| `190` | 491 | cap | cap | cap | 3 | cap | 3 | cap | 3 | cap | 3 | 3 | 3 | 3 | 3 | 3 |
| `1a0` | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 |
| `1b0` | 654 | 521 | cap | cap | 201 | 201 | 318 | 241 | cap | cap | cap | cap | 141 | 141 | cap | cap |
| `1c0` | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | 433 | 356 | cap | cap | cap | cap |
| `1d0` | cap | cap | cap | cap | cap | cap | cap | cap | cap | 3 | 3 | 3 | 3 | 3 | 3 | 3 |
| `1e0` | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 |
| `1f0` | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 | 3 |
| `200` | 3 | cap | cap | cap | cap | cap | cap | 3 | 735 | 59 | 245 | 245 | 325 | 291 | cap | 1155 |
| `210` | 122 | 199 | 34 | cap | 47 | 49 | 51 | 50 | 66 | 51 | 47 | 35 | cap | cap | cap | cap |
| `220` | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap |
| `230` | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap |
| `240` | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap |
| `250` | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap | cap |
| `260` | cap | cap | cap | cap | 33 | 61 | 84 | 144 | cap | cap | 44 | 97 | 197 | cap | 66 | cap |
| `270` | cap | 325 | 251 | 74 | cap | 111 | 111 | cap | cap | cap | 31 | 76 | cap | cap | 33 | 33 |
| `280` | 61 | 61 | 57 | 57 | cap | 257 | 257 | 257 | cap | 33 | 61 | cap | cap | cap | cap | cap |
| `290` | cap | cap | cap | 234 | cap | cap | 41 | cap | 59 | cap | cap | cap | 123 | cap | cap | cap |
| `2a0` | 65 | 475 | 35 | cap | 723 | — | — | — | — | — | — | — | — | — | — | — |

The ROM-backed test also runs 600 ticks of overlapping starts,
replacement and stops. Directed events cover force reload, skipped
keys, linked descents, parameter pitch and glide, level redirection,
both pan streams and all 16 modulation waveforms. The World modulation
records use waveform 1. The synthetic random-period test uses an isolated
voice starting with the idle register state.

The catalog and directed tests ran 1,454 of the 1,588 disassembled
instructions in `29dc–3e25`. The startup dispatch installs `2f44` in
the slot that could call the alternate pan helper at `2e76–2f42`.
The startup feedback seed cycles through 32,767 nonzero words, so
`34ae–34b4` requires a different seed to exercise. The link dispatch
keeps bit 5 set at `35c4`, which bypasses `35c8–35e4`. The zero
magnitudes in two-axis pan select the branch to `3ab8` and store axis
1, leaving `3b0a–3b5c` and the axis-0 update at `3b68–3b8a` outside
the executed path. The alternate rate loader `3d5c–3d74` is outside
the installed dispatch and direct-call paths.

Three deliberate mutations were tested and reverted. Reading the
transpose byte for the wave start offset failed at `3ddc`. Using the
same index for both pan curve outputs failed at the front gain write
at `32ea`. Zeroing the strobe's high byte failed at `29d4` during
overlapping starts.

```sh
source .deps/env.sh
NCV2_SOUND_SWEEP=1 cargo test --release -p ncv2-audio \
    --test dispatch every_rom_sequence_matches -- --nocapture
```

Set `NCV2_SOUND_ID` to a hex ID or an inclusive range such as
`180-1a0` for a focused run. Set `NCV2_SOUND_COVERAGE` to a temporary
file to collect executed voice-routine PCs. The oracle elides repeated
foreground serial polls after checking that a complete poll returns to
the same CPU, internal RAM and I/O state without recorded bus beats.
The 64-tick qualification compares timestamps and traces against
full instruction stepping. The MAME H8 qualifier also passed cold
boot, IRQ5 and the byte copy, reset acknowledgment, and mailbox start.

#### Clock and sample replay

The native driver schedules its beats at the beginning of each nominal
tick. For the per-tick functional differential, the oracle executes
the original CPU and timer and gives the chip that same tick timestamp
for MMIO. This controls the sample phase that determines busy and
loop-history reads while preserving every access and its issuing PC.
The default oracle clock still uses individual H8 bus timestamps.
For example, with that clock ID `010` cleared voice 10 on mailbox tick
97 (absolute timer tick 99), one tick earlier than the grouped clock.

An independent sample replay of 600 timer ticks of overlapping starts,
replacement and stops used H8 timestamped beats at 85,333 Hz. Both the
Rust chip and the separately compiled MAME 0.276 C352 device generated
429,390 identical four-channel frames, including the same values on all
timed reads. A separate 4,096-frame replay matched MAME through 64 KiB bank
crossing, linked and reverse loops, shared noise, µ-law and mix wrapping.
Regrouping the World writes at nominal tick times also
matched MAME sample-for-sample on the grouped schedule. Comparing the
two schedules, nonzero output began at sample 3,214 with timed beats
and sample 3,012 with grouped beats. A total of 348,669 frames differed
across the two schedules. The comparison uses an explicit chip sample
index and the MAME device mixer. Whole-board stream phase, host routing
and host resampling remain for frame integration.

To repeat the PCM comparison, use a local MAME 0.276 source tree.

```sh
source .deps/env.sh
sound_tmp=$(mktemp -d)
NCV2_SOUND_REPLAY_DIR="$sound_tmp" cargo test --release -p ncv2-audio \
    --test dispatch timed_chip_replay -- --nocapture
python3 tools/re/c352-replay.py /path/to/mame0276 "$sound_tmp"
```

## Open questions

- Exact timer overflow-to-reload latency, interrupt overlap and the
  sub-tick sample boundaries at which C352 reads and writes take effect.
- Mailbox flags in all reachable callers, what drives the raw C352
  queue outside startup, and the full
  parameter and opcode coverage of long-running music. Command names
  for the full catalog remain unverified.
- Which service/serial and general copy paths are needed for the native
  game and which belong in a later board-services package. The
  definite fixed and strided offsets are inventoried above. Conditional
  bus-addressed paths need further captures and directed tests.
- Whether the Japan region size affects any reachable sample fetch.
  Resolve timestamp and PCM expectations against the MAME 85,333 Hz
  stream and explicitly choose the native clock policy.


### Step 5 frame and desktop integration

The live runners own the native driver in `Machine.sound`; RAM contains only
memory. Copy-on-write snapshots share sound state and immutable ROM images. `SubCpu::advance_time` runs before
VBlank independently of `exchange`, so skipped main passes still advance
timer 0 and C352. Driver calls temporarily borrow the same 64 KiB image used
by the main CPU. The period is accumulated with integer remainders in H8
cycles from the 6.144 MHz pixel clock. R39–R46 use MAME 0.276's
`screen_configure` formula; unprogrammed CRTC falls back to 402 × 261.
The grouped timer policy remains `FIRST_TICK=168488`, `TIMER_PERIOD=136656`.
There is no new H8 CPU in the shipped graph.

`reset_mailbox` posts `5a5a`, lends RAM to the driver until its next timer
dispatch completes, then posts `4000`. That dispatch performs `a5a5`, the
workspace and voice cleanup, and the final zero write at `156e`. When no
board audio is attached, existing main-CPU differential fixtures retain
their scripted acknowledgment. The attached reset test independently runs
the H8 firmware and compares the entire shared image, including dirty
sequence, voice, cursor and claim state.

C352 emits front stereo at MAME's integer 85,333 Hz. Chip output retains at
most 16,384 stereo frames. The host ring holds at most 8,192 frames and targets
about 50 ms through adaptive resampling (see review correction 3). Its callback
uses atomic cursors, primes the target before playback, and never locks or
allocates. Empty input produces silence and cannot alter emulated state. Headless and disabled
playback advance the same model. WAV capture drains each completed video
frame directly, before host resampling, with a streaming PCM RIFF writer.
`--wav FILE` requires `--headless N`; `--no-audio` controls device playback.

Boot diagnostics still have zero emulated duration, and standalone launch
bypasses the collection shell. Live boot releases the H8 before service initialization, runs the service
sound reset and then the normal board sound reset before frame execution.
The frontend adds no reset. RAM-only boot entry points remain available for
the unchanged 68000-only oracle fixtures.
Consequently whole-board power-on sample origins differ from MAME. Main
handlers remain atomic between frame boundaries, except that a synchronous
sound reset can advance time to completion. Timer MMIO stays grouped at
tick entry rather than at individual H8 bus cycles. These placement choices
are functional integration, not a claim of cycle-exact whole-board PCM.


#### Integration verification (World set, 2026-11-24)

The unchanged release boot suite passed all four tests, including its
3,600-frame play/game-over run; the unchanged 3,600-frame session passed.
The added frame-clock replay compares all 64 KiB against the H8 oracle at
each of 180 video boundaries, starts `10a`, checks nonzero PCM and cumulative
sample count, and runs without any device callback. The attached reset
replay compares dirty-state reset completion against the H8. Three separate
mutations were caught and reverted: adding 1,000 pixel clocks per frame,
using 85,332 Hz for the chip, and replacing the driver's reset wait with an
immediate zero acknowledgment.

A fresh-EEPROM hybrid run of 2,200 frames completed with zero recovered
handler mismatches. The script holds Coin 1 on 560–565, Start on 630–635,
820–825 and 1100–1105, and Button 1 on 900–905. It generated 3,097,587
stereo frames (36.299989 seconds), peak magnitude 15,819. Repeated captures,
including temporary dispatch instrumentation, produced identical WAV hashes.
No ROM-derived captures or PCM are checked in.

The same input frame numbers in `ncv2-sound-probe.lua`, with MAME 0.276,
fresh NVRAM, dummy SDL drivers, `-video none -nothrottle -wavwrite`, produced
1,743,360 stereo frames at 48 kHz (36.32 seconds). The probe now records
`start_event` rows with frame, emulated seconds and sound ID. Native temporary
instrumentation recorded the nominal timer dispatch cycle for pending starts.
These origins differ: native launches Arrangement directly; MAME runs the
collection selection and mode-selection scenes first. In particular MAME's
first coin at frame 562 starts `10a`; native's coin starts Arrangement `120`.
It would be misleading to subtract their first nonzero samples as though
they were the same sound.

Matching IDs provide these placements (seconds from each run's own origin):

| Sound | Native dispatch | Native first nonzero PCM | MAME dispatch |
|---|---:|---:|---:|
| Arrangement coin `120` | 9.276935059 | 9.285270646 | 15.998323242 |
| Arrangement start `191` | 10.511376465 | 10.519716874 | 18.327957275 |

Native output starts about one 8.34 ms sequencer interval after each start.
MAME has prior audio under both matched events, so a clean first-nonzero
onset cannot be extracted for either from this full-board mix. As a coarse
check, 1 ms RMS envelopes over 550 ms, aligned by each command's dispatch,
had their best alignment with MAME 1 ms later (cosine similarities 0.857
and 0.909 respectively). This is evidence of comparable event placement,
not PCM equality or proof of an isolated MAME onset. Whole-board WAVs differ:
prior shell audio, H8 bus placement within ticks, stream/mixer latency and
48 kHz host resampling all contribute. The independent timed C352 replay
above remains the sample-exact chip qualification.

To capture the MAME side, use the session probe command above with
`-video none -nothrottle -wavwrite /absolute/path/mame.wav` instead of
`-bench` (bench disables sound). For native use the matching input pulses
with `--headless 2200 --inputs FILE --wav native.wav --eeprom FRESH_FILE`.
Window pacing now uses the same programmed screen period as the emulated
sound clock, rather than the static display-demo refresh constant.

Physical speaker/device playback was not exercised on this headless host.
The CPAL path compiled with warnings denied, and the feature-disabled runner
also compiled. WAV generation and the emulated-time path were exercised.

Final hygiene passed with local ROMs: `cargo test --workspace` (including
the complete 677-ID sweep), `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, and
`cargo build --release --workspace`. The CI normal/build dependency guard
passed for every shipped crate. The release `oracle_frames` and
`oracle_system` targets passed 2 and 18 tests respectively. The final
2,200-frame headless run with `--no-audio` again completed with zero hybrid
recoveries and the same WAV SHA-256:
`00859705c44fd3afbb9f5b080f1d9fad220f2b2ecb4af335a02ec7703530d13f`.

#### Review correction 1: board ownership

`Machine.sound` now owns the driver through a copy-on-write `Arc<BoardSound>`;
`Ram` contains only bytes and derives byte equality. Hybrid's unchanged handler
snapshots increment an Arc count, sharing the driver and PCM allocation. Only
an actual timer, reset or audio drain while a snapshot survives copies sound
state. The snapshot regression checks sharing and separation on advancement.
RAM-only reset entry points retain their immediate acknowledgment for existing
68000 routine comparisons; attached resets explicitly lend both the driver
and RAM through a wait callback, including coin-task chimes.

#### Review correction 2: unsupported scripts

Drivers remain strict by default and return the first boundary, preserving
all differential failure behavior. The frontend selects recovery mode. On an
unsupported opcode it records the script address, opcode, slot and sound ID,
hard-silences the sequence's owned physical voices, discards their pending
events and retires that sequence. Subsequent ticks and reset still run. The
frontend drains diagnostics; each distinct boundary/ID is reported once per
board lifetime. This is host recovery policy, not recovered H8 behavior.
A directed unsupported-script test checks strict failure, recovery, event
retirement, continued ticking, diagnostic deduplication and subsequent reset.

#### Review correction 3: host clock drift

Device playback now uses an atomic stereo ring. The callback never locks or
allocates; producer calls are serialized independently. Startup primes 50 ms
of input, then proportional queue feedback steers the existing interpolator
by at most ±0.5%. Resampling phase remains continuous and board time, mailbox
execution and WAV capture remain independent of the host. Capacity is 8,192
chip frames as a fallback for stalls; normal operation targets 4,480 frames (52.5 ms), leaving room for callback
consumption. A 100 ms queue-fill filter removes most video-burst ripple.
The headless drift test simulates five minutes for each of ±1,000 and ±4,000
ppm, reverses drift halfway, delivers 60 Hz bursts and consumes 5 ms blocks.
It passed with latency bounded to 38–62 ms, zero overflow drops and zero
post-prime underflows.


#### Review correction 4: power-on order

The reset listing establishes this order: `17894` calls `18c6c` (`1797a`
with saved settings or `179ee` after RAM diagnostics). `18c72` writes zero
to `c3ff0a`, `18c7a` writes one to release H8, then `18ca0` polls ready.
The following call is service sound reset `19688` (`1797e`/`179f6`).
Service initialization `17a30` clears RAM from `400600` onward. The normal
continuation `200a` later calls `14664` at `22f2`. Thus there are two main
CPU sound resets during boot, both after H8 release; the old frontend's
additional post-boot reset had no corresponding original call.

`power_on_with_sound` and Arrangement's `boot_with_sound` implement that
order. Existing RAM-only boot functions preserve the exact scope of the
68000-only fixtures. Video time begins after the synchronous reset waits;
boot PCM is discarded and the H8 timer phase is retained. Diagnostic delays
still have zero duration: this corrects ordering, not whole-board timing.

The added dual-CPU boot replay executes the real 68000 reset vector, stops
at release and both sound reset polls, and runs the H8 oracle on that same
shared image. It compares boot RAM below the discarded 68000 stack, VDP
registers and EEPROM, then all 64 KiB for the next twelve sound/video
boundaries. Existing boot, oracle_system and oracle_frames tests retain
their comparisons. The local captures directory has attract/launch captures
but no power-on or first-frame shared-RAM capture; no MAME cold-boot match
is claimed.


Review regression verification: ownership/reset tests and all 18 unchanged
`oracle_system` tests passed. All four unchanged release boot tests passed,
including the 3,600-frame cold session. The separate 3,600-frame release
session passed with 64.4% native calls. The dual-CPU boot/first-boundary replay
and unsupported-script policy test passed. Three mutations were caught and
reverted: leaving the recovered voice active, disabling adaptive rate
correction, and skipping boot release/service sound initialization.
Physical device playback remains untested on this headless machine.

Final review hygiene passed: `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace` (including all 677 sound IDs, `oracle_system`,
`oracle_frames`, boot and session), `cargo build --release --workspace`,
and the unchanged CI normal/build dependency guard. The feature-disabled
Arrangement build also passed. A fresh-EEPROM, 180-frame live Hybrid run
with coin/start input and disabled device playback produced 253,439 stereo
frames at 85,333 Hz, peak magnitude 14,188, with zero recovered handler
mismatches. The final focused recovery test additionally verifies that a
replacement sequence's hardware voice survives a failed weak claimant and
that retrying the same unsupported script produces no duplicate diagnostic.
