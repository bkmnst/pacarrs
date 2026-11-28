# Third-party notices

## MAME

Parts of this project are transcriptions of hardware behaviour from MAME
(https://www.mamedev.org/), version 0.276:

- `crates/ncv2-graphics/src/{pattern,render,ygv608}.rs`: from
  `src/mame/namco/ygv608.cpp` (copyright holders: Mark McDougall,
  Angelo Salese).
- `crates/ncv2-audio/src/c352.rs`: from `src/devices/sound/c352.cpp`
  (copyright holders: R. Belmont, superctr).
- `crates/ncv2-rom/src/spec.rs` and `crates/ncv2-input/src/lib.rs`: ROM
  definitions and input-port assignments from `src/mame/namco/namcond1.cpp`
  (copyright holders: Mark McDougall, R. Belmont).

These files are licensed under the BSD-3-Clause license:

> Redistribution and use in source and binary forms, with or without
> modification, are permitted provided that the following conditions are met:
>
> 1. Redistributions of source code must retain the above copyright notice,
>    this list of conditions and the following disclaimer.
> 2. Redistributions in binary form must reproduce the above copyright
>    notice, this list of conditions and the following disclaimer in the
>    documentation and/or other materials provided with the distribution.
> 3. Neither the name of the copyright holder nor the names of its
>    contributors may be used to endorse or promote products derived from
>    this software without specific prior written permission.
>
> THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
> AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
> IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
> ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE
> LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
> CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
> SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
> INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
> CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
> ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
> POSSIBILITY OF SUCH DAMAGE.

`tools/mame/capture.lua` uses MAME's Lua scripting interface. It runs
inside MAME during development and is not part of the game.

## m68k (test-only)

`crates/ncv2-oracle` depends on the `m68k` crate (MIT license,
https://github.com/benletchford/m68k-rs) to run original 68000 routines in
differential tests. It is a development dependency only and is not part of
any distributed binary.

## libh8300h (test-only)

`crates/ncv2-h8-oracle` vendors the CPU portion of Keith Bourdon's
[libh8300h](https://github.com/celerizer/libh8300h), from the ND-1 fork in
the adjacent `reversenamco` checkout. Its MIT license and copyright
notice are in
[`vendor/libh8300h/LICENSE`](crates/ncv2-h8-oracle/vendor/libh8300h/LICENSE).
The adapter builds the C core with Cargo's `cc` crate. The CI dependency
guard keeps the oracle out of distributed binaries. Local modification:
`MULXU.B`/`MULXU.W` in `emu.c` multiply as unsigned (commit `bf1547c`).
