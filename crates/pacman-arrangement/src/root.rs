//! The Arrangement's root task: start-up (`0x85628`), the per-frame
//! housekeeping (`0x8536c`), end-of-game (`0x8543e`/`0x8546c`) and credits.
//! Score insertion 0xb1884/0xb1980 and name-entry launcher 0x40534 lie
//! outside 0x84000..0xb0000. Rankings are words at 0x407004/6, name
//! pointers at 0x407008/c, and packed score scratch at 0x40814a..0x408155.

use ncv2_core::system::{Machine, global};

use crate::program::Program;
use crate::task::spawn;
use crate::vdp;

pub mod vars {
    /// Game phase (signed): -3 at start-up, 0..7 attract steps, 396 ends
    /// the game (inferred from the root task's tests).
    pub const PHASE: u32 = 0x40_6ee2;
    /// Frame counter of the Arrangement.
    pub const FRAMES: u32 = 0x40_6e66;
    /// Added to the system random seed every 128 frames.
    pub const SEED_STIR: u32 = 0x40_6eee;
    /// Per player: redraw the credit display this frame (bytes).
    pub const CREDIT_REDRAW: u32 = 0x40_6f7a;
    /// 21-byte colour ring rotated every other frame in phases 0..7, and
    /// the byte forced to 0xff afterwards.
    pub const RING: u32 = 0x40_6ed6;
    pub const RING_MARK: u32 = 0x40_6eda;
    /// Cleared every frame.
    pub const FRAME_FLAGS: u32 = 0x40_8054;
    /// Bit 0/1: player 1/2 can start (enough credits); bit 4 always.
    pub const START_FLAGS: u32 = 0x40_6ef8;
    /// Per player: playing (bytes).
    pub const PLAYING: u32 = 0x40_6eec;
    /// The per-player tasks (`0x900d4`).
    pub const PLAYER_TASKS: [u32; 2] = [0x40_6e70, 0x40_6e74];
    pub const SETTING_INDEX: u32 = 0x40_6ee8;
    pub const SETTING_TABLE: u32 = 0x40_6ede;
    pub const DIFFICULTY: [u32; 4] = [0x40_6ffa, 0x40_6ffc, 0x40_6ffe, 0x40_7000];
    pub const NUMBERS: [u32; 3] = [0x40_814a, 0x40_814e, 0x40_8152];
    pub const UNKNOWN_408052: u32 = 0x40_8052;
    pub const UNKNOWN_406F9E: u32 = 0x40_6f9e;
    pub const UNKNOWN_406EE4: u32 = 0x40_6ee4;
    /// Tasks created at start-up.
    pub const MAIN_TASK: u32 = 0x40_6e6c;
    pub const LAST_TASK: u32 = 0x40_6e68;
    /// Scratch byte of the credit display.
    pub const CREDIT_SCRATCH: u32 = 0x40_8086;
}

use vars::*;

/// The handlers of this module.
pub const HANDLERS: &[crate::Native] = &[
    crate::Native::new(INIT, init),
    crate::Native::new(RUN, run),
    crate::Native::new(0x8546c, end_wait),
    crate::Native::new(0x8543e, end_game),
];

/// Handlers.
pub const INIT: u32 = 0x85628;
pub const RUN: u32 = 0x8536c;
pub const MAIN: u32 = 0x84d98;
pub const PLAYER: u32 = 0x900d4;
pub const ATTRACT: u32 = 0x858b6;
pub const DEMO_TIMER: u32 = 0x87cd0;

/// Task fields of the root task.
const PLAYER_FIELD: u32 = 46;

