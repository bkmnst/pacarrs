//! Player movement, collision and item collection (inferred), entry 0x90b4e.
//! Positions are 16.16 fixed point. Collision and item maps use signed word
//! offsets into 0x407012 and 0x4074d2; +70 selects the speed table row.
//! Inherited D1 bit 31 reaches the palette copy, and D7 bits 16–31 reach
//! the transition scratch spill at 0x9159e. The residue tracks those bits.
use crate::{Native, player_effects, program::Program, task, transformation, vdp};
use ncv2_core::system::{Machine, Residue};
mod collision;
mod items;
pub mod transitions;
/// Fixed point coordinates.
const Y: u32 = 32;
const X: u32 = 36;
/// Signed movement vectors.
const DY: u32 = 60;
const DX: u32 = 62;
/// Movement mode; also indexes the sprite dispatch table.
const MODE: u32 = 56;
/// Signed speed word.
const SPEED: u32 = 58;
/// Current and requested direction bytes.
const DIRECTION: u32 = 64;
const REQUEST: u32 = 65;
/// Speed table row / map level (inferred).
const LEVEL: u32 = 70;
/// Boost countdown (inferred).
const BOOST: u32 = 89;
/// Palette pulse countdown.
const PULSE: u32 = 96;
/// Tile maps and per-level speed table.
const MAP: u32 = 0x407012;
const ITEMS: u32 = 0x4074d2;
const SPEEDS: u32 = 0x406f4a;
/// Scratch snapshots shared by the movement phases.
const OLD_Y: u32 = 0x40802a;
const OLD_X: u32 = 0x40802c;
const STEP_Y: u32 = 0x40802e;
const STEP_X: u32 = 0x408030;
const OLD_DY: u32 = 0x408032;
const OLD_DX: u32 = 0x408034;
const EDGE_Y: u32 = 0x408036;
const EDGE_X: u32 = 0x408038;
const NEXT_Y: u32 = 0x40803a;
const NEXT_X: u32 = 0x40803e;
const COLUMN: u32 = 0x408042;
const ROW: u32 = 0x408044;
const HIT: u32 = 0x40808a;

/// Parent task pointer.
const PARENT: u32 = 12;
/// Next scheduler handler.
const HANDLER: u32 = 28;
/// Fractional Y word.
const Y_FRACTION: u32 = 34;
/// Fractional X word.
const X_FRACTION: u32 = 38;
/// Sprite Y offset.
const Y_OFFSET: u32 = 40;
/// Sprite X offset.
const X_OFFSET: u32 = 42;
/// Sprite attributes word.
const ATTRIBUTES: u32 = 44;
/// Sprite code word.
const CODE: u32 = 46;
/// Sprite code low byte.
const CODE_BYTE: u32 = 47;
/// Sprite priority low byte.
const PRIORITY_BYTE: u32 = 49;
/// Sprite colour word.
const COLOUR: u32 = 50;
/// Visibility word.
const VISIBLE: u32 = 52;
/// Player selector byte.
const PLAYER: u32 = 54;
/// Active player byte (inferred).
const ACTIVE: u32 = 55;
/// Target Y for a level transition (inferred).
const TARGET_Y: u32 = 66;
/// Target X for a level transition (inferred).
const TARGET_X: u32 = 68;
/// Animation index word.
const ANIMATION: u32 = 74;
/// Animation limit word.
const ANIMATION_LIMIT: u32 = 76;
/// Animation countdown byte.
const ANIMATION_DELAY: u32 = 78;
/// Particle countdown byte (inferred).
const PARTICLE_DELAY: u32 = 79;
/// Pending Y limit; 1024 means absent.
const LIMIT_Y: u32 = 80;
/// Pending X limit; 1024 means absent.
const LIMIT_X: u32 = 82;
/// Munch sound phase and countdown (inferred).
const MUNCH_LATCH: u32 = 85;
/// Current item-map tile offset.
const ITEM_TILE: u32 = 86;
/// Countdown suppressing direction input bits 2 and 3.
const INPUT_DELAY: u32 = 88;
/// Active effect selector word.
const EFFECT: u32 = 92;
/// Saved sprite code for disappearance.
const SAVED_CODE: u32 = 100;
/// Y at the start of a level transition.
const START_Y: u32 = 102;
/// X at the start of a level transition.
const START_X: u32 = 104;
/// Saved Y sprite offset.
const SAVED_Y_OFFSET: u32 = 106;
/// Saved X sprite offset.
const SAVED_X_OFFSET: u32 = 108;
/// Saved movement mode.
const SAVED_MODE: u32 = 110;
/// Other player item-tile snapshot (inferred).
const OTHER_TILE: u32 = 116;
/// Transition-specific target or animation value.
const TRANSITION_LOCAL: u32 = 120;
/// Disappearance countdown word.
const DISAPPEAR_DELAY: u32 = 122;

