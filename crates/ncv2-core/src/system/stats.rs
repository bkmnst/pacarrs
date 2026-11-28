//! Play statistics (routines `0x19934`, `0x19ad0`, `0x19be4`, `0x19cae`,
//! `0x198f0`, `0x19906`).  These feed the collection's bookkeeping screens and are
//! saved to EEPROM; no game logic reads them, but they live in the shared
//! RAM image and are kept exact.
//!
//! Games post events into a word queue at [`QUEUE`] (reset every frame by
//! `0x14c1e`); the VBlank interrupt applies them and then advances the
//! frame counters selected by the bits of [`ACTIVE`].

use super::{Machine, eeprom, global};

use crate::ram::Ram;
pub use eeprom::write_byte as write_eeprom;

/// Event queue: `code, args...`, terminated by code 0.
pub const QUEUE: u32 = 0x40_07b0;
/// Write pointer into [`QUEUE`].
pub const QUEUE_POINTER: u32 = global(1224);
/// Bit mask of the frame counters to advance (bit 31: not playing).
pub const ACTIVE: u32 = 0x40_079c;
/// Per-player mode: 0 none, 1 or 2 (see [`apply_players`]).
pub const PLAYER_MODES: u32 = 0x40_07a0;
/// Game index of the last player-mode event.
pub const GAME: u32 = 0x40_07a4;
/// 1 when both players are in mode 1 (resp. mode 2): added to the
/// increments of the corresponding counters.
pub const BOTH_MODE_1: u32 = 0x40_07a6;
pub const BOTH_MODE_2: u32 = 0x40_07a8;
/// Twenty long frame counters (bit `i` of [`ACTIVE`] advances counter `i`).
pub const COUNTERS: u32 = 0x40_0698;
pub const IDLE_FRAMES: u32 = 0x40_0798;
pub const PLAY_FRAMES: u32 = 0x40_0794;
pub const BIT30_FRAMES: u32 = 0x40_06e8;
/// Word tallies capped at 999.
pub const TALLIES_A: u32 = 0x40_06ec;
pub const TALLIES_B: u32 = 0x40_0708;
/// Frame counters saturate at 100 hours (60 Hz).
pub const CAP: u32 = 21_599_999;
/// EEPROM byte offset of the saved statistics (`0xa00194`, even bytes).
pub const EEPROM_STATS: usize = 0x194 / 2;
/// Number of statistics words saved.
pub const SAVED_WORDS: u32 = 126;

/// `0x17844`: [`ACTIVE`] values for event 1.
const MODES: [u32; 8] = [
    0x8000_0001,
    0xc000_0002,
    0x8000_0040,
    0xc000_0080,
    0x8000_1000,
    0xc000_2000,
    0x8004_0000,
    0xc008_0000,
];

/// `0x17864`: counter bits per (game, both-players, mode).
const PLAYER_BITS: [u32; 12] = [
    0x8000_0004,
    0x8000_0008,
    0x8000_0010,
    0x8000_0020,
    0x8000_0100,
    0x8000_0200,
    0x8000_0400,
    0x8000_0800,
    0x8000_4000,
    0x8000_8000,
    0x8001_0000,
    0x8002_0000,
];

fn advance(ram: &mut Ram, address: u32, amount: u32) {
    let value = ram.l(address).wrapping_add(amount);
    ram.set_l(address, if value < CAP { value } else { CAP });
}

/// Routine `0x14c1e`: empty the event queue.
pub fn reset_queue(ram: &mut Ram) {
    ram.set_w(QUEUE, 0);
    ram.set_l(QUEUE_POINTER, QUEUE);
}

/// Routine `0x198f0`: clear both session timers and the active counter mask.
pub fn reset_timers(ram: &mut Ram) {
    for address in [PLAY_FRAMES, IDLE_FRAMES, ACTIVE] {
        ram.set_l(address, 0);
    }
}

/// Routine `0x19906`: clear the current player/mode state and terminate the
/// event queue without moving its write pointer.
pub fn reset_modes(ram: &mut Ram) {
    for address in [
        PLAYER_MODES,
        PLAYER_MODES + 2,
        GAME,
        BOTH_MODE_1,
        BOTH_MODE_2,
        QUEUE,
    ] {
        ram.set_w(address, 0);
    }
    ram.set_l(ACTIVE, 0);
}

/// Routine `0x19934`: apply queued events, then advance the counters.
pub fn vblank(machine: &mut Machine) {
    apply_events(machine);
    let ram = &mut machine.ram;
    let active = ram.l(ACTIVE);
    if active & 1 << 31 == 0 {
        advance(ram, IDLE_FRAMES, 1);
    } else {
        advance(ram, PLAY_FRAMES, 1);
    }
    if active & 1 << 30 != 0 {
        advance(ram, BIT30_FRAMES, 1);
    }
    for bit in 0..20 {
        if active & 1 << bit == 0 {
            continue;
        }
        let amount = match bit % 6 {
            1 => 2,
            3 => 1 + u32::from(ram.w(BOTH_MODE_1)),
            5 => 1 + u32::from(ram.w(BOTH_MODE_2)),
            _ => 1,
        };
        advance(ram, COUNTERS + 4 * bit, amount);
    }
}