/// Routine `0x85628`: clear the game's RAM, load settings and spawn the
/// long-lived tasks.
pub fn init(machine: &mut Machine, program: &Program, task: u32) {
    // 0x85648..0x8564c clear the full longwords.
    machine.residue.d[3] = 0;
    machine.residue.d[4] = 0;
    machine.residue.d[5] = 0;
    let ram = &mut machine.ram;
    ram.set_w(PHASE, 0xfffd);
    ram.set_w(global(46), 0);
    for address in 0x40_4d00..0x40_9000 {
        ram.set_b(address, 0);
    }
    high_scores(&mut machine.ram, program);
    let ram = &mut machine.ram;
    let index = ram.w(global(260));
    ram.set_w(
        SETTING_INDEX,
        u16::from(program.b(0x882ee + u32::from(index))) & 7,
    );
    let index = u32::from(ram.w(global(262)));
    ram.set_l(SETTING_TABLE, program.l(0x882f4 + 4 * index));
    let level = if ram.w(global(182)) != 0 {
        1
    } else {
        ram.w(global(258))
    };
    difficulty(ram, program, level);
    for (target, source) in NUMBERS.into_iter().zip([310, 552, 566]) {
        let value = digits(ram, global(source), 7);
        ram.set_l(target, value);
    }
    ram.set_w(UNKNOWN_408052, 0);
    ram.set_w(PHASE, 0xfffd);
    ram.set_w(UNKNOWN_406F9E, 1);
    let Some(main) = spawn(machine, program, task, 2, MAIN, 0x8571c) else {
        return;
    };
    machine.ram.set_l(MAIN_TASK, main);
    if machine.ram.w(global(182)) != 0 {
        let Some(timer) = spawn(machine, program, task, 2, DEMO_TIMER, 0x85766) else {
            return;
        };
        machine.ram.set_w(timer + 74, 1500);
    }
    for (player, name, slot) in [
        (1u8, 0x857bc, PLAYER_TASKS[1]),
        (0, 0x85812, PLAYER_TASKS[0]),
    ] {
        let Some(t) = spawn(machine, program, task, 2, PLAYER, name) else {
            return;
        };
        let ram = &mut machine.ram;
        ram.set_b(t + 46, player);
        ram.set_b(t + 78, 0);
        ram.set_l(t + 72, 0);
        ram.set_w(t + 76, 0);
        ram.set_l(slot, t);
    }
    machine.ram.set_w(PLAYING, 0);
    machine.ram.set_w(UNKNOWN_406EE4, 0);
    let Some(attract) = spawn(machine, program, task, 2, ATTRACT, 0x8585a) else {
        return;
    };
    let checksum = machine.eeprom[..0x400]
        .iter()
        .fold(0u16, |sum, &b| sum.wrapping_add(u16::from(b)));
    let ram = &mut machine.ram;
    ram.set_w(global(1202), ram.w(global(1202)).wrapping_add(checksum));
    ram.set_w(global(44), 0);
    ram.set_l(task + 28, RUN);
    ram.set_l(LAST_TASK, attract);
    let frames = ram.w(global(4)) & 0xfff0;
    ram.set_w(FRAMES, frames);
    ram.set_w(global(4), frames);
    machine.residue.d[1] = u32::from(machine.eeprom[0x3ff]);
    machine.residue.d[7] = 65535;
}

/// Routine `0x851f6`: up to `count + 1` digit bytes (0..9) at `address`
/// as a BCD value; spaces are skipped, anything else ends the number.
fn digits(ram: &ncv2_core::Ram, mut address: u32, count: u16) -> u32 {
    let mut value = 0u32;
    for _ in 0..=count {
        let byte = ram.b(address);
        address += 1;
        if byte < 10 {
            value = (value << 4) | u32::from(byte);
        } else if byte != b' ' {
            break;
        }
    }
    value
}

/// Routine `0x87c8c`: difficulty parameters for `level` (1 when the
/// collection runs its demo mode, inferred).
pub fn difficulty(ram: &mut ncv2_core::Ram, program: &Program, level: u16) {
    let level = if ram.w(global(182)) != 0 { 1 } else { level };
    for (target, table) in DIFFICULTY
        .into_iter()
        .zip([0x88318, 0x88322, 0x8832c, 0x88336])
    {
        ram.set_w(target, program.w(table + 2 * u32::from(level)));
    }
}

/// Signature of valid high-score records ("MOKUSEI!").
const SIGNATURE: u32 = 0xb1684;