/// RAM address 0x400000; purpose unknown.
const UNKNOWN_400000: u32 = 0x400000;
/// Player input bytes, two bytes apart.
const INPUT: u32 = 0x400824;
/// Palette groups awaiting upload.
const PALETTE_DIRTY: u32 = 0x400848;
/// RAM address 0x400884; purpose unknown.
const UNKNOWN_400884: u32 = 0x400884;
/// Nonzero suppresses score changes (inferred).
const DEMO: u32 = 0x4008b6;
/// Bits suppressing effects sounds.
const SOUND_FLAGS: u32 = 0x4008c3;
/// Requested palette levels.
const PALETTE_TARGET: u32 = 0x406b00;
/// Current palette levels.
const PALETTE_CURRENT: u32 = 0x406b10;
/// ROM or RAM pointer to the round configuration.
const CONFIG: u32 = 0x406b62;
/// Global frame counter.
const FRAMES: u32 = 0x406e66;
/// RAM address 0x406e70; purpose unknown.
const UNKNOWN_406E70: u32 = 0x406e70;
/// RAM address 0x406e74; purpose unknown.
const UNKNOWN_406E74: u32 = 0x406e74;
/// Pointers to player objects.
const PLAYERS: u32 = 0x406e78;
/// Pointers to alternate player objects (inferred).
const OTHER_PLAYERS: u32 = 0x406e80;
/// Head of the ghost chain (inferred).
const GHOSTS: u32 = 0x406e88;
/// RAM address 0x406ea0; purpose unknown.
const UNKNOWN_406EA0: u32 = 0x406ea0;
/// Pointer to item speed factors.
const ITEM_FACTORS: u32 = 0x406eb0;
/// RAM address 0x406ec2; purpose unknown.
const UNKNOWN_406EC2: u32 = 0x406ec2;
/// Current game phase.
const PHASE: u32 = 0x406ee2;
/// RAM address 0x406ee4; purpose unknown.
const UNKNOWN_406EE4: u32 = 0x406ee4;
/// Player mode word; 257 selects per-player sounds.
const PLAYER_MODE: u32 = 0x406eec;
/// RAM address 0x406ef6; purpose unknown.
const UNKNOWN_406EF6: u32 = 0x406ef6;
/// RAM address 0x406efc; purpose unknown.
const UNKNOWN_406EFC: u32 = 0x406efc;
/// RAM address 0x406f44; purpose unknown.
const UNKNOWN_406F44: u32 = 0x406f44;
/// Speed adjustment per step (inferred).
const ACCELERATION: u32 = 0x406f52;
/// Normal speed cap.
const SPEED_CAP: u32 = 0x406f54;
/// Power state countdown (inferred).
const POWER_TIME: u32 = 0x406f90;
/// RAM address 0x406f92; purpose unknown.
const UNKNOWN_406F92: u32 = 0x406f92;
/// RAM address 0x406f94; purpose unknown.
const UNKNOWN_406F94: u32 = 0x406f94;
/// RAM address 0x406fc8; purpose unknown.
const UNKNOWN_406FC8: u32 = 0x406fc8;
/// RAM address 0x406fe0; purpose unknown.
const UNKNOWN_406FE0: u32 = 0x406fe0;
/// Remaining items word (inferred).
const ITEM_COUNT: u32 = 0x407a48;
/// Six-byte item records: type word and VDP position.
const ITEM_RECORDS: u32 = 0x407a4c;
/// RAM address 0x408048; purpose unknown.
const UNKNOWN_408048: u32 = 0x408048;
/// RAM address 0x408049; purpose unknown.
const UNKNOWN_408049: u32 = 0x408049;
/// RAM address 0x408082; purpose unknown.
const UNKNOWN_408082: u32 = 0x408082;
/// RAM address 0x408086; purpose unknown.
const UNKNOWN_408086: u32 = 0x408086;
/// RAM address 0x40808e; purpose unknown.
const UNKNOWN_40808E: u32 = 0x40808e;
/// RAM address 0x408092; purpose unknown.
const UNKNOWN_408092: u32 = 0x408092;
/// RAM address 0x40809e; purpose unknown.
const UNKNOWN_40809E: u32 = 0x40809e;
/// RAM address 0x4080b6; purpose unknown.
const UNKNOWN_4080B6: u32 = 0x4080b6;