/// Routine `0x19ad0`.
///
/// # Panics
/// On an event code above 8 (the original would jump through garbage).
fn apply_events(machine: &mut Machine) {
    let mut at = QUEUE;
    loop {
        let ram = &mut machine.ram;
        let mut next = || {
            let value = ram.w(at);
            at += 2;
            value
        };
        match next() {
            0 => {
                machine.ram.set_w(QUEUE, 0);
                return;
            }
            1 => {
                let mode = next();
                machine.ram.set_l(ACTIVE, MODES[usize::from(mode)]);
            }
            2 => machine.ram.set_l(ACTIVE, 0),
            code @ 3..=5 => {
                let value = next();
                let ram = &mut machine.ram;
                ram.set_w(GAME, value >> 1);
                let mode = [1, 2, 0][usize::from(code - 3)];
                ram.set_w(PLAYER_MODES + 2 * u32::from(value & 1), mode);
                apply_players(ram);
            }
            6 => {
                let index = next();
                let amount = next();
                tally(&mut machine.ram, TALLIES_B + 2 * u32::from(index), amount);
            }
            7 => {
                let index = next();
                let amount = next().wrapping_add(1);
                tally(&mut machine.ram, TALLIES_A + 2 * u32::from(index), amount);
            }
            8 => save(machine),
            code => panic!("statistics event {code} at {:#x}", at - 2),
        }
    }
}

fn tally(ram: &mut Ram, address: u32, amount: u16) {
    let value = ram.w(address).wrapping_add(amount);
    ram.set_w(address, if value < 999 { value } else { 999 });
}

/// Routine `0x19be4`: recompute [`ACTIVE`] from the two players' modes.
fn apply_players(ram: &mut Ram) {
    let [p1, p2] = [ram.w(PLAYER_MODES), ram.w(PLAYER_MODES + 2)];
    ram.set_w(BOTH_MODE_1, u16::from(p1 == 1 && p2 == 1));
    ram.set_w(BOTH_MODE_2, u16::from(p1 == 2 && p2 == 2));
    let mut active = 0x8000_0000u32;
    let both = p1 != 0 && p2 != 0;
    if both {
        active |= 0xc000_0000;
    }
    if p1.wrapping_add(p2) == 0 {
        ram.set_l(ACTIVE, 0);
        return;
    }
    let base = (ram.w(GAME) << 4).wrapping_add(u16::from(both) << 2);
    for mode in [p1, p2] {
        if let Some(m) = mode.checked_sub(1) {
            let index = (m << 3).wrapping_add(base);
            active |= PLAYER_BITS[usize::from(index / 4)];
        }
    }
    ram.set_l(ACTIVE, active);
}

/// Routine `0x19cae`: save [`SAVED_WORDS`] statistics words to EEPROM.
pub(super) fn save(machine: &mut Machine) {
    for i in 0..SAVED_WORDS {
        let value = machine.ram.w(COUNTERS + 2 * i);
        eeprom::write_word(machine, EEPROM_STATS + 2 * i as usize, value);
    }
}

/// Routine `0x19cd2`: restore the saved statistics words.
pub(super) fn restore(machine: &mut Machine) {
    for i in 0..SAVED_WORDS {
        let word = eeprom::read_word(&machine.eeprom, EEPROM_STATS + 2 * i as usize);
        machine.ram.set_w(COUNTERS + 2 * i, word);
    }
}
/// Routine 0x14d58: enqueue a per-game/player bookkeeping counter.
/// The ROM maps the collection game ID before composing the event index.
pub fn record_counter(
    machine: &mut Machine,
    program: &[u8],
    game: u16,
    player: u16,
    counter: u16,
    amount: u16,
) {
    let game = u16::from(program[0x14dde + usize::from(game.min(3))]);
    let index = (game * 2 + player.min(1)) * 10 + counter.min(9);
    let at = machine.ram.l(QUEUE_POINTER);
    machine.ram.set_w(at, 6);
    machine.ram.set_w(at + 2, index);
    machine.ram.set_w(at + 4, amount);
    machine.ram.set_w(at + 6, 0);
    machine.ram.set_l(QUEUE_POINTER, at + 6);
}
/// Routine 0x14d22: enqueue the end of a game/player session.
pub fn record_end(machine: &mut Machine, program: &[u8], game: u16, player: u16) {
    let game = u16::from(program[0x14dde + usize::from(game.min(2))]);
    let at = machine.ram.l(QUEUE_POINTER);
    machine.ram.set_w(at, 5);
    machine.ram.set_w(at + 2, game * 2 + player.min(1));
    machine.ram.set_w(at + 4, 0);
    machine.ram.set_l(QUEUE_POINTER, at + 4);
}