/// Routine `0xb168c`: reset invalid high-score records to the program's
/// defaults, then format the three record lines.
pub fn high_scores(ram: &mut ncv2_core::Ram, program: &Program) {
    let signed = |ram: &ncv2_core::Ram, at: u32| {
        (0..8).all(|i| ram.b(global(at) + i) == program.b(SIGNATURE + i))
    };
    if !signed(ram, 302) {
        for (i, &byte) in program.bytes(0xb175e, 22).iter().enumerate() {
            ram.set_b(global(302) + i as u32, byte);
        }
        for offset in [324, 326, 328] {
            ram.set_w(global(offset), 0);
        }
    }
    if !signed(ram, 544) {
        for (i, &byte) in program.bytes(0xb1774, 36).iter().enumerate() {
            ram.set_b(global(544) + i as u32, byte);
        }
    }
    // Lines of 7 + 2 + 3 + 2 + 3 + 1 bytes: source digits with blanks.
    for (target, source) in [(970, 311), (988, 553), (1006, 567)] {
        let mut to = global(target);
        let mut from = global(source);
        for (copy, blanks) in [(7, 2), (3, 2), (3, 1)] {
            for _ in 0..copy {
                ram.set_b(to, ram.b(from));
                to += 1;
                from += 1;
            }
            for _ in 0..blanks {
                ram.set_b(to, b' ');
                to += 1;
            }
        }
    }
}

/// Routine `0x8536c`: per-frame housekeeping.  Returns `true` when the
/// game-over sequence starts (the original then switches handler).
pub fn run(machine: &mut Machine, program: &Program, task: u32) {
    let ram = &mut machine.ram;
    ram.set_w(FRAME_FLAGS, 0);
    let frames = ram.w(FRAMES).wrapping_add(1);
    ram.set_w(FRAMES, frames);
    if frames.wrapping_add(7) & 127 == 0 {
        ram.set_w(
            global(1202),
            ram.w(global(1202)).wrapping_add(ram.w(SEED_STIR)),
        );
    }
    for player in 0..2u8 {
        if machine.ram.b(CREDIT_REDRAW + u32::from(player)) != 0 {
            machine.ram.set_b(task + PLAYER_FIELD, player);
            credit_display(machine, program, task);
        }
    }
    let ram = &mut machine.ram;
    ram.set_w(CREDIT_REDRAW, 0);
    let phase = ram.w(PHASE) as i16;
    machine.residue.d[5] = (machine.residue.d[5] & 0xffff0000) | u32::from(phase as u16);
    if phase >= 0 && frames & 1 != 0 && phase < 8 {
        let ring = ram.l(RING);
        let first: [u8; 3] = std::array::from_fn(|i| ram.b(ring + i as u32));
        machine.residue.d[1] = (machine.residue.d[1] & 0xffffff00) | u32::from(first[1]);
        for i in 0..18 {
            ram.set_b(ring + i, ram.b(ring + 3 + i));
        }
        for (i, byte) in first.into_iter().enumerate() {
            ram.set_b(ring + 18 + i as u32, byte);
        }
        ram.set_b(ram.l(RING_MARK), 0xff);
    }
    if phase == 396 {
        ram.set_l(task + 32, ram.l(task + 28));
        ram.set_l(task + 28, 0x8543e);
        ram.set_w(task + 40, 2);
    }
}

/// Credits (capped at 9) and the price of a start (bytes of the globals
/// set by the coin task).
fn credits_and_price(ram: &ncv2_core::Ram) -> (u8, u8) {
    (ram.b(global(202)), ram.b(global(203)))
}

/// Price of a continue: half, rounded up.
fn half(price: u8) -> u8 {
    (price >> 1).wrapping_add(price & 1)
}