pub const HANDLERS: &[Native] = &[
    Native {
        inherited: Residue {
            d: [0, 0x80000000, 0, 0, 0, 0, 0, 0xffff0000],
            ..Residue::NONE
        },
        ..Native::new(0x91b90, transitions::slope_falling)
    },
    Native {
        inherited: Residue {
            d: [0, 0x80000000, 0, 0, 0, 0, 0, 0],
            ..Residue::NONE
        },
        ..Native::new(0x91cec, transitions::slope_horizontal)
    },
    Native {
        inherited: Residue {
            d: [0, 0x80000000, 0, 0, 0, 0, 0, 0],
            ..Residue::NONE
        },
        ..Native::new(0x91e88, transitions::slope_down)
    },
    Native {
        inherited: Residue {
            d: [0, 0x80000000, 0, 0, 0, 0, 0, 0],
            ..Residue::NONE
        },
        ..Native::new(0x9200c, transitions::slope_up)
    },
    Native::new(0x93a26, transitions::disappear),
    Native {
        inherited: Residue {
            d: [0, 0x80000000, 0, 0, 0, 0, 0, 0xffff0000],
            ..Residue::NONE
        },
        ..Native::new(0x90b4e, movement)
    },
];
/// Routine 0x90b4e: one player movement step, then items and animation.
pub fn movement(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(t + PULSE) == 0 {
        m.ram.set_w(t + VISIBLE, 1);
    } else {
        transformation::pulse(m, p, t);
    }
    if m.ram.w(PHASE) == 4 {
        transitions::round_end(m, p, t);
        return;
    }
    if m.ram.b(t + ACTIVE) == 0 {
        transitions::disappear(m, p, t);
        return;
    }
    collision::recover(m, t);
    let r = &mut m.ram;
    r.set_w(t + MODE, 0);
    for (src, dst) in [(DY, OLD_DY), (DX, OLD_DX), (Y, OLD_Y), (X, OLD_X)] {
        r.set_w(dst, r.w(t + src));
    }
    r.set_b(UNKNOWN_408048, 0);
    let mut input = r.b(INPUT + u32::from(r.b(t + PLAYER) != 0) * 2);
    if r.b(t + INPUT_DELAY) != 0 {
        r.set_b(t + INPUT_DELAY, r.b(t + INPUT_DELAY).wrapping_sub(1));
        input &= !12;
    }
    if !boost(m, p, t, &mut input) {
        // 0x90c78..0x90d20: the allocation-failure tail retains the
        // transformed input byte in D5 instead of reaching collision setup.
        m.residue.d[5] = (m.residue.d[5] & !255) | u32::from(input);
        return;
    }
    let r = &mut m.ram;
    if r.w(t + DY) == 0 || r.w(t + DX) == 0 {
        if r.w(t + Y) as i16 <= 16 || r.w(t + Y) as i16 >= 240 {
            input &= 3;
        }
        let target = p.l(0x90ddc + u32::from(input & 15) * 4);
        match target {
            0x90e1c => {
                r.set_w(t + DY, 1);
                r.set_b(t + REQUEST, 3);
            }
            0x90e2a => {
                r.set_w(t + DY, 65535);
                r.set_b(t + REQUEST, 1);
            }
            0x90e38 => {
                r.set_w(t + DX, 1);
                r.set_b(t + REQUEST, 2);
            }
            0x90e46 => {
                r.set_w(t + DX, 65535);
                r.set_b(t + REQUEST, 0);
            }
            0x90e52 => (),
            _ => panic!("movement input target {target:x}"),
        }
    }
    if !collision::advance(m, p, t) {
        return;
    }
    if !items::collect(m, p, t) {
        return;
    }
    collision::corners(m, p, t);
    finish(m, p, t);
}
/// Routine 0x90c8c: boost decay, input suppression and trailing object.
fn boost(m: &mut Machine, p: &Program, t: u32, input: &mut u8) -> bool {
    let r = &mut m.ram;
    if r.b(t + BOOST) == 0 {
        return true;
    }
    let remaining = r.b(t + BOOST).wrapping_sub(1);
    if remaining == 0 {
        let base = r.w(SPEEDS + u32::from(r.b(t + LEVEL)) * 2);
        r.set_w(
            t + SPEED,
            (r.w(t + SPEED).wrapping_sub(base) >> 1).wrapping_add(base),
        );
        r.set_w(t + PULSE, 30);
    }
    r.set_b(t + BOOST, remaining);
    let bit = p.b(0x90cf6 + u32::from(r.b(t + DIRECTION) & 3));
    // 0x90cc2..0x90cca mask D3.W then load the direction bit into D3.B.
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(bit);
    if *input & (1 << bit) != 0 {
        let speed = r.w(t + SPEED).wrapping_sub(28);
        r.set_w(t + SPEED, speed);
        if speed as i16 <= 432 {
            r.set_b(t + BOOST, 0);
            if r.w(t + PULSE) as i16 > 30 {
                r.set_w(t + PULSE, 30);
            }
        }
    }
    *input &= !(1 << bit);
    if remaining >= 46 {
        *input = 0;
    }
    r.set_w(t + VISIBLE, 1);
    if r.w(FRAMES) & 1 == 0 {
        return true;
    }
    let Some(c) = task::spawn(m, p, t, 3, 612934, 0x90d88) else {
        return false;
    };
    let r = &mut m.ram;
    for f in [Y, X, DY, DX, 50] {
        r.set_w(c + f, r.w(t + f));
    }
    for (f, v) in [
        (ANIMATION, 0),
        (CODE, 93),
        (X_OFFSET, 8),
        (Y_OFFSET, 8),
        (VISIBLE, 8),
        (48, 240),
        (ATTRIBUTES, 1),
        (SPEED, 256),
    ] {
        r.set_w(c + f, v);
    }
    true
}
/// Routines 0x90e66 / 0x955d0: approach the level's signed target speed.
fn adjust_speed(m: &mut Machine, t: u32, boost: bool) -> u16 {
    let r = &mut m.ram;
    let target = r.w(SPEEDS + 2 * u32::from(r.b(t + LEVEL))) as i16;
    if boost {
        m.residue.d[3] = u32::from(target as u16); // 0x90e6c..0x90e74; 0x955d0 saves D3.
    }
    let mut speed = r.w(t + SPEED);
    let mut step = r.w(ACCELERATION);
    if r.w(POWER_TIME) != 0 {
        if !boost || (speed as i16) < 389 {
            speed = speed.wrapping_add(5);
            step = step.wrapping_mul(2);
        }
    } else if boost && r.b(t + BOOST) != 0 {
        step = step.wrapping_mul(2);
    }
    if speed != 0 && speed as i16 != target {
        let next = if (speed as i16) < target {
            (speed.wrapping_add(step) as i16).min(target)
        } else if (speed as i16) > target {
            (speed.wrapping_sub(step) as i16).max(target)
        } else {
            target
        };
        r.set_w(t + SPEED, next as u16);
    }
    speed
}
/// Routine 0x92eda: nearby item effects, coordinate snapshots and sprite.
fn finish(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    if r.b(t + BOOST) == 0 {
        let cap = if r.w(UNKNOWN_406EFC) == 0 {
            r.w(SPEED_CAP)
        } else {
            496
        };
        if (r.w(t + SPEED) as i16) > cap as i16 {
            r.set_w(t + SPEED, cap);
        }
    }
    let offset = ((r.w(t + X).wrapping_neg().wrapping_add(2) & !7) << 2)
        .wrapping_add(r.w(t + Y) >> 3)
        .wrapping_add(32);
    for delta in [0u16, 1, 65535] {
        let offset = offset.wrapping_add(delta);
        let item = m.ram.b(address(ITEMS, offset));
        if item != 0 && !player_effects::tile_effect(m, p, t, u16::from(item), offset, ITEMS) {
            return;
        }
        if m.ram.l(t + HANDLER) == task::PARKED {
            return;
        }
    }
    let r = &mut m.ram;
    let at = 0x40804au32.wrapping_add_signed(i32::from(r.b(t + PLAYER).wrapping_mul(2) as i8));
    r.set_w(at, r.w(t + Y));
    r.set_w(at + 4, r.w(t + X));
    if r.w(t + SPEED) as i16 <= 0 {
        r.set_w(t + SPEED, 64);
    }
    transitions::sprite(m, p, t);
}
/// Routine 0x90bb6 and indexed accesses: signed 16-bit map displacement.
fn address(base: u32, offset: u16) -> u32 {
    base.wrapping_add_signed(i32::from(offset as i16))
}
/// Routine 0x146b4 call sites: optional effect sound.
fn sound(m: &mut Machine, p: &Program, code: u16, bit: u8) {
    if m.ram.b(SOUND_FLAGS) & (1 << bit) == 0 {
        let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
            p.b(0x1481e + i as u32)
        }));
        ncv2_core::sound::request(&mut m.ram, &channels, code | 0x4000);
    }
}

/// Routine 0x92a0c: resolve pending limits and corners, then finish movement.
pub fn complete_movement(m: &mut Machine, p: &Program, t: u32) {
    collision::corners(m, p, t);
    finish(m, p, t);
}

/// Routine 0x921fe: collect an item and complete the movement step.
/// Shared by ordinary movement and the level-transition handlers.
pub fn collect_items(m: &mut Machine, p: &Program, t: u32) {
    if items::collect(m, p, t) {
        complete_movement(m, p, t);
    }
}

/// Routine 0x93cd2: add packed BCD points to the specified player controller.
pub fn award_score(m: &mut Machine, p: &Program, controller: u32, points: u32) {
    items::award_score(m, p, controller, points);
}

/// Routine 0x963f0: shared frightened-state update for the mirrored player.
pub(crate) fn mirror_power(m: &mut Machine, p: &Program, t: u32) {
    items::power(m, p, t);
}
