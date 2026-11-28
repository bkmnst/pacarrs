# libh8300h CPU core

The source comes from the MIT-licensed
[libh8300h](https://github.com/celerizer/libh8300h) fork in
`reversenamco/native/third_party/libh8300h`. The source `emu.c` before the
changes in this crate had SHA-256
`d91a0b2ebf13886afd41bbe1cd5569ee4644a753d2f6c74b4a89a15a6ae344be`.
See [LICENSE](LICENSE) for copyright and terms.

This copy drops the pedometer peripherals, frontend and in-tree core test
runner. The CPU adapter uses 24-bit addresses, native byte and word
callbacks, and two word beats for long accesses. It skips the destination
read on plain stores, accounts for instruction bus and internal cycles,
and returns a fault for unsupported sleep. Arithmetic that wraps uses
unsigned operations. EEPMOV.W uses a 16-bit count of byte transfers.
The surrounding Rust board model and its MAME probe are developed here.