/// Routine `0x94fc6`: which players can start, and (every 16 frames) the
/// credit line of player `task+46`.
pub fn credit_display(machine: &mut Machine, program: &Program, task: u32) {
    let ram = &mut machine.ram;
    let (credits, price) = credits_and_price(ram);
    machine.residue.d[1] = (machine.residue.d[1] & 0xffffff00) | u32::from(price);
    let mut flags: u16 = 16;
    for player in 0..2u32 {
        let playing = ram.b(PLAYING + player) != 0
            || ram.w(ram.l(PLAYER_TASKS[player as usize]) + 76) as i16 > 0;
        let needed = if playing && ram.w(global(228)) != 0 {
            machine.residue.d[4] = (machine.residue.d[4] & 0xffffff00) | u32::from(half(price));
            machine.residue.d[5] =
                (machine.residue.d[5] & 0xffffff00) | if price & 1 != 0 { 255 } else { 0 };
            // `lsr #1` then subtract the (0/-1) odd flag: rounds up.
            (price >> 1).wrapping_sub(if price & 1 != 0 { 0xff } else { 0 })
        } else {
            price
        };
        if credits >= needed {
            flags |= 1 << player;
        }
    }
    if flags == 19 {
        flags |= 8;
    }
    if ram.w(global(206)) != 0 {
        flags |= 15;
    }
    // MOVEQ #16 at 0x94fd0 and subsequent bit updates replace all of D3.
    machine.residue.d[3] = u32::from(flags);
    ram.set_w(START_FLAGS, flags);
    if (ram.w(PHASE) as i16) < 0 {
        return;
    }
    let frames = ram.w(FRAMES) & 127;
    if frames & 15 != 0 {
        return;
    }
    let player = ram.b(task + PLAYER_FIELD);
    let column: u8 = if player == 0 { 150 } else { 130 };
    let line = |machine: &mut Machine, x: u8, text: u32| {
        vdp::set(machine, 1, x);
        vdp::set(machine, 0, column);
        vdp::text(machine, program, text);
    };
    match frames >> 4 {
        3 | 7 => {
            line(machine, 2, 0x952d8);
            line(machine, 3, 0x952d8);
        }
        0..=2 => {
            let ram = &machine.ram;
            let (credits, mut price) = credits_and_price(ram);
            let continuing = ram.w(global(222) + 2 * u32::from(player)) != 0;
            if continuing && ram.w(global(228)) != 0 {
                price = half(price);
            }
            if ram.w(global(206)) == 0 && (credits as i8) < (price as i8) {
                line(machine, 2, 0x952e1);
                line(machine, 3, 0x952ea);
            } else {
                line(machine, 2, 0x95320);
                line(machine, 3, if player == 0 { 0x95329 } else { 0x95332 });
            }
        }
        _ => {
            let service = machine.ram.w(global(206));
            if service != 0 {
                line(machine, 2, 0x95305);
                line(machine, 3, 0x952d8);
                let shown = if (service as i16) > 9 { 9 } else { service };
                vdp::set(machine, 1, 3);
                vdp::set(machine, 0, column);
                let r0 = machine.vdp.read(vdp::PORT_DATA).wrapping_add(3);
                machine.vdp.write(vdp::PORT_DATA, r0);
                machine
                    .vdp
                    .write(vdp::PORT_NAME, (shown as u8).wrapping_add(0xc0));
                return;
            }
            let (credits, price) = credits_and_price(&machine.ram);
            if price == 0xff {
                line(machine, 2, 0x9530e);
                line(machine, 3, 0x95317);
                return;
            }
            line(machine, 3, 0x952d8);
            line(machine, 2, if credits >= 2 { 0x952fc } else { 0x952f3 });
            machine.ram.set_b(CREDIT_SCRATCH, price);
            let ram = &machine.ram;
            let continuing = ram.w(global(222) + 2 * u32::from(player)) != 0;
            let mut shown_price = price;
            if continuing && ram.w(global(228)) != 0 {
                shown_price = half(price);
            }
            if shown_price == 1 && machine.ram.b(CREDIT_SCRATCH) == shown_price {
                vdp::set(machine, 1, 3);
                vdp::set(machine, 0, column.wrapping_add(3));
            } else {
                vdp::set(machine, 1, 3);
                vdp::set(machine, 0, column.wrapping_add(2));
                machine
                    .vdp
                    .write(vdp::PORT_NAME, shown_price.wrapping_add(0xc0));
                machine.vdp.write(vdp::PORT_NAME, 0xe8);
            }
            machine
                .vdp
                .write(vdp::PORT_NAME, credits.wrapping_add(0xc0));
        }
    }
}

/// Routine 0x8543e: remove game children, rank scores and start name entry.
pub fn end_game(m: &mut Machine, p: &Program, t: u32) {
    let left = m.ram.w(t + 40).wrapping_sub(1);
    m.ram.set_w(t + 40, left);
    if left != 0 {
        return;
    }
    m.ram.set_l(t + 28, m.ram.l(t + 32));
    if ncv2_core::system::tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).is_err() {
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x34a2 });
        return;
    }
    rank_scores(m);
    m.ram.set_w(t + 120, m.ram.w(t + 16));
    name_entry(m, t);
    m.ram.set_l(t + 28, 0x8546c);
    end_wait(m, p, t);
}
/// Routine 0x8546c: wait for name entry, refresh scores and remove the root.
pub fn end_wait(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(t + 16) != m.ram.w(t + 120) {
        return;
    }
    high_scores(&mut m.ram, p);
    m.residue.d[3] &= 0xffff0000; // 0xb16da/0xb16dc: final line index is zero.
    m.residue.d[7] = 65535;
    ncv2_core::system::credits::reset_machine_sound(m);
    if ncv2_core::system::tasks::kill(&mut m.ram, t).is_err() {
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x344c });
    }
}
/// Routine 0x40534, outside 0x84000..0xb0000: optional name-entry task.
/// Allocation failure is silently ignored by the original.
pub fn name_entry(m: &mut Machine, t: u32) {
    if m.ram.w(0x407004).wrapping_add(m.ram.w(0x407006)) != 0
        && let Some(child) = ncv2_core::system::tasks::spawn(&mut m.ram, t, 2)
    {
        m.ram.set_l(child + 28, 0x4055c);
    }
}
/// Routine 0xb1884, outside 0x84000..0xb0000: insert both players' scores.
pub fn rank_scores(m: &mut Machine) {
    for player in 0..2 {
        for (dest, source) in NUMBERS.into_iter().zip([310, 552, 566]) {
            m.ram.set_l(dest, digits(&m.ram, global(source), 7));
        }
        let score = m.ram.l(0x406efe + player * 6);
        let stage = m.ram.w(0x406f02 + player * 6);
        let (rank, address) = insert_score(&mut m.ram, score, stage);
        m.ram.set_w(0x407004 + player * 2, rank);
        m.ram.set_l(0x407008 + player * 4, address);
        m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(stage);
        m.residue.d[6] = u32::from(rank);
    }
    m.residue.d[7] = 7;
    let rank = m.ram.w(0x407006);
    if m.ram.l(0x406f04) >= m.ram.l(0x406efe)
        && rank as i16 <= m.ram.w(0x407004) as i16
        && rank != 0
    {
        let displaced = m.ram.w(0x407004).wrapping_add(1);
        if displaced as i16 > 3 {
            m.ram.set_l(0x407008, 0);
            m.ram.set_w(0x407004, 0);
        } else {
            m.ram.set_w(0x407004, displaced);
            let delta = match displaced {
                2 => 242,
                3 => 14,
                _ => 0,
            };
            m.ram.set_l(0x407008, m.ram.l(0x407008).wrapping_add(delta));
        }
    }
}
/// Routine 0xb1980 with formatter 0x85222: signed score ordering and record shift.
fn insert_score(ram: &mut ncv2_core::Ram, score: u32, stage: u16) -> (u16, u32) {
    let Some(index) = NUMBERS
        .into_iter()
        .position(|a| score as i32 > ram.l(a) as i32)
    else {
        return (0, 0);
    };
    let records = [global(310), global(552), global(566)];
    for i in (index + 1..3).rev() {
        for byte in 0..14 {
            ram.set_b(records[i] + byte, ram.b(records[i - 1] + byte));
        }
    }
    let counter = global(324 + index as u32 * 2);
    ram.set_w(counter, ram.w(counter).wrapping_add(1));
    let dest = records[index];
    let value = if score >= 0x10000000 {
        0x09999999
    } else {
        score
    };
    let mut seen = false;
    for i in 0..8 {
        let raw = ((value >> (28 - i * 4)) & 15) as u8;
        let digit = if raw > 9 { 0 } else { raw };
        seen |= digit != 0;
        ram.set_b(dest + i, if seen { digit } else { 32 });
    }
    for i in 8..11 {
        ram.set_b(dest + i, 33);
    }
    let suffix = if stage as i16 <= 2 {
        [0, 59, stage as u8]
    } else if stage == 23 {
        [34, 47, 51]
    } else if stage as i16 > 23 {
        [33, 44, 44]
    } else {
        let n = stage + 1;
        [(n / 4) as u8, 59, (n % 4 + 1) as u8]
    };
    for (i, byte) in suffix.into_iter().enumerate() {
        ram.set_b(dest + 11 + i as u32, byte);
    }
    ((index + 1) as u16, dest + 8)
}
