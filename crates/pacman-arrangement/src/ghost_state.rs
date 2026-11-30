//! Ghost state transitions and movement blocks (inferred).
//! Global 0x406ee2 selects the round phase. Standalone blocks cover home
//! arrival (0x893a2), movement state and velocity (0x89d5e..0x89fde),
//! wall/level transitions (0x8b3fa..0x8ba1a), and round-end animation
//! (0x89988, 0x8cb12..0x8ccec). Shared movement (0x898cc) combines
//! exit inspection, per-kind targets and the original turn preferences.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};

/// Round phase word.
const PHASE: u32 = 0x406ee2;
/// Saved continuation longword.
const CONTINUATION: u32 = 124;
/// Handler pointer.
const HANDLER: u32 = 28;
/// Integer X and fractional position.
const X: u32 = 36;
/// Falling speed word.
const SPEED: u32 = 58;

/// Movement scratch word; meaning unknown.
const UNKNOWN_406F9C: u32 = 0x406f9c;
/// Ghost speed words indexed by kind (inferred).
const SPEED_TABLE: u32 = 0x406f56;
/// Additional speed for combined ghosts (inferred).
const EXTRA_SPEED: u32 = 0x406f62;
/// Pointer to sprite palette configuration.
const PALETTES: u32 = 0x406b62;

/// Ghost kind word (inferred).
const KIND: u32 = 20;
/// Sprite colour byte.
const COLOUR_BYTE: u32 = 51;
/// Current ghost state byte (inferred).
const STATE: u32 = 54;
/// Movement transition word (inferred).
const MOTION: u32 = 56;
/// Signed Y movement vector.
const VECTOR_Y: u32 = 60;
/// Signed X movement vector.
const VECTOR_X: u32 = 62;
/// Current direction byte.
const DIRECTION: u32 = 64;
/// Y transition target word (inferred).
const TRANSITION_Y: u32 = 66;
/// X transition target word (inferred).
const TRANSITION_X: u32 = 68;
/// Y turn target, or 1024 when inactive.
const TARGET_Y: u32 = 80;
/// X turn target, or 1024 when inactive.
const TARGET_X: u32 = 82;
/// Current maze tile kind (inferred).
const TILE_KIND: u32 = 85;
/// Desired or saved ghost state byte (inferred).
const SAVED_STATE: u32 = 95;
/// Byte copied from D1 on frightened-state entry; meaning unknown.
const ENTRY_BYTE: u32 = 98;
/// Search mode counter (inferred).
const SEARCH_MODE: u32 = 99;
/// Distance comparison timer (inferred).
const DISTANCE_TIMER: u32 = 104;
/// Saved distance comparison word (inferred).
const BEST_DISTANCE: u32 = 106;
/// Six-byte cell history (inferred).
const HISTORY: u32 = 108;
/// Last word of the six-byte cell history (inferred).
const HISTORY_END: u32 = 112;
/// Collision pause countdown word (inferred).
const PAUSE_TIMER: u32 = 122;

// 0x8994e stores inherited D1.b when speed < 497 (0x8990e/0x89914).
// D4/D5 must remain full-width: the exhausted placement pool jumps from
// 0x8d9d0 to 0x8a990, then steering/clipping can publish both longwords
// (0x8b84a/0x8b84e). D7 is overwritten before any output-dependent read;
// partial word operations preserve its high word but never consume it.
// Entry 0x89890's effect preserves these inputs; 0x8989e falls into 0x898cc.
pub const HANDLERS: &[Native] = &[
    Native::new(0x8c63c, crate::ghost_sprite::frozen_eyes_begin),
    Native::new(0x8c64a, crate::ghost_sprite::frozen_eyes),
    Native::new(0x89858, crate::ghost_sprite::depart),
    Native {
        inherited: ncv2_core::system::Residue {
            d: [0, 0xff, 0, 0, u32::MAX, u32::MAX, 0, 0],
            ..ncv2_core::system::Residue::NONE
        },
        ..Native::new(0x8989e, movement_wait)
    },
    Native {
        inherited: ncv2_core::system::Residue {
            d: [0, 0xff, 0, 0, u32::MAX, u32::MAX, 0, 0],
            ..ncv2_core::system::Residue::NONE
        },
        ..Native::new(0x89890, movement_entry)
    },
    Native {
        inherited: ncv2_core::system::Residue {
            d: [0, 0xff, 0, 0, u32::MAX, u32::MAX, 0, 0],
            ..ncv2_core::system::Residue::NONE
        },
        ..Native::new(0x898cc, movement)
    },
    Native::new(0x8e040, horizontal_prepare),
    Native::new(0x8e1d4, horizontal_rise),
    Native::new(0x8e23c, mirror_enter),
    Native::new(0x8e276, horizontal_particle),
    Native::new(0x8da06, placement_align),
    Native::new(0x8da66, placement_animate),
    Native::new(0x8dc20, placement_recover),
    Native::new(0x8dc76, placement_restore),
    Native::new(0x8dcd8, placement_sprite),
    Native::new(0x8dd02, placement_sprite_wait),
    Native::new(0x8ca06, recovery_rotation),
    Native::new(0x8d3bc, dash_prepare),
    Native::new(0x8d4ea, dash_move),
    Native::new(0x8d604, dash_impact),
    Native::new(0x8de4a, copied_animation),
    Native::new(0x8de74, copied_particle),
    Native::new(0x8e568, disappearance_frames),
    Native::new(0x8c7be, disappearance),
    Native::new(0x8c9c6, rotating_child),
    Native::new(0x8d6ee, trail_emit),
    Native::new(0x8d796, trail_wait),
    Native::new(0x8d7a4, trail_move),
    Native::new(0x8e314, mirror_sprite),
    Native::new(0x8e3e8, mirror_dissolve),
    Native::new(0x8defc, cycling_particle),
    Native::new(0x893f6, revival_slide),
    Native::new(0x8940e, revival_begin),
    Native::new(0x89536, revival_animation),
    Native::new(0x8cac8, fading_particle),
    Native::new(0x8cb12, round_end),
    Native::new(0x8cbf6, round_end_rise),
    Native::new(0x89832, falling),
    Native::new(0x8c114, collision_pause),
];

/// Routine 0x89832: wait, restore the continuation, or accelerate off screen.
pub fn falling(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(PHASE) {
        8 => (),
        12 => {
            let step = u32::from(m.ram.w(t + SPEED)) << 8;
            m.ram.set_l(t + X, m.ram.l(t + X).wrapping_sub(step));
            m.ram.set_w(t + SPEED, m.ram.w(t + SPEED).wrapping_add(32));
            if m.ram.w(t + X) as i16 <= -326 {
                tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t)
                    .expect("valid ghost descendants");
                tasks::kill(&mut m.ram, t).expect("valid ghost task");
            }
        }
        _ => m.ram.set_l(t + HANDLER, m.ram.l(t + CONTINUATION)),
    }
}

/// Routine 0x898cc..0x8997c: direction vectors and frightened-state entry.
/// This prefix is also tested independently of navigation.
/// Speeds below 497 preserve inherited D1, whose low byte is stored at +98.
pub fn prepare_movement(m: &mut Machine, p: &Program, t: u32, inherited_d1: u32) {
    let r = &mut m.ram;
    r.set_w(UNKNOWN_406F9C, 2);
    let direction = u32::from(r.b(t + DIRECTION) & 3) * 2;
    r.set_w(t + VECTOR_Y, p.w(0x89880 + direction));
    r.set_w(t + VECTOR_X, p.w(0x89888 + direction));
    if r.w(t + MOTION) == 16 {
        for field in [MOTION, TRANSITION_Y, TRANSITION_X] {
            r.set_w(t + field, 0);
        }
        for field in [TARGET_Y, TARGET_X] {
            r.set_w(t + field, 1024);
        }
    }
    let mut d1 = inherited_d1;
    if r.w(t + SPEED) >= 497 {
        let kind = r.w(t + KIND);
        d1 = (d1 & 0xffff0000) | u32::from(kind);
        let mut speed = r.w(SPEED_TABLE + u32::from(kind & 28));
        if kind as i16 >= 32 {
            speed = speed.wrapping_add(r.w(EXTRA_SPEED));
        }
        r.set_w(t + SPEED, speed);
    }
    if r.b(t + SAVED_STATE) == 1 {
        let colour = r.l(PALETTES) + 6;
        r.set_b(
            t + COLOUR_BYTE,
            if colour < 0x100000 {
                p.b(colour)
            } else {
                r.b(colour)
            },
        );
        r.set_b(t + ENTRY_BYTE, d1 as u8);
        if r.b(t + TILE_KIND) < 224 {
            r.set_b(t + SEARCH_MODE, r.b(t + SEARCH_MODE).wrapping_add(1));
        }
        r.set_b(t + SAVED_STATE, r.b(t + STATE));
        r.set_b(t + STATE, 1);
        r.set_w(t + DISTANCE_TIMER, 0);
        r.set_w(t + BEST_DISTANCE, 32767);
        r.set_l(t + HISTORY, 0);
        r.set_w(t + HISTORY_END, 0);
    }
    m.residue.d[1] = d1;
}

/// Routine 0x8c114: count down a collision pause and resume movement.
pub fn collision_pause(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let old = r.w(t + PAUSE_TIMER);
    let remaining = (if old >= 41 { 12 } else { old }).wrapping_sub(1);
    r.set_w(t + PAUSE_TIMER, remaining);
    if remaining == 0 {
        r.set_l(t + HANDLER, 0x898cc);
        if r.w(t + MOTION) as i16 > 8 {
            r.set_w(t + MOTION, 0);
        }
    }
    crate::ghost_sprite::display(m, p, t);
}

/// Saved direction byte.
const SAVED_DIRECTION: u32 = 65;
/// Sprite attributes word.
const ATTRIBUTES: u32 = 44;
/// Sprite code word and low byte.
const CODE: u32 = 46;
const CODE_BYTE: u32 = 47;
/// Animation step and sentinel/period words (inferred).
const ANIMATION: u32 = 74;
const ANIMATION_LIMIT: u32 = 76;
/// Animation and particle countdown bytes (inferred).
const ANIMATION_DELAY: u32 = 78;
const PARTICLE_DELAY: u32 = 79;
/// Sprite vertical offset word.
const OFFSET_Y: u32 = 40;
/// Sprite colour word.
const COLOUR: u32 = 50;
/// Sprite horizontal offset word.
const OFFSET_X: u32 = 42;
/// Saved animation position longword (inferred).
const ANIMATION_X: u32 = 120;
/// Sprite visibility word.
const VISIBLE: u32 = 52;

/// Routine 0x89988: enter the phase-4 animation (inferred).
pub fn begin_round_end(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_l(t + HANDLER, 0x8cb12);
    r.set_b(t + DIRECTION, r.b(t + SAVED_DIRECTION));
    r.set_w(t + MOTION, 0);
    r.set_w(t + ANIMATION, 0);
    if r.w(t + ATTRIBUTES) == 0 {
        r.set_w(t + ANIMATION_LIMIT, 0x1234);
    }
    let kind = r.w(t + KIND);
    if kind as i16 >= 32 {
        let code = r.w(t + CODE) & 31;
        if code as i16 > 11 {
            m.residue.d[1] = u32::from(kind.wrapping_sub(32)) * 5;
            let index = code
                .wrapping_sub(11)
                .wrapping_add(kind.wrapping_sub(32) * 5);
            r.set_b(t + CODE_BYTE, p.b(0x899e0 + u32::from(index)));
        }
    }
    round_end(m, p, t);
}

/// Routine 0x8cb12: advance the phase-4 sprite animation (inferred).
pub fn round_end(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let step = r.w(t + ANIMATION).wrapping_add(1);
    r.set_w(t + ANIMATION, step);
    if step as i16 > 70 {
        r.set_w(t + CONTINUATION, r.w(t + CODE));
        let state = u32::from(r.b(t + STATE) & 3);
        let kind = r.w(t + KIND);
        let code = if (kind as i16) < 16 {
            p.b(0x8cbb8 + state)
        } else if kind == 16 {
            p.b(0x8cbbc + state)
        } else if state == 2 {
            71
        } else {
            let kind = if state == 1 { 48 } else { kind };
            p.b(0x8cbc0 + u32::from(kind.wrapping_sub(32) >> 2))
        };
        r.set_b(t + CODE_BYTE, code);
        r.set_l(t + HANDLER, 0x8cbf6);
        r.set_w(t + SPEED, 80);
        r.set_w(t + ANIMATION, 0);
        r.set_b(t + ANIMATION_DELAY, 12);
        r.set_b(t + PARTICLE_DELAY, 4);
        r.set_w(t + ANIMATION_LIMIT, 12);
        r.set_l(t + ANIMATION_X, r.l(t + X));
        r.set_w(t + VISIBLE, 1);
        round_end_rise(m, p, t);
    } else if r.w(t + ANIMATION_LIMIT) == 0x1234 {
        crate::ghost_sprite::update(m, p, t);
    } else if step & 3 == 0 {
        let code = r.w(t + CODE).wrapping_add(1);
        let low = code & 15;
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(low);
        r.set_w(t + CODE, if low as i16 >= 12 { code & 240 } else { code });
        if low == 4 {
            r.set_w(t + ANIMATION_LIMIT, 0x1234);
            r.set_w(t + DIRECTION, 514);
        }
    }
}

/// Routine 0x8cbf6: raise the round-end sprite and emit particles (inferred).
/// Exhausting all task blocks follows task::overflow.
pub fn round_end_rise(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let speed = r.w(t + SPEED).wrapping_add(26);
    r.set_w(t + SPEED, speed);
    let position = r.l(t + ANIMATION_X).wrapping_add(u32::from(speed) << 8);
    r.set_l(
        t + ANIMATION_X,
        if position as i32 >= 0 { 0 } else { position },
    );
    let delay = r.b(t + ANIMATION_DELAY).wrapping_sub(1);
    r.set_b(t + ANIMATION_DELAY, delay);
    if delay == 0 {
        r.set_b(t + ANIMATION_DELAY, 8);
        let period = r.w(t + ANIMATION_LIMIT).wrapping_sub(1);
        r.set_w(
            t + ANIMATION_LIMIT,
            if (period as i16) < 4 { 4 } else { period },
        );
    }
    let step = r.w(t + ANIMATION).wrapping_add(1);
    let period = r.w(t + ANIMATION_LIMIT);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(period);
    r.set_w(
        t + ANIMATION,
        if period as i16 > step as i16 { step } else { 0 },
    );
    let offset = (r.l(t + ANIMATION_X).wrapping_sub(r.l(t + X)) >> 16) as u16;
    let offset = offset.wrapping_add(8);
    m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(offset);
    r.set_w(
        t + OFFSET_X,
        offset.wrapping_add(if r.w(t + ATTRIBUTES) == 2 { 16 } else { 0 }),
    );
    if (r.w(t + ANIMATION_X) as i16) < -2 {
        let delay = r.b(t + PARTICLE_DELAY).wrapping_sub(1);
        r.set_b(t + PARTICLE_DELAY, delay);
        if delay as i8 <= 0 {
            r.set_b(t + PARTICLE_DELAY, 5);
            let Some(c) = crate::task::spawn(m, p, t, 3, 0x93d98, 0x8ccd8) else {
                return;
            };
            m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(offset.wrapping_sub(4));
            let r = &mut m.ram;
            r.set_w(c + ANIMATION, 0);
            r.set_w(c + Y, r.w(t + Y));
            r.set_w(c + X, r.w(t + X));
            r.set_w(c + OFFSET_X, offset.wrapping_sub(4));
            r.set_w(c + OFFSET_Y, 8);
            r.set_w(c + VISIBLE, 8);
            r.set_w(c + ATTRIBUTES, 1);
            r.set_w(c + COLOUR, r.w(t + COLOUR));
            r.set_w(c + SPEED, r.w(t + SPEED));
            r.set_w(c + CODE, 93);
        }
    }
}

/// Ghost slowdown byte (inferred).
const SLOW: u32 = 101;
/// Global mode and slowdown words; meanings unknown.
const UNKNOWN_406F94: u32 = 0x406f94;
const UNKNOWN_406FDE: u32 = 0x406fde;
/// Selected ghost kind word (inferred).
const SELECTED_KIND: u32 = 0x406f48;
/// Tentative fixed-point coordinates shared with collision processing.
const NEXT_Y: u32 = 0x40803a;
const NEXT_X: u32 = 0x40803e;
/// Integer Y and fractional position.
const Y: u32 = 32;

/// Routine 0x89eca..0x89fde: compute tentative fixed-point movement.
/// XOR with a negative unit vector produces -speed-1, not -speed.
pub fn movement_step(m: &mut Machine, _p: &Program, t: u32) -> (u32, u32) {
    let r = &mut m.ram;
    let speed = r.w(t + SPEED);
    let state = r.b(t + STATE);
    let vector_y = r.w(t + VECTOR_Y);
    let vector_x = r.w(t + VECTOR_X);
    let mut dy = if vector_y == 0 {
        0
    } else {
        (speed ^ vector_y) as i16
    };
    let mut dx = if vector_x == 0 {
        0
    } else {
        (speed ^ vector_x) as i16
    };
    if state == 1 || r.b(t + SLOW) != 0 {
        dy >>= 1;
        dx >>= 1;
    }
    if r.w(UNKNOWN_406F94) != 0 && state != 2 {
        dy = ((i32::from(dy) * 11) >> 4) as i16;
        dx = ((i32::from(dx) * 11) >> 4) as i16;
    }
    let tile = r.b(t + TILE_KIND) & 248;
    if tile == 8 && state != 2 {
        dy = ((i32::from(dy) * 11) >> 4) as i16;
        dx = ((i32::from(dx) * 11) >> 4) as i16;
    } else if tile == 224 {
        dy >>= 1;
        dx >>= 1;
    } else {
        let scale = match r.w(t + MOTION) {
            4 => Some((7, 3)),
            8 => Some((13, 4)),
            _ => None,
        };
        if let Some((scale, shift)) = scale {
            dy = ((i32::from(dy) * scale) >> shift) as i16;
            dx = ((i32::from(dx) * scale) >> shift) as i16;
        }
    }
    if r.w(UNKNOWN_406FDE) != 0 && state != 2 {
        dy >>= 8;
        dx >>= 8;
    }
    if r.w(SELECTED_KIND) == r.w(t + KIND) && state != 2 {
        dy = (i32::from(dy.wrapping_mul(2)) / 3) as i16;
        dx = (i32::from(dx.wrapping_mul(2)) / 3) as i16;
    }
    let y = r.l(t + Y).wrapping_add((i32::from(dy) as u32) << 8) & 0xffffff;
    let x = r.l(t + X).wrapping_sub((i32::from(dx) as u32) << 8);
    let x = (x.wrapping_neg() & 0x1ffffff).wrapping_neg();
    r.set_l(NEXT_Y, y);
    r.set_l(NEXT_X, x);
    // EXT.L and LSL.L #8 at 0x89fb0/0x89fb4 replace the full X delta.
    m.residue.d[3] = (i32::from(dx) as u32) << 8;
    (y, x)
}

/// Distance recovery/reversal byte (inferred).
const REVERSE: u32 = 100;
/// Player selection countdown word and slot byte (inferred).
const PLAYER_TIMER: u32 = 92;
const PLAYER_SLOT: u32 = 94;
/// Home position and direction words (inferred).
const HOME_Y: u32 = 0x406f74;
const HOME_X: u32 = 0x406f76;
const HOME_DIRECTION: u32 = 0x406f78;
/// Player task slots (inferred).
const PLAYERS: u32 = 0x406e78;
/// Global frame counter word.
const FRAME: u32 = 0x406eee;
/// Ghost activation table (inferred).
const ACTIVATION: u32 = 0x406f7c;
/// Global mode words; meanings unknown.
const UNKNOWN_406F96: u32 = 0x406f96;
const UNKNOWN_406FDC: u32 = 0x406fdc;
/// Root task pointer (inferred).
const ROOT_TASK: u32 = 0x406e68;
/// Alternate movement speed word (inferred).
const ALTERNATE_SPEED: u32 = 0x406f60;

/// Routine 0x89d5e..0x89eca: home arrival, distance timer and state changes.
/// Returns true when the home-arrival branch has finished the handler.
pub fn movement_state(m: &mut Machine, p: &Program, t: u32) -> bool {
    let r = &mut m.ram;
    let state = r.b(t + STATE);
    if state <= 1 {
        if r.b(t + TILE_KIND) & 248 == 224 && r.b(ACTIVATION + u32::from(r.w(t + KIND) >> 2)) == 0 {
            r.set_l(t + HANDLER, 0x88d6c);
        }
    } else if state == 2 {
        r.set_w(t + SPEED, 496);
        let mut y = r.w(t + Y).wrapping_sub(r.w(HOME_Y));
        let mut x = r.w(t + X).wrapping_sub(r.w(HOME_X));
        let (next_y, carry_y) = y.wrapping_sub(2).overflowing_add(4);
        y = next_y;
        if carry_y {
            let (next_x, carry_x) = x.wrapping_sub(2).overflowing_add(4);
            x = next_x;
            if carry_x {
                arrive_home(m, p, t);
                return true;
            }
        }
        let distance = ((i32::from(y as i16).wrapping_mul(i32::from(y as i16)) as u32)
            .wrapping_add(i32::from(x as i16).wrapping_mul(i32::from(x as i16)) as u32)
            >> 6) as u16;
        if distance < r.w(t + BEST_DISTANCE) {
            r.set_w(t + DISTANCE_TIMER, 0);
            r.set_w(t + BEST_DISTANCE, distance);
        } else {
            let timer = r.w(t + DISTANCE_TIMER).wrapping_add(1);
            r.set_w(t + DISTANCE_TIMER, timer);
            if timer as i16 >= 240 && r.w(t + BEST_DISTANCE) as i16 > 2 {
                r.set_b(t + REVERSE, 1);
                r.set_w(t + DISTANCE_TIMER, 0);
            }
        }
    }
    let old_timer = r.w(t + PLAYER_TIMER);
    let timer = old_timer.wrapping_sub(1);
    r.set_w(t + PLAYER_TIMER, timer);
    if old_timer as i16 <= 1 {
        if r.b(FRAME) & 4 == 0 {
            let slot = r.b(t + PLAYER_SLOT).wrapping_add(4) & 4;
            r.set_b(t + PLAYER_SLOT, slot);
            if r.l(PLAYERS + u32::from(slot)) != 0 {
                r.set_w(t + DISTANCE_TIMER, 0);
            }
            r.set_w(t + BEST_DISTANCE, 32767);
        }
        r.set_w(t + PLAYER_TIMER, 295);
    }
    let activate = if r.w(t + KIND) == 0 {
        r.w(UNKNOWN_406F96) == 0 && r.b(t + STATE) == 0
    } else if (r.w(UNKNOWN_406FDC) as i16) < 0 && r.b(t + STATE) == 0 {
        let root = r.l(ROOT_TASK);
        (r.w(root + 48) & 14) * 2 == r.w(t + KIND)
    } else {
        false
    };
    if activate {
        m.ram.set_b(t + STATE, 3);
        crate::ghost_sprite::sound(m, p, 347, 1);
        m.ram.set_w(t + SPEED, m.ram.w(ALTERNATE_SPEED));
    }
    false
}

/// Routine 0x893a2: enter the home-arrival slide and execute its first step.
pub fn arrive_home(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_w(t + Y, r.w(HOME_Y));
    r.set_w(t + X, r.w(HOME_X));
    r.set_w(t + Y + 2, 0);
    r.set_w(t + X + 2, 0);
    r.set_w(t + ANIMATION_X, 23);
    let negative = (r.w(HOME_DIRECTION) as i16) < 0;
    r.set_w(t + PAUSE_TIMER, if negative { 1 } else { 65535 });
    r.set_w(t + DIRECTION, if negative { 0 } else { 514 });
    r.set_l(t + HANDLER, 0x893f6);
    r.set_w(
        t + X,
        r.w(t + X).wrapping_add(if negative { 1 } else { 65535 }),
    );
    crate::ghost_sprite::update(m, p, t);
}

/// Transition recovery countdown byte (inferred).
const TRANSITION_DELAY: u32 = 86;

/// Routine 0x8b3fa..0x8b60c: finish movement modes 4 and 8 at their targets.
pub fn finish_transition(
    m: &mut Machine,
    p: &Program,
    t: u32,
    mut y: u32,
    mut x: u32,
) -> (u32, u32) {
    let r = &mut m.ram;
    let mode = r.w(t + MOTION);
    if mode != 4 && mode != 8 {
        return (y, x);
    }
    let direction = r.b(t + DIRECTION);
    if direction & 1 != 0 {
        let target = r.w(t + TRANSITION_Y);
        if target == 0 {
            r.set_w(t + TRANSITION_X, 0);
            r.set_w(t + MOTION, 0);
        } else {
            if direction & 2 != 0 {
                m.residue.d[1] = y.rotate_left(16);
            }
            let current = (y >> 16) as u16;
            let delta = if direction & 2 == 0 {
                current.wrapping_sub(target)
            } else {
                target.wrapping_sub(current)
            };
            let arrived = if direction & 2 == 0 {
                current as i16 <= target as i16
            } else {
                target as i16 <= current as i16
            };
            if arrived {
                // EXT.L followed by SWAP preserves the sign in the low word.
                y = (i32::from(target as i16) as u32).rotate_left(16);
                m.residue.d[1] = y;
                r.set_w(t + MOTION, 0);
                r.set_w(t + TRANSITION_Y, 0);
                r.set_b(
                    t + TRANSITION_DELAY,
                    r.b(t + TRANSITION_DELAY).wrapping_add(3),
                );
                if r.w(t + SPEED) as i16 > 496 {
                    r.set_w(t + SPEED, 496);
                }
            }
            let table = if mode == 4 { 0x8b3e4u32 } else { 0x8b4f8u32 };
            r.set_b(
                t + OFFSET_X + 1,
                p.b(table.wrapping_add_signed(i32::from(delta as i16))),
            );
            if r.w(t + ATTRIBUTES) == 2 {
                r.set_w(t + OFFSET_X, r.w(t + OFFSET_X).wrapping_add(16));
            }
        }
    } else {
        let target = r.w(t + TRANSITION_X);
        if target == 0 {
            r.set_w(t + TRANSITION_Y, 0);
            r.set_w(t + MOTION, 0);
        } else {
            let current = (x >> 16) as u16;
            let arrived = if mode == 4 {
                current as i16 >= target as i16
            } else {
                current as i16 <= target as i16
            };
            if arrived {
                x = u32::from(target) << 16;
                r.set_w(t + TRANSITION_X, 0);
                r.set_w(t + MOTION, 0);
                if mode == 8 {
                    r.set_b(
                        t + TRANSITION_DELAY,
                        r.b(t + TRANSITION_DELAY).wrapping_add(3),
                    );
                }
                if r.w(t + SPEED) as i16 > 496 {
                    r.set_w(t + SPEED, 496);
                }
            }
        }
    }
    (y, x)
}

/// Maze navigation map.
const MAP: u32 = 0x407012;

/// Routine 0x8b60c..0x8b83a: clip movement at walls and choose an escape.
pub fn clip_walls(m: &mut Machine, p: &Program, t: u32, mut y: u32, mut x: u32) -> (u32, u32) {
    let r = &mut m.ram;
    if r.w(t + MOTION) != 0 || r.b(t + TILE_KIND) == 224 {
        return (y, x);
    }
    let dy = r.w(t + VECTOR_Y) as i16;
    let dx = r.w(t + VECTOR_X) as i16;
    let read = |r: &ncv2_core::Ram, at: u16| r.b(MAP.wrapping_add_signed(i32::from(at as i16)));
    let mut tile;
    let (order, limit) = if dy != 0 {
        let row = ((x >> 16) as u16).wrapping_neg() & !7;
        // 0x8b63e adds only to the low byte, wrapping at the maze edge.
        let integer_y = (y >> 16) as u16;
        let column = if dy > 0 {
            (integer_y & 0xff00) | u16::from((integer_y as u8).wrapping_add(6))
        } else {
            integer_y
        } >> 3;
        let shifted = ((x.rotate_left(16) & 0xffff0000) | u32::from(row)) << 2;
        tile = row.wrapping_mul(4).wrapping_add(column);
        m.residue.d[1] = (shifted & 0xffff0000) | u32::from(tile);
        let value = read(r, tile);
        if value != 0 && p.b(0xb103c + u32::from(value >> 3)) != 0 {
            return (y, x);
        }
        r.set_w(t + TARGET_Y, 1024);
        let snap = ((tile & 31) << 3).wrapping_add(if dy > 0 { 65528 } else { 8 });
        tile = tile.wrapping_add(if dy > 0 { 65535 } else { 1 });
        y = u32::from(snap) << 16;
        r.set_w(t + VECTOR_Y, 0);
        ([0, 2, 1, 3], TARGET_X)
    } else if dx != 0 {
        let column = (((y >> 16) as u16) & 255) >> 3;
        let row = ((x >> 16) as u16)
            .wrapping_neg()
            .wrapping_add(if dx > 0 { 7 } else { 0 })
            & !7;
        let shifted = ((x.rotate_left(16) & 0xffff0000) | u32::from(row)) << 2;
        tile = row.wrapping_mul(4).wrapping_add(column);
        m.residue.d[1] = (shifted & 0xffff0000) | u32::from(tile);
        let value = read(r, tile);
        if value != 0 && p.b(0xb103c + u32::from(value >> 3)) != 0 {
            return (y, x);
        }
        r.set_w(t + TARGET_X, 1024);
        let snap = ((tile >> 2) & !7)
            .wrapping_add(if dx > 0 { 65528 } else { 8 })
            .wrapping_neg();
        tile = tile.wrapping_add(if dx > 0 { 65504 } else { 32 });
        x = u32::from(snap) << 16;
        r.set_w(t + VECTOR_X, 0);
        ([1, 3, 0, 2], TARGET_Y)
    } else {
        return (y, x);
    };
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(tile);
    for (index, direction) in order.into_iter().enumerate() {
        let delta = match direction {
            0 => 65504,
            1 => 65535,
            2 => 32,
            _ => 1,
        };
        let value = read(r, tile.wrapping_add(delta));
        // The last probe deliberately omits the zero-byte test.
        if (index == 3 || value != 0) && p.b(0xb103c + u32::from(value)) != 0 {
            r.set_w(t + DIRECTION, direction * 257);
            r.set_w(
                t + VECTOR_Y,
                match direction {
                    1 => 65535,
                    3 => 1,
                    _ => 0,
                },
            );
            r.set_w(
                t + VECTOR_X,
                match direction {
                    0 => 65535,
                    2 => 1,
                    _ => 0,
                },
            );
            r.set_w(t + limit, 1024);
            break;
        }
    }
    (y, x)
}

/// Current maze height byte (inferred).
const LEVEL: u32 = 70;

/// Routine 0x8b83a..0x8ba1a: publish coordinates and enter tile transitions.
pub fn enter_tile(m: &mut Machine, p: &Program, t: u32, y: u32, x: u32) {
    let r = &mut m.ram;
    let y = y & 0xffffff;
    let x = (x.wrapping_neg() & 0x1ffffff).wrapping_neg();
    r.set_l(t + Y, y);
    r.set_l(t + X, x);
    if r.w(t + VECTOR_Y).wrapping_add(r.w(t + VECTOR_X)) == 0 {
        // MOVE.B retains the zero high byte from the preceding word sum.
        let direction = r.b(t + SAVED_DIRECTION);
        r.set_b(t + DIRECTION, direction);
        r.set_l(t + VECTOR_Y, p.l(0x8b1cc + u32::from(direction) * 4));
        r.set_w(t + TRANSITION_Y, 0);
        r.set_w(t + TRANSITION_X, 0);
        r.set_w(t + TARGET_Y, 1024);
        r.set_w(t + TARGET_X, 1024);
    }
    let dy = r.w(t + VECTOR_Y);
    m.residue.d[7] = (m.residue.d[7] & 0xffff0000) | if dy as i16 > 0 { 8 } else { 0 };
    let dx = r.w(t + VECTOR_X);
    let row = ((x >> 16) as u16)
        .wrapping_neg()
        .wrapping_add(if dx as i16 > 0 { 8 } else { 0 });
    let column = ((y >> 16) as u16)
        .wrapping_add(if dy == 0 { 4 } else { 0 })
        .wrapping_add(if dy as i16 > 0 { 8 } else { 0 });
    let tile = ((row & !7) << 2).wrapping_add((column >> 3) & 31);
    m.residue.d[4] = ((y & 0xffff) << 16) | u32::from((column >> 3) & 31);
    m.residue.d[5] = ((x & 0xffff) << 16) | u32::from(tile);
    let value = r.b(MAP.wrapping_add_signed(i32::from(tile as i16)));
    if value == 0 {
        return;
    }
    let mut level = u16::from(value & 7);
    let kind = value & 248;
    r.set_b(t + TILE_KIND, kind);
    if r.w(t + MOTION) == 0 {
        let direction = r.b(t + DIRECTION);
        let descending = kind == 16 && level as i8 == r.b(t + LEVEL) as i8 && direction != 0;
        if kind == 24 || (descending && direction != 2) {
            let down = kind != 24;
            r.set_b(t + SEARCH_MODE, r.b(t + SEARCH_MODE).wrapping_add(2));
            r.set_w(t + MOTION, if down { 8 } else { 4 });
            r.set_w(t + X, r.w(t + X).wrapping_add(if down { 65528 } else { 8 }));
            level = level.wrapping_add(if down { 65535 } else { 1 });
            r.set_l(t + X, r.l(t + X) & 0xfff80000);
            let target = ((tile & 31).wrapping_add(dy) << 3)
                .wrapping_sub(((dy ^ r.w(t + SPEED)).wrapping_mul(2) as i16 >> 8) as u16);
            // 0x8b8fe..0x8b90e form a signed word correction in D3.
            m.residue.d[3] = (m.residue.d[3] & 0xffff0000)
                | u32::from(((dy ^ r.w(t + SPEED)).wrapping_mul(2) as i16 >> 8) as u16);
            r.set_w(t + TRANSITION_Y, target);
            r.set_w(t + OFFSET_X, if down { 16 } else { 0 });
            if r.w(t + ATTRIBUTES) == 2 {
                r.set_w(t + OFFSET_X, r.w(t + OFFSET_X).wrapping_add(16));
            }
        } else if kind == 16 {
            if level as i8 > r.b(t + LEVEL) as i8 && direction == 0 {
                r.set_w(
                    t + TRANSITION_X,
                    ((tile & !31) >> 2).wrapping_sub(14).wrapping_neg(),
                );
                r.set_w(t + MOTION, 4);
                r.set_b(t + SEARCH_MODE, r.b(t + SEARCH_MODE).wrapping_add(2));
            } else if descending {
                r.set_w(t + MOTION, 8);
                r.set_b(t + SEARCH_MODE, r.b(t + SEARCH_MODE).wrapping_add(2));
                r.set_w(
                    t + TRANSITION_X,
                    ((tile & !31) >> 2).wrapping_add(12).wrapping_neg(),
                );
            }
        } else {
            r.set_w(t + MOTION, 0);
            r.set_w(t + OFFSET_X, if r.w(t + ATTRIBUTES) == 2 { 24 } else { 8 });
        }
    }
    r.set_b(t + LEVEL, level as u8);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(level);
}

/// Movement-target and special-action globals (purposes inferred).
const SPECIAL_BLOCK: u32 = 0x406fc4;
const RETREAT_Y: u32 = 0x406f70;
const RETREAT_X: u32 = 0x406f72;
const ACTIVE_GHOSTS: u32 = 0x406f9a;
const FIRST_GHOST: u32 = 0x406e90;
const PLACEMENT_TIMER: u32 = 0x406fa6;
const PLACEMENT_COUNT: u32 = 0x406fa4;
const PLACEMENT_REMAINING: u32 = 0x406fa8;
const ITEM_COUNT: u32 = 0x407a48;
const ITEM_MAP: u32 = 0x4074d2;
const ITEM_RECORDS: u32 = 0x407a4c;
const PLACEMENT_TILE_Y: u32 = 0x406fac;
const PLACEMENT_X: u32 = 0x406fae;
const PLACEMENT_INDEX: u32 = 0x406fb0;
const PLACEMENT_CELL: u32 = 0x406fb2;
const PLACEMENT_MAP: u32 = 0x406fb4;
const PLACEMENT_RECORD: u32 = 0x406fb8;
const COPIED_PLAYER_Y: u32 = 0x406fbc;
const COPIED_PLAYER_X: u32 = 0x406fbe;
const COPIED_PLAYER_LEVEL: u32 = 0x406fc0;
const COPIED_PLAYER_ACTIVE: u32 = 0x406fc2;
const FRAME_FLAGS: u32 = 0x406e67;
const FRAME_TARGET_X: u32 = 0x408082;
const FRAME_TARGET_Y: u32 = 0x408086;
const RELEASE: u32 = 0x406eea;
/// Signed link to a selected ghost, combination flag and saved animation fields (inferred).
const GHOST_DELTA: u32 = 26;
const COMBINATION_FLAG: u32 = 55;
const COPIED_CODE: u32 = 110;
const SAVED_MOVEMENT: u32 = 112;

/// Sprite turn target and minimum frame bytes (inferred).
const TURN_TARGET: u32 = 24;
const TURN_MIN: u32 = 25;
/// Flag recording the first exhausted exit search (inferred).
const DEAD_END: u32 = 102;

/// Routine 0x8aae4..0x8ade8: choose an available direction toward a target.
/// `alternate` selects 0x8abf6, which changes the final two preferences
/// with frame bit zero. Direction bits use 3/2 for horizontal, 1/0 for vertical.
pub fn target_direction(mask: u16, dy: i16, dx: i16, alternate: Option<bool>) -> Option<u8> {
    let vertical = if dy > 0 { 0 } else { 1 };
    let horizontal = if dx > 0 { 2 } else { 3 };
    let opposite_v = vertical ^ 1;
    let opposite_h = horizontal ^ 1;
    let mut order = if dy.wrapping_abs() < dx.wrapping_abs() {
        [horizontal, vertical, opposite_h, opposite_v]
    } else {
        [vertical, horizontal, opposite_h, opposite_v]
    };
    if dy > 0 && dx <= 0 {
        order.swap(2, 3);
    }
    if alternate == Some(true) {
        order.swap(2, 3);
    }
    order.into_iter().find(|bit| mask & (1 << bit) != 0)
}

/// Routine 0x8b0c8..0x8b1c8: install a chosen direction's turn target.
/// Direction zero clears both targets only when already facing zero;
/// direction two clears both for either even current direction.
pub fn plan_turn(m: &mut Machine, t: u32, direction: u8, y: u32, x: u32) {
    let r = &mut m.ram;
    let current = r.b(t + DIRECTION);
    if direction & 1 == 0 {
        r.set_w(t + TARGET_X, 1024);
        if (direction == 0 && current == 0) || (direction == 2 && current & 1 == 0) {
            r.set_w(t + TARGET_Y, 1024);
        } else {
            let target =
                ((y >> 16) as u16 & 248).wrapping_add(if current & 2 != 0 { 8 } else { 0 }) & 255;
            r.set_w(t + TARGET_Y, target);
            m.residue.d[1] = (y.rotate_left(16) & 0xffff0000) | u32::from(target);
        }
    } else {
        r.set_w(t + TARGET_Y, 1024);
        if current & 1 != 0 {
            r.set_w(t + TARGET_X, 1024);
        } else {
            let position = (x >> 16) as u16;
            let target = if current & 2 != 0 {
                position.wrapping_sub(1) & !7
            } else {
                (position & !7).wrapping_add(8)
            };
            r.set_w(t + TARGET_X, target);
            m.residue.d[1] = (x.rotate_left(16) & 0xffff0000) | u32::from(target);
        }
    }
    r.set_b(t + SAVED_DIRECTION, direction);
}

/// Routine 0x8b2ec..0x8b3d2: derive direction and retain six visited cells.
/// The history receives the packed cell byte in D0, even after a match.
pub fn remember_turn(m: &mut Machine, p: &Program, t: u32, history: bool) {
    let r = &mut m.ram;
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(r.w(t + VECTOR_X) & 3);
    let index = u32::from(((r.w(t + VECTOR_Y) & 3) * 4) | (r.w(t + VECTOR_X) & 3));
    let direction = p.b(0x8b2dc + index);
    if (direction as i8) < 0 {
        return;
    }
    r.set_b(t + DIRECTION, direction);
    if !history || direction == r.b(t + SAVED_DIRECTION) {
        return;
    }
    let count = r.b(t + SEARCH_MODE).wrapping_add(3);
    r.set_b(t + SEARCH_MODE, if count as i8 > 4 { 4 } else { count });
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(((r.b(t + CELL_X) >> 1) & 15) << 4);
    let cell = ((r.b(t + CELL_Y) >> 1) & 15) | ((r.b(t + CELL_X) >> 1) << 4);
    if (0..6).any(|offset| r.b(t + HISTORY + offset) == cell) {
        let reverse = r.b(t + REVERSE) as i8;
        if reverse == 0 || (reverse > 0 && r.b(t + DEAD_END) == 0 && r.b(t + SEARCH_MODE) as i8 > 3)
        {
            r.set_b(t + REVERSE, 255);
            r.set_w(t + BEST_DISTANCE, 32767);
            r.set_w(t + DISTANCE_TIMER, 60);
        }
    }
    for offset in 0..5 {
        r.set_b(t + HISTORY + offset, r.b(t + HISTORY + offset + 1));
    }
    r.set_b(t + HISTORY + 5, cell);
}

/// Routine 0x8b1dc..0x8b2d8: complete a pending turn along either axis.
/// `vertical` chooses the Y target (0x8b264/0x8b26a); the cache byte
/// belongs to the axis of the old direction.
pub fn complete_turn(
    m: &mut Machine,
    p: &Program,
    t: u32,
    mut y: u32,
    mut x: u32,
    vertical: bool,
) -> (u32, u32) {
    let r = &mut m.ram;
    let old_vertical = r.b(t + DIRECTION) & 1 != 0;
    let cell = if old_vertical {
        (y >> 19) as u8
    } else {
        ((x >> 16) as u16).wrapping_neg().wrapping_shr(3) as u8
    };
    r.set_b(t + if old_vertical { 88 } else { 89 }, cell);
    let (target_field, vector_field, position) = if vertical {
        (TARGET_Y, VECTOR_Y, y)
    } else {
        (TARGET_X, VECTOR_X, x)
    };
    let target = r.w(t + target_field) as i16;
    let current = (position >> 16) as i16;
    let negative = (r.w(t + vector_field) as i16) < 0;
    let reached = if vertical == negative {
        current <= target
    } else {
        current >= target
    };
    if reached {
        if vertical {
            y = u32::from(target as u16) << 16;
        } else {
            x = u32::from(target as u16) << 16;
        }
        r.set_w(t + target_field, 1024);
        r.set_b(t + if vertical { 89 } else { 88 }, 0);
        let direction = r.b(t + SAVED_DIRECTION);
        r.set_b(t + DIRECTION, direction);
        r.set_l(
            t + VECTOR_Y,
            p.l(if vertical { 0x8b254 } else { 0x8b1cc } + u32::from(direction) * 4),
        );
    }
    y &= 0xffffff;
    remember_turn(m, p, t, false);
    (y, x)
}

/// Task cell cache bytes and current map level (inferred).
const CELL_Y: u32 = 88;
const CELL_X: u32 = 89;

/// Routine 0x89fde..0x8a3e4: inspect the three possible exits of a new cell.
/// A pending turn completes before inspecting the map. `None` means the
/// caller continues at 0x8b3d2; `Some` continues at 0x8a3e4.
pub fn navigation_exits(
    m: &mut Machine,
    p: &Program,
    t: u32,
    y: u32,
    mut x: u32,
) -> (u32, u32, Option<u16>) {
    m.residue.d[1] = (x & 0xffff) << 16 | u32::from(((x >> 16) as u16).wrapping_neg());
    let vertical = m.ram.b(t + DIRECTION) & 1 != 0;
    let cell = if vertical {
        (y >> 19) as u8
    } else {
        (((x >> 16) as u16).wrapping_neg() >> 3) as u8
    };
    // 0x89ffa/0x8a22a retain the high word while loading the cell coordinate.
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000)
        | u32::from(if vertical {
            (y >> 16) as u16 >> 3
        } else {
            ((x >> 16) as u16).wrapping_neg() >> 3
        });
    if matches!(m.ram.w(t + MOTION), 4 | 8) {
        return (y, x, None);
    }
    for (field, axis) in [(TARGET_Y, true), (TARGET_X, false)] {
        if m.ram.w(t + field) != 1024 {
            let (y, x) = complete_turn(m, p, t, y, x, axis);
            return (y, x, None);
        }
    }
    let cache = if vertical { CELL_Y } else { CELL_X };
    if m.ram.b(t + cache) == cell {
        return (y, x, None);
    }
    m.ram.set_b(t + cache, cell);
    let direction = m.ram.b(t + DIRECTION);
    if !vertical && direction & 2 == 0 {
        while (x >> 16) as u16 == m.ram.w(t + X) {
            x = x.wrapping_add(32768);
            m.residue.d[1] = ((x & 0xffff) << 16) | u32::from(((x >> 16) as u16).wrapping_neg());
            let cell = (((x >> 16) as u16).wrapping_neg() >> 3) as u8;
            m.ram.set_b(t + CELL_X, cell);
        }
    }
    if !vertical && direction & 2 == 0 {
        m.residue.d[7] = x.rotate_left(16);
    }
    let row = (y >> 16) as u16;
    let col = ((x >> 16) as u16).wrapping_neg();
    let address =
        |row: u16, col: u16| MAP + u32::from(((col & 1016) << 2).wrapping_add((row >> 3) & 31));
    let r = &m.ram;
    let level = r.b(t + LEVEL);
    let mut permits = |tile: u8, table: u32| {
        if tile != 0 {
            m.residue.d[7] &= 0xffff;
        }
        tile != 0 && p.b(table + u32::from(tile >> 3)) & (1 << (r.b(t + STATE) & 7)) != 0
    };
    let mut mask = 0;
    if vertical {
        let ahead_row = if direction & 2 == 0 {
            row.wrapping_sub(8)
        } else {
            row.wrapping_add(16)
        };
        let ahead = address(ahead_row, col);
        let side = if direction & 2 == 0 { 1 } else { -1 };
        let mut tile = r.b(ahead);
        if tile == 0 {
            let neighbor = r.b(ahead.wrapping_add_signed(side));
            if matches!(neighbor & 248, 16 | 24) {
                tile = neighbor;
            }
        }
        let table = if direction & 2 == 0 { 0x8e5ea } else { 0x8e60a };
        if permits(tile, table) {
            let neighbor = r.b(ahead.wrapping_add_signed(side));
            if tile & 7 == level || (matches!(neighbor & 248, 16 | 24) && neighbor & 7 == level) {
                mask |= 1 << if direction & 2 == 0 { 1 } else { 0 };
            }
        }
        let side_row = if direction & 2 == 0 {
            row
        } else {
            row.wrapping_add(8)
        };
        let left_address = address(side_row, col.wrapping_sub(8));
        let tile = r.b(left_address);
        if permits(tile, 0x8e5aa)
            && (tile & 7 == level
                || ((tile & 7) as i8 > level as i8 && r.b(left_address - 32) & 248 == 16))
        {
            mask |= 8;
        }
        let tile = r.b(address(side_row, col.wrapping_add(8)));
        if permits(tile, 0x8e5ca) && tile & 7 == level {
            mask |= 4;
        }
    } else {
        let ahead_col = if direction & 2 == 0 {
            col.wrapping_sub(8)
        } else {
            col.wrapping_add(16)
        };
        let tile = r.b(address(row, ahead_col));
        let table = if direction & 2 == 0 { 0x8e5aa } else { 0x8e5ca };
        if permits(tile, table)
            && (tile & 7 == level || (direction & 2 == 0 && (tile & 7) as i8 > level as i8))
        {
            mask |= 1 << if direction & 2 == 0 { 3 } else { 2 };
        }
        let side_col = if direction & 2 == 0 {
            col
        } else {
            col.wrapping_add(8)
        };
        for (offset, bit) in [(65528u16, 1), (8, 0)] {
            let tile = r.b(address(row.wrapping_add(offset), side_col));
            if permits(tile, 0x8e5ea) && tile & 7 == level {
                mask |= 1 << bit;
            }
        }
    }
    // The third map probe is the final D3 word write on every scan path.
    let last_probe = if vertical {
        address(
            if direction & 2 == 0 {
                row
            } else {
                row.wrapping_add(8)
            },
            col.wrapping_add(8),
        )
    } else {
        address(
            row.wrapping_add(8),
            if direction & 2 == 0 {
                col
            } else {
                col.wrapping_add(8)
            },
        )
    };
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from((last_probe - MAP) as u16);
    if r.b(last_probe) != 0 {
        // 0x8a116/0x8a206/0x8a31e/0x8a3cc: MOVE.B of the ghost state.
        m.residue.d[3] = (m.residue.d[3] & 0xffffff00) | u32::from(r.b(t + STATE));
    }
    (y, x, Some(mask))
}

/// Routine 0x8ae10..0x8afbc: frame-selected escape preferences (inferred).
/// The table supplies bit numbers 16..19: BSET followed by SWAP tests
/// whether the exit mask contains only the mapped direction.
pub fn escape_direction(
    m: &mut Machine,
    p: &Program,
    t: u32,
    mask: u16,
    dy: i16,
    dx: i16,
) -> Option<u8> {
    let r = &mut m.ram;
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(r.w(FRAME) & 28); // 0x8ae10/0x8ae16.
    let entry = p.l(0x8adec + u32::from(r.w(FRAME) & 28));
    if entry == 0x8a63c {
        return None;
    }
    let mut horizontal = dy.wrapping_abs() < dx.wrapping_abs();
    let special = (104..=144).contains(&r.w(t + Y)) && r.b(0x406eee) & 1 == 0;
    if special {
        horizontal = true;
    }
    if entry == 0x8ae4a {
        // 0x8abfc and 0x8acf4 bypass the dominant-axis comparison.
        return preferred_direction(mask, dy, dx, horizontal, r.b(0x406eef) & 1 != 0);
    }
    if entry == 0x8ae74 {
        horizontal = true;
    }
    if entry == 0x8af18 {
        horizontal = false;
    }
    let table = if horizontal { 0x8ae0c } else { 0x8af14 };
    let bit = p.b(table + u32::from(r.b(t + DIRECTION)));
    m.residue.d[3] = (u32::from(bit) | (1u32 << (bit & 31))).rotate_left(16); // BSET D3,D3; SWAP.
    if mask == ((1u32 << (bit & 31)).rotate_left(16) as u16) {
        r.set_b(t + REVERSE, 255);
    }
    let v = if dy > 0 { 1 } else { 0 };
    let h = if dx > 0 { 3 } else { 2 };
    let order = if horizontal {
        [h, v, v ^ 1, h ^ 1]
    } else {
        [v, h, h ^ 1, v ^ 1]
    };
    order.into_iter().find(|bit| mask & (1 << bit) != 0)
}

/// Routine 0x8abfc/0x8acf4: target preferences with an already selected axis.
fn preferred_direction(
    mask: u16,
    dy: i16,
    dx: i16,
    horizontal: bool,
    alternate: bool,
) -> Option<u8> {
    let v = if dy > 0 { 0 } else { 1 };
    let h = if dx > 0 { 2 } else { 3 };
    let mut order = if horizontal {
        [h, v, h ^ 1, v ^ 1]
    } else {
        [v, h, h ^ 1, v ^ 1]
    };
    if dy > 0 && dx <= 0 {
        order.swap(2, 3);
    }
    if alternate {
        order.swap(2, 3);
    }
    order.into_iter().find(|bit| mask & (1 << bit) != 0)
}

/// Routine 0x8affe..0x8b094, then 0x89fb6..0x89fde: reverse motion.
/// The intermediate coordinate additions at 0x8b07e/0x8b088 are discarded
/// by the reload at 0x89fb6. Displacements come from the original ROM tables.
pub fn reverse_movement(m: &mut Machine, p: &Program, t: u32, y: u32, x: u32) -> (u32, u32) {
    let r = &mut m.ram;
    r.set_b(t + DEAD_END, 0);
    let direction = u32::from(r.b(t + DIRECTION));
    m.residue.d[7] = direction; // 0x8b002 MOVEQ before the byte load.
    r.set_b(t + DIRECTION, p.b(0x8afbe + direction));
    r.set_b(t + SAVED_DIRECTION, p.b(0x8afbe + direction));
    r.set_b(t + TURN_TARGET, p.b(0x8afc2 + direction));
    if r.b(t + STATE) != 2 {
        r.set_w(t + CODE, r.w(t + CODE) & 240);
        r.set_b(t + CODE_BYTE, r.b(t + CODE_BYTE) | p.b(0x8afc6 + direction));
    }
    r.set_b(t + TURN_MIN, 0);
    r.set_b(t + SLOW, (r.w(t + VECTOR_Y) | r.w(t + VECTOR_X)) as u8);
    r.set_w(t + VECTOR_Y, r.w(t + VECTOR_Y).wrapping_neg());
    r.set_w(t + VECTOR_X, r.w(t + VECTOR_X).wrapping_neg());
    if direction & 1 == 0 {
        r.set_w(t + TARGET_X, (x >> 16) as u16 & !7);
    } else {
        let target =
            ((y >> 16) as u16 & 248).wrapping_add(if direction == 1 { 8 } else { 0 }) & 255;
        r.set_w(t + TARGET_Y, target);
    }
    m.residue.d[3] = p.l(0x8b0b8 + direction * 4); // Final MOVE.L at 0x8b090.
    let y = r.l(t + Y).wrapping_add(p.l(0x8b0a8 + direction * 4)) & 0xffffff;
    let x = r
        .l(t + X)
        .wrapping_sub(p.l(0x8b0b8 + direction * 4))
        .wrapping_neg()
        & 0x1ffffff;
    let x = x.wrapping_neg();
    r.set_l(NEXT_Y, y);
    r.set_l(NEXT_X, x);
    (y, x)
}

/// Routine 0x8afca..0x8affa: clear distance history after exhausting exits.
/// Returns true when 0x8affe must reverse movement.
pub fn exhausted_exits(m: &mut Machine, p: &Program, t: u32) -> bool {
    let r = &mut m.ram;
    r.set_w(t + DISTANCE_TIMER, 0);
    r.set_w(t + BEST_DISTANCE, 32767);
    r.set_l(t + HISTORY, 0);
    r.set_w(t + HISTORY_END, 0);
    if r.b(t + DEAD_END) != 0 {
        return true;
    }
    r.set_b(t + SEARCH_MODE, r.b(t + SEARCH_MODE).wrapping_add(2));
    if r.b(t + TILE_KIND) != 224 {
        r.set_b(t + DEAD_END, 1);
    }
    r.set_b(t + SAVED_DIRECTION, r.b(t + DIRECTION));
    remember_turn(m, p, t, true);
    false
}

/// Continuations of the target-selection block, before exit preferences.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SteeringTarget {
    /// Routine 0x8a63c: use frame-derived coordinates.
    Frame,
    /// Routine 0x8affe: reverse immediately.
    Reverse,
    /// Routine 0x8a7a0: select another ghost.
    Ghost,
    /// Routine 0x8a552: dispatch by kind with the selected player in A0.
    Player(u32),
    /// Routine 0x8aa3a: compare distance, then prefer the target.
    Compare(i16, i16),
    /// Routine 0x8abf6: home approach preferences.
    Home(i16, i16),
    /// Routine 0x8ae10: escape preferences.
    Escape(i16, i16),
}

/// Global mode/target words and per-object transition cooldown (inferred).
const CHASE: u32 = 0x406f89;
const FRIGHT_TIME: u32 = 0x406f90;
const TRANSITION_COOLDOWN: u32 = 86;
/// Scatter coordinates indexed by ghost kind (inferred).
const SCATTER_TARGETS: u32 = 0x406f64;

/// Routine 0x8a3e4..0x8a6ae: restore state and select a steering target.
/// Coordinate deltas retain word wrapping and the asymmetric signs of
/// the original: target Y minus ghost Y, ghost X minus target X.
pub fn steering_target(m: &mut Machine, p: &Program, t: u32, y: u32, x: u32) -> SteeringTarget {
    m.residue.d[1] = (m.residue.d[1] & 0xffff) | ((x & 0xffff) << 16);
    use SteeringTarget::*;
    let r = &mut m.ram;
    for field in [SEARCH_MODE, TRANSITION_COOLDOWN] {
        let value = r.b(t + field).wrapping_sub(1);
        r.set_b(t + field, if value as i8 >= 0 { value } else { 0 });
    }
    if (r.w(UNKNOWN_406FDC) as i16) < -1200 && r.b(t + SEARCH_MODE) == 0 {
        let speed = r.w(t + SPEED).wrapping_add(1);
        r.set_w(t + SPEED, if speed as i16 > 496 { 496 } else { speed });
    }
    if r.b(t + TILE_KIND) == 224 {
        r.set_b(t + REVERSE, 0);
    }
    let can_reverse = |r: &ncv2_core::Ram| {
        (r.w(t + MOTION) == 0 || r.b(t + SEARCH_MODE) == 0) && r.b(t + TRANSITION_COOLDOWN) == 0
    };
    if r.b(t + STATE) == 1 {
        if r.w(FRIGHT_TIME) != 0 {
            if r.b(t + REVERSE) as i8 > 0 && can_reverse(r) {
                r.set_b(t + REVERSE, 0);
                if r.b(t + TILE_KIND) != 224 {
                    return Reverse;
                }
            }
            return Frame;
        }
        r.set_b(t + STATE, r.b(t + SAVED_STATE));
        let kind = r.w(t + KIND);
        let kind = if kind as i16 >= 32 {
            kind.wrapping_sub(32)
        } else {
            kind
        };
        let colour = p.b(r.l(PALETTES) + u32::from((kind >> 2).wrapping_add(2)));
        r.set_b(t + COLOUR_BYTE, colour);
        r.set_b(t + REVERSE, 0);
        r.set_b(t + SEARCH_MODE, 0);
        r.set_l(t + DISTANCE_TIMER, 0);
        r.set_l(t + HISTORY, 0);
        r.set_w(t + HISTORY_END, 0);
        r.set_w(t + BEST_DISTANCE, 32767);
        if r.b(t + STATE) == 3 {
            r.set_b(t + STATE, 0);
        }
    }
    let dy = |r: &ncv2_core::Ram, target: u32| r.w(target).wrapping_sub((y >> 16) as u16) as i16;
    let dx = |r: &ncv2_core::Ram, target: u32| ((x >> 16) as u16).wrapping_sub(r.w(target)) as i16;
    if r.b(t + STATE) == 2 {
        let dy = dy(r, HOME_Y);
        let dx = dx(r, HOME_X);
        if dy.wrapping_abs() <= 24 && dx.wrapping_abs() <= 16 {
            r.set_b(t + REVERSE, 0);
            r.set_w(t + DISTANCE_TIMER, 0);
            return Compare(dy, dx);
        }
        if r.b(t + REVERSE) as i8 > 0 {
            r.set_w(t + DISTANCE_TIMER, 0);
            r.set_w(t + BEST_DISTANCE, 32767);
            if can_reverse(r) {
                r.set_b(t + REVERSE, 0);
                if dx.wrapping_abs() <= 12 {
                    return Home(dy, dx);
                }
                if r.b(t + TILE_KIND) != 224 {
                    return Reverse;
                }
            }
            return Escape(dy, dx);
        }
        if (r.b(t + REVERSE) as i8) < 0 {
            r.set_w(t + DISTANCE_TIMER, 0);
            r.set_w(t + BEST_DISTANCE, 32767);
            if r.w(t + MOTION) == 0 {
                r.set_b(t + REVERSE, 0);
                return Escape(dy, dx);
            }
        }
        if (104..=144).contains(&r.w(t + Y)) && r.b(FRAME + 1) & 1 != 0 {
            return Escape(dy, dx);
        }
        return Home(dy, dx);
    }
    let state = r.b(t + STATE);
    if state != r.b(t + SAVED_STATE) {
        r.set_b(t + STATE, r.b(t + SAVED_STATE));
        r.set_b(t + SAVED_STATE, state);
        r.set_w(t + DISTANCE_TIMER, 0);
        r.set_w(t + BEST_DISTANCE, 32767);
    }
    if r.b(t + TILE_KIND) != 224 && r.w(UNKNOWN_406FDC) as i16 <= -900 {
        m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(r.w(FRAME) & 3); // 0x8a4f8/0x8a4fe.
    }
    if r.b(t + TILE_KIND) == 224 || ((r.w(UNKNOWN_406FDC) as i16) <= -900 && r.w(FRAME) & 3 == 0) {
        return Frame;
    }
    if r.w(t + KIND) == 16 {
        return Ghost;
    }
    if r.b(CHASE) == 0 && r.b(t + STATE) != 3 {
        let target = SCATTER_TARGETS + u32::from(r.w(t + KIND) & 28);
        return Compare(dy(r, target), dx(r, target + 2));
    }
    let mut slot = u32::from(r.b(t + PLAYER_SLOT));
    if r.l(PLAYERS + slot) == 0 {
        slot ^= 4;
    }
    let player = r.l(PLAYERS + slot);
    if player == 0 {
        return Frame;
    }
    let alternate = r.l(PLAYERS + slot + 8);
    Player(if alternate == 0 { player } else { alternate })
}

/// Routine 0x8aa3a..0x8aae4: distance timeout and reversal policy.
/// Returns an immediate escape/reverse continuation, or `Compare` to
/// continue at 0x8aae4 with the same target deltas.
pub fn compare_target_distance(m: &mut Machine, t: u32, dy: i16, dx: i16) -> SteeringTarget {
    use SteeringTarget::*;
    let r = &mut m.ram;
    let distance = (i32::from(dy).wrapping_mul(i32::from(dy)) as u32)
        .wrapping_add(i32::from(dx).wrapping_mul(i32::from(dx)) as u32)
        >> 6;
    if (distance as u16) < r.w(t + BEST_DISTANCE) {
        r.set_w(t + DISTANCE_TIMER, 0);
        r.set_w(t + BEST_DISTANCE, distance as u16);
    } else {
        let timer = r.w(t + DISTANCE_TIMER).wrapping_add(1);
        r.set_w(t + DISTANCE_TIMER, timer);
        if timer as i16 >= 37 {
            if r.w(t + BEST_DISTANCE) as i16 > 2 {
                if r.b(t + REVERSE) == 0 && (r.b(CHASE) != 0 || r.b(t + STATE) == 3) {
                    r.set_b(t + REVERSE, 255);
                }
                r.set_w(t + BEST_DISTANCE, 32767);
            }
            r.set_w(t + DISTANCE_TIMER, 0);
        }
    }
    let reverse = r.b(t + REVERSE) as i8;
    if reverse > 0 {
        if (r.w(t + MOTION) == 0 || r.b(t + SEARCH_MODE) == 0) && r.b(t + TRANSITION_COOLDOWN) == 0
        {
            r.set_b(t + REVERSE, 0);
            r.set_w(t + DISTANCE_TIMER, 0);
            if r.b(t + TILE_KIND) != 224 {
                return Reverse;
            }
        }
    } else if reverse < 0 {
        if r.b(CHASE) != 0 {
            let count = r.b(t + SEARCH_MODE).wrapping_sub(1);
            r.set_b(t + SEARCH_MODE, if count as i8 >= 0 { count } else { 0 });
        }
        r.set_b(t + REVERSE, 0);
        r.set_w(t + DISTANCE_TIMER, 0);
        return Escape(dy, dx);
    }
    Compare(dy, dx)
}

/// Result of the player-kind dispatch, before target-distance comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerGoal {
    /// Routine 0x8aa3a.
    Compare(i16, i16),
    /// Routine 0x8d392: begin the dash animation (inferred).
    Dash,
}

/// Routine 0x8a552 and its targets 0x8a6b6, 0x8a76e, 0x8a8a2,
/// 0x8a8d8, 0x8a94c, 0x8a990: choose a kind-specific player target.
pub fn player_goal(
    m: &mut Machine,
    p: &Program,
    t: u32,
    player: u32,
    y: u32,
    x: u32,
) -> PlayerGoal {
    let r = &mut m.ram;
    let mut entry = p.l(0x8a554 + u32::from(r.w(t + KIND)));
    let row = (y >> 16) as u16;
    let column = (x >> 16) as u16;
    if entry == 0x8a6b6 {
        let distance = column.wrapping_sub(r.w(player + X)) as i16;
        let direction = r.b(t + DIRECTION);
        if r.w(UNKNOWN_406F94) == 0
            && direction & 1 != 0
            && r.w(t + MOTION) == 0
            && (31..226).contains(&r.w(t + Y))
            && distance.wrapping_abs() <= 36
        {
            let mask = if distance == 0 { 1 } else { 7 };
            m.residue.d[7] = u32::from(mask); // 0x8a700/0x8a704 use MOVEQ.
            if r.w(FRAME).wrapping_add(7) & mask == 0 && direction < 4 {
                let delta = i32::from(p.b(0x8a6b2 + u32::from(direction)) as i8);
                m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(delta as u16); // 0x8a722/0x8a726.
                let offset = (((column.wrapping_neg() & !7) << 2).wrapping_add(row >> 3)) as i16;
                let cell = MAP.wrapping_add_signed(i32::from(offset));
                if (0..4).all(|n| r.b(cell.wrapping_add_signed(delta * n)) != 0) {
                    r.set_w(t + MOTION, 20);
                    return PlayerGoal::Dash;
                }
            }
        }
        entry = 0x8a76e;
    }
    let primary = || {
        (
            r.w(player + Y).wrapping_sub(row) as i16,
            column.wrapping_sub(r.w(player + X)) as i16,
        )
    };
    let (dy, dx) = match entry {
        0x8a76e => primary(),
        0x8a8a2 => {
            let offset = u32::from(r.b(player + DIRECTION).wrapping_mul(4) as i8 as u16);
            let offset = p.l(0x8a892u32.wrapping_add_signed(i32::from(offset as i16)));
            let target_y = (offset as u16).wrapping_add(r.w(player + Y));
            // ADD.W before SWAP also adds its carry into the low half only.
            let packed = (offset & 0xffff0000) | u32::from(target_y);
            let target_x = (packed.rotate_left(16) as u16).wrapping_add(r.w(player + X));
            m.residue.d[3] = (u32::from(target_y) << 16) | u32::from(target_x); // 0x8a8b0..0x8a8c8.
            (
                target_y.wrapping_sub(row) as i16,
                column.wrapping_sub(target_x) as i16,
            )
        }
        0x8a8d8 if r.w(SPECIAL_BLOCK) == 0 => (
            r.w(HOME_Y).wrapping_sub(row) as i16,
            column.wrapping_sub(r.w(HOME_X)) as i16,
        ),
        0x8a8d8 | 0x8a94c => {
            let ghost = r.l(FIRST_GHOST);
            let target_y = r.w(player + Y).wrapping_mul(2).wrapping_sub(r.w(ghost + Y));
            let target_x = r.w(player + X).wrapping_mul(2).wrapping_sub(r.w(ghost + X));
            (
                target_y.wrapping_sub(row) as i16,
                column.wrapping_sub(target_x) as i16,
            )
        }
        0x8a990 => {
            let (dy, dx) = primary();
            let mut a = (dy as u16) << 8;
            for _ in 0..8 {
                let (sum, carry) = a.overflowing_add(dy as u16);
                a = sum.wrapping_add(if carry { dy as u16 } else { 0 });
            }
            let mut b = (dx as u16) << 8;
            for _ in 0..8 {
                let (sum, carry) = b.overflowing_add(b);
                b = sum.wrapping_add(if carry { dx as u16 } else { 0 });
            }
            m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(a.wrapping_add(b)); // 0x8a9a6..0x8aa0e.
            if a.wrapping_add(b) as i16 >= 64 {
                (dy, dx)
            } else {
                (
                    r.w(RETREAT_Y).wrapping_sub(row) as i16,
                    column.wrapping_sub(r.w(RETREAT_X)) as i16,
                )
            }
        }
        _ => unreachable!("valid ghost kind target {entry:x}"),
    };
    PlayerGoal::Compare(dy, dx)
}

/// Routine 0x8a7a0..0x8a88e: fifth ghost chooses a linked ghost to pursue.
/// Empty or ineligible slots return to the frame-derived target.
pub fn ghost_goal(m: &mut Machine, p: &Program, t: u32, y: u32, x: u32) -> Option<(i16, i16)> {
    if m.ram.b(t + STATE) != 1 {
        let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
            p.b(0x1481e + i as u32)
        }));
        if ncv2_core::sound::channel_state(&m.ram, &channels, 345) & 0x8000 == 0
            && m.ram.w(PHASE) == 0
        {
            crate::ghost_sprite::sound(m, p, 345, 0);
        }
    }
    let r = &mut m.ram;
    let mut active = r.w(ACTIVE_GHOSTS);
    for slot in 0..4 {
        let list = p.l(0x8a790 + slot * 4);
        m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(active & 15); // 0x8a7ee and repeated probes.
        if active & 15 != 0 {
            let ghost = r.l(list);
            if (r.w(ghost + KIND) as i16) < 16 {
                r.set_w(t + GHOST_DELTA, t.wrapping_sub(ghost) as u16);
                r.set_w(SELECTED_KIND, r.w(ghost + KIND));
                let offset = i32::from(r.b(ghost + DIRECTION).wrapping_mul(4) as i8);
                let packed = p.l(0x8a892u32.wrapping_add_signed(offset));
                let target_y = (packed as u16).wrapping_add(r.w(ghost + Y));
                let target_x = (packed >> 16) as u16;
                let target_x = target_x.wrapping_add(r.w(ghost + X));
                m.residue.d[3] = (u32::from(target_y) << 16) | u32::from(target_x); // 0x8a866..0x8a882.
                return Some((
                    target_y.wrapping_sub((y >> 16) as u16) as i16,
                    ((x >> 16) as u16).wrapping_sub(target_x) as i16,
                ));
            }
        }
        active >>= 4;
    }
    None
}

/// Routine 0x8a63c..0x8a680: frame-derived target and its scratch words.
pub fn frame_goal(m: &mut Machine, t: u32, y: u32, x: u32, exits: u16) -> Option<(i16, i16)> {
    if exits == 0 {
        return None;
    }
    let r = &mut m.ram;
    let value = r.w(FRAME).wrapping_sub(r.w(t + KIND));
    let target_x = value as i8 as i16 as u16;
    let target_y = value >> 8;
    r.set_w(FRAME_TARGET_X, target_x);
    r.set_w(FRAME_TARGET_Y, target_y);
    Some((
        target_y.wrapping_sub((y >> 16) as u16) as i16,
        ((x >> 16) as u16).wrapping_sub(target_x) as i16,
    ))
}

/// Routine 0x8d692: recover from an interrupted special animation.
pub fn special_frightened(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_b(t + SEARCH_MODE, r.b(t + SEARCH_MODE).wrapping_add(1));
    r.set_w(t + OFFSET_Y, 16);
    r.set_w(t + OFFSET_X, 25);
    r.set_w(
        t + CODE,
        if r.b(t + DIRECTION) & 2 == 0 {
            193
        } else {
            199
        },
    );
    r.set_b(t + COLOUR_BYTE, p.b(r.l(PALETTES) + 6));
    let state = r.b(t + STATE);
    r.set_b(t + SAVED_STATE, if state < 5 { state } else { 0 });
    r.set_b(t + STATE, 1);
    r.set_w(t + MOTION, 0);
    r.set_l(t + HANDLER, 0x898cc);
    crate::ghost_sprite::contacts(m, p, t);
}

/// Routine 0x8d392..0x8d400: enter the dash's first animation record.
/// The two fixed initial records have nonzero sprite bytes. Sentinel
/// processing is part of the later 0x8d3bc handler.
pub fn begin_dash(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_b(t + SEARCH_MODE, r.b(t + SEARCH_MODE).wrapping_add(3));
    let stream = if r.b(t + DIRECTION) & 2 == 0 {
        0x8d878
    } else {
        0x8d8a4
    };
    r.set_l(t + ANIMATION_X, stream);
    r.set_l(t + HANDLER, 0x8d3bc);
    r.set_b(t + ANIMATION_DELAY, 0);
    match r.w(PHASE) {
        8 => return,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            return;
        }
        _ => (),
    }
    if r.b(t + SAVED_STATE) == 1 {
        special_frightened(m, p, t);
        return;
    }
    let r = &mut m.ram;
    r.set_b(t + CODE_BYTE, p.b(stream));
    r.set_b(t + OFFSET_Y + 1, p.b(stream + 1));
    r.set_b(t + OFFSET_X + 1, p.b(stream + 2));
    r.set_b(t + ANIMATION_DELAY, p.b(stream + 3));
    r.set_l(t + ANIMATION_X, stream + 4);
    crate::ghost_sprite::contacts(m, p, t);
}

/// Routine 0x8e01e..0x8e0ac: enter the first horizontal special record.
/// The fixed initial record is nonzero; the sentinel belongs to 0x8e040.
pub fn begin_horizontal_special(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_l(t + Y, 124 << 16);
    r.set_l(t + CONTINUATION, 0x8e2da);
    r.set_b(t + ANIMATION_DELAY, 0);
    r.set_b(t + ANIMATION_LIMIT, 15);
    r.set_l(t + HANDLER, 0x8e040);
    match r.w(PHASE) {
        8 => return,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            return;
        }
        4 => {
            begin_round_end(m, p, t);
            return;
        }
        _ => (),
    }
    if r.b(t + SAVED_STATE) == 1 {
        special_frightened(m, p, t);
        return;
    }
    let r = &mut m.ram;
    r.set_b(t + ANIMATION_LIMIT, 14);
    r.set_b(t + CODE_BYTE, p.b(0x8e2da));
    r.set_b(t + ANIMATION_DELAY, p.b(0x8e2db));
    r.set_b(t + OFFSET_X + 1, p.b(0x8e2dc));
    r.set_l(t + CONTINUATION, 0x8e2dd);
    crate::ghost_sprite::contacts(m, p, t);
}

/// Routine 0x8dd38..0x8de6a: copy a player's motion and create its marker.
/// Exhausting all task blocks follows task::overflow and is unverified.
pub fn begin_vertical_special(m: &mut Machine, p: &Program, t: u32, player: u32) {
    let r = &mut m.ram;
    r.set_w(COPIED_PLAYER_ACTIVE, 1);
    r.set_w(t + Y + 2, 0);
    r.set_w(t + X + 2, 0);
    r.set_w(COPIED_PLAYER_Y, r.w(player + Y));
    r.set_w(COPIED_PLAYER_X, r.w(player + X));
    r.set_b(COPIED_PLAYER_LEVEL, r.b(player + LEVEL));
    let direction = r.b(player + DIRECTION);
    r.set_b(t + DIRECTION, direction);
    r.set_b(t + SAVED_DIRECTION, direction);
    r.set_l(t + VECTOR_Y, r.l(player + VECTOR_Y));
    for field in [TRANSITION_Y, TRANSITION_X, MOTION, HISTORY_END] {
        r.set_w(t + field, 0);
    }
    for field in [TARGET_Y, TARGET_X] {
        r.set_w(t + field, 1024);
    }
    for field in [REVERSE, DISTANCE_TIMER, HISTORY] {
        r.set_l(t + field, 0);
    }
    r.set_w(t + OFFSET_X, 25);
    let stream = if direction & 2 == 0 { 0x8df3c } else { 0x8dfad };
    r.set_l(t + CONTINUATION, stream);
    r.set_l(t + HANDLER, 0x8de4a);
    r.set_b(t + ANIMATION_DELAY, 0);
    let Some(child) = crate::task::spawn(m, p, t, 3, 0x8de74, 0x8de36) else {
        return;
    };
    let r = &mut m.ram;
    r.set_l(child + ANIMATION_X, player);
    r.set_w(child + ANIMATION, 120);
    for (field, value) in [
        (OFFSET_Y, 8),
        (OFFSET_X, 4),
        (VISIBLE, 8),
        (ATTRIBUTES, 1),
        (COLOUR, r.w(t + COLOUR)),
        (ANIMATION_LIMIT, 0),
        (Y, r.w(COPIED_PLAYER_Y)),
        (X, r.w(COPIED_PLAYER_X)),
        (CODE, 159),
    ] {
        r.set_w(child + field, value);
    }
    r.set_b(t + CODE_BYTE, p.b(stream));
    r.set_b(t + ANIMATION_DELAY, p.b(stream + 1));
    r.set_b(t + OFFSET_X + 1, p.b(stream + 2));
    r.set_l(t + CONTINUATION, stream + 3);
    crate::ghost_sprite::contacts(m, p, t);
}

/// Routine 0x8ccee..0x8cdc0: enter the combined-ghost approach.
/// This entry clears both completion flags; its first movement tick cannot
/// reach the later handler's completion branch from the collision window.
pub fn begin_combination(m: &mut Machine, p: &Program, t: u32, other: u32) {
    let r = &mut m.ram;
    r.set_w(SELECTED_KIND, 65535);
    r.set_b(t + COMBINATION_FLAG, 255);
    r.set_l(t + HANDLER, 0x8cd1a);
    r.set_w(t + TRANSITION_Y, r.w(other + Y));
    r.set_w(t + TRANSITION_X, r.w(other + X));
    r.set_w(t + SPEED, 768);
    r.set_w(t + ANIMATION_DELAY, 0);
    match r.w(PHASE) {
        8 => return,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            return;
        }
        _ => (),
    }
    let r = &mut m.ram;
    let delta = r.w(t + Y).wrapping_sub(r.w(t + TRANSITION_Y)) as i16;
    r.set_w(
        t + Y,
        r.w(t + Y).wrapping_add(if delta < 0 {
            1
        } else if delta > 0 {
            65535
        } else {
            0
        }),
    );
    r.set_l(t + X, r.l(t + X).wrapping_add(768 << 8));
    r.set_w(t + SPEED, 681);
    if r.w(t + X).wrapping_sub(r.w(t + TRANSITION_X)) as i16 >= 24 {
        r.set_b(t + ANIMATION_DELAY, r.b(t + ANIMATION_DELAY) | 1);
        r.set_w(t + SPEED, 0);
    }
    if r.b(FRAME_FLAGS) & 1 != 0 {
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(r.w(t + CODE));
        let bank = r.w(t + CODE) & 240;
        if bank != 128 {
            let frame = (r.w(t + CODE) ^ bank).wrapping_sub(1) as i16;
            if frame < 0 {
                m.residue.d[1] = 0;
            }
            let frame = if frame < 0 { 11 } else { frame as u16 };
            r.set_w(t + CODE, bank | frame);
            m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(frame);
            if frame == 4 {
                r.set_b(t + ANIMATION_DELAY, r.b(t + ANIMATION_DELAY) | 2);
                r.set_w(t + CODE, 131);
            }
        }
    }
}

/// Routine 0x89a30..0x89d5a: per-kind actions before movement state.
/// Returns true when a special entry consumes this handler invocation.
pub fn kind_action(m: &mut Machine, p: &Program, t: u32) -> bool {
    let r = &mut m.ram;
    if r.w(t + MOTION) >= 20 {
        r.set_w(t + MOTION, 0);
    }
    if r.w(UNKNOWN_406F94) != 0 {
        return false;
    }
    match p.l(0x89a52 + u32::from(r.w(t + KIND))) {
        0x89c8e => {
            if r.w(t + KIND) != 16 {
                return false;
            }
            let other = t.wrapping_add_signed(-i32::from(r.w(t + GHOST_DELTA) as i16));
            if other == t {
                return false;
            }
            let near = |delta: u16| delta.wrapping_add(6) < 12;
            if !near(r.w(t + Y).wrapping_sub(r.w(other + Y)))
                || !near(
                    r.w(t + X)
                        .wrapping_add(r.w(t + OFFSET_X))
                        .wrapping_sub(r.w(other + X))
                        .wrapping_sub(r.w(other + OFFSET_X)),
                )
                || r.b(t + TILE_KIND) == 224
                || r.l(other + HANDLER) != 0x898cc
                || r.b(other + STATE) == 2
                || r.w(other + MOTION) == 16
            {
                return false;
            }
            let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
                p.b(0x1481e + i as u32)
            }));
            ncv2_core::sound::stop(&mut m.ram, &channels, 345);
            crate::ghost_sprite::sound(m, p, 371, 1);
            let r = &mut m.ram;
            if r.w(other + CODE) as i16 >= 160 {
                r.set_w(other + CODE, 100);
            }
            r.set_l(other + SAVED_MOVEMENT, r.l(other + HANDLER));
            r.set_b(other + COMBINATION_FLAG, 255);
            r.set_w(other + COPIED_CODE, r.w(other + CODE));
            r.set_l(other + HANDLER, 0x8cf5e);
            r.set_w(other + KIND, r.w(other + KIND).wrapping_add(32));
            tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t)
                .expect("ghost descendants");
            begin_combination(m, p, t, other);
            true
        }
        0x89a82 => {
            if r.w(FRAME) & 3 != 0
                || r.b(CHASE) == 0
                || !matches!(r.b(t + STATE), 0 | 3)
                || r.b(t + TILE_KIND) == 224
            {
                return false;
            }
            let mut slot = u32::from(r.b(t + PLAYER_SLOT) as i8 as i16 as u16);
            let mut player = r.l(PLAYERS.wrapping_add_signed(i32::from(slot as i16)));
            if player == 0 {
                slot ^= 4;
                player = r.l(PLAYERS.wrapping_add_signed(i32::from(slot as i16)));
            }
            if player == 0
                || r.w(player + MOTION) != 0
                || r.b(player + DIRECTION) >= 4
                || r.b(player + DIRECTION) & 1 == 0
                || r.w(player + TARGET_Y) != 1024
                || r.w(player + TARGET_X) != 1024
                || r.w(player + TRANSITION_Y) != 0
                || r.w(player + TRANSITION_X) != 0
                || r.w(player + VECTOR_Y).wrapping_add(r.w(player + VECTOR_X)) == 0
                || !(33..224).contains(&r.w(player + Y))
            {
                return false;
            }
            let distance = (r.w(t + Y).wrapping_sub(r.w(player + Y)) as i16).wrapping_abs();
            // 0x89b4c subtracts the ghost's own X, leaving zero X distance.
            if distance <= 64 {
                return false;
            }
            let offset = (r.w(player + Y) >> 3)
                .wrapping_add((r.w(player + X).wrapping_neg() & !7) << 2)
                as i16;
            let cell = MAP.wrapping_add_signed(i32::from(offset));
            let delta = i32::from(r.w(player + VECTOR_Y) as i16);
            m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(delta as u16); // 0x89b66.
            if !(0..4).all(|n| {
                let tile = r.b(cell.wrapping_add_signed(delta * n));
                tile != 0 && p.b(0x89b9e + u32::from(tile >> 3)) != 0
            }) {
                return false;
            }
            m.residue.d[1] = 65535;
            begin_vertical_special(m, p, t, player);
            true
        }
        0x89c2a => {
            if r.w(SPECIAL_BLOCK) != 0
                || r.w(t + MOTION) != 0
                || r.b(CHASE) == 0
                || matches!(r.b(t + STATE), 1 | 2)
                || matches!(r.b(t + TILE_KIND), 224 | 240)
                || r.w(t + X) & 7 != 0
                || r.w(t + Y).wrapping_sub(122) >= 4
            {
                return false;
            }
            begin_horizontal_special(m, p, t);
            true
        }
        0x89bbe => {
            if !placement_due(m, t) {
                return false;
            }
            match reserve_placement(m, p, t) {
                Placement::Rejected => false,
                Placement::Reserved => {
                    begin_placement(m, p, t);
                    true
                }
                Placement::Full => {
                    let (y, x) = (m.residue.d[4], m.residue.d[5]);
                    if let PlayerGoal::Compare(dy, dx) = player_goal(m, p, t, ITEM_MAP, y, x) {
                        steer(
                            m,
                            p,
                            t,
                            y,
                            x,
                            u16::from(m.ram.b(t + DIRECTION) & 3),
                            SteeringTarget::Compare(dy, dx),
                        );
                    }
                    false
                }
            }
        }
        _ => false,
    }
}

/// Routine 0x89bbe..0x89c26: update the item-placement countdown.
/// Returns true when the caller should run the placement attempt.
pub fn placement_due(m: &mut Machine, t: u32) -> bool {
    let r = &mut m.ram;
    if r.w(t + KIND) != 44 {
        return false;
    }
    let timer = r.w(PLACEMENT_TIMER).wrapping_sub(1);
    r.set_w(PLACEMENT_TIMER, timer);
    if timer as i16 <= -60 {
        let count = r.w(PLACEMENT_COUNT).wrapping_sub(1);
        r.set_w(PLACEMENT_COUNT, if count as i16 >= 0 { count } else { 0 });
    }
    let state = r.b(t + STATE);
    if state == 0 && r.w(t + MOTION) != 0 {
        return false;
    }
    matches!(state, 0 | 3)
        && r.b(CHASE) != 0
        && timer as i16 <= 0
        && r.w(PLACEMENT_REMAINING) as i16 > 0
        && r.w(ITEM_COUNT) as i16 > 10
}

/// Routine 0x8d960..0x8d9ec: find an empty maze cell and reserve a record.
/// The result distinguishes a rejected cell, a reserved record and the
/// full-record-pool fallback into the targeting body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// Routine 0x8dcd6.
    Rejected,
    /// Routine 0x8d9ec.
    Reserved,
    /// Routine 0x8a990, with A0 pointing to the item map.
    Full,
}

/// Routine 0x8d960..0x8d9e6: inspect the placement cell and record pool.
pub fn reserve_placement(m: &mut Machine, p: &Program, t: u32) -> Placement {
    let r = &mut m.ram;
    let direction = u32::from(r.b(t + DIRECTION) & 3);
    let y = r.w(t + Y);
    let y = (y & 0xff00) | u16::from((y as u8).wrapping_add(p.b(0x8d958 + direction)));
    let y = y >> 3;
    r.set_b(PLACEMENT_TILE_Y, y as u8);
    let x = r.w(t + X).wrapping_neg();
    let x = (x & 0xff00) | u16::from((x as u8).wrapping_add(p.b(0x8d95c + direction)));
    let x = x & !7;
    r.set_w(PLACEMENT_X, x);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(x << 2);
    let cell = y.wrapping_add(x << 2);
    let address = i32::from(cell as i16);
    if r.b(ITEM_MAP.wrapping_add_signed(address)) == 0 {
        m.residue.d[3] =
            (m.residue.d[3] & 0xffffff00) | u32::from(r.b(MAP.wrapping_add_signed(address))); // 0x8d9a6.
    }
    if r.b(ITEM_MAP.wrapping_add_signed(address)) != 0
        || !(1..8).contains(&r.b(MAP.wrapping_add_signed(address)))
    {
        return Placement::Rejected;
    }
    let record = (0..250u32).find(|n| r.b(ITEM_RECORDS + n * 6) & 128 != 0);
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | record.map_or(65535, |index| 249 - index); // 0x8d9bc/0x8d9cc.
    let Some(record) = record else {
        return Placement::Full;
    };
    r.set_w(PLACEMENT_INDEX, (record + 1) as u16);
    r.set_w(PLACEMENT_CELL, cell);
    r.set_l(PLACEMENT_MAP, ITEM_MAP);
    r.set_l(PLACEMENT_RECORD, ITEM_RECORDS + record * 6);
    Placement::Reserved
}

/// Routine 0x8d9ec..0x8daaa: begin placement's first animation tick.
/// The fixed initial stream at 0x8dd15 starts with a nonzero record.
pub fn begin_placement(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_w(t + CONTINUATION, r.w(t + CODE));
    r.set_l(t + HANDLER, 0x8da06);
    r.set_w(t + X, r.w(t + X).wrapping_add(8));
    r.set_w(t + OFFSET_X, 16);
    match r.w(PHASE) {
        8 => return,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            return;
        }
        4 => {
            begin_round_end(m, p, t);
            return;
        }
        _ => (),
    }
    if r.b(t + SAVED_STATE) == 1 {
        r.set_w(t + X, r.w(t + X).wrapping_sub(8));
        r.set_w(t + OFFSET_X, r.w(t + OFFSET_X).wrapping_add(8));
        special_frightened(m, p, t);
        return;
    }
    let r = &mut m.ram;
    let frame = r.w(t + CODE) & 15;
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(frame);
    if frame != 4 {
        let frame = if frame as i16 > 4 {
            frame.wrapping_sub(1)
        } else {
            frame.wrapping_add(1)
        };
        r.set_w(t + CODE, (r.w(t + CODE) & !15) | frame);
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(frame);
    } else {
        r.set_l(t + ANIMATION_X, 0x8dd17);
        r.set_l(t + HANDLER, 0x8da66);
        r.set_b(t + CODE_BYTE, p.b(0x8dd15));
        r.set_b(t + ANIMATION_DELAY, p.b(0x8dd16));
    }
    crate::ghost_sprite::contacts(m, p, t);
}

/// Routine 0x8b3d2..0x8ba1a: restore state, clip and publish movement.
fn publish_movement(m: &mut Machine, p: &Program, t: u32, y: u32, x: u32) {
    crate::ghost_entry::restore_state(m, p, t);
    let (y, x) = finish_transition(m, p, t, y, x);
    let (y, x) = clip_walls(m, p, t, y, x);
    enter_tile(m, p, t, y, x);
    crate::ghost_sprite::update(m, p, t);
}

/// Routine 0x8a3e4..0x8b3d2: apply target and exit choices, repeating after reversal.
fn steer(
    m: &mut Machine,
    p: &Program,
    t: u32,
    mut y: u32,
    mut x: u32,
    mut exits: u16,
    mut goal: SteeringTarget,
) {
    use SteeringTarget::*;
    loop {
        let chosen = match goal {
            Frame => match frame_goal(m, t, y, x, exits) {
                Some((dy, dx)) => {
                    goal = Compare(dy, dx);
                    continue;
                }
                None => None,
            },
            Ghost => {
                goal = match ghost_goal(m, p, t, y, x) {
                    Some((dy, dx)) => Compare(dy, dx),
                    None => Frame,
                };
                continue;
            }
            Player(player) => match player_goal(m, p, t, player, y, x) {
                PlayerGoal::Dash => {
                    // 0x8a3e4 restores the coordinates before the dash bypasses
                    // publication; 0x8a728..0x8a732 leaves the map row in D1.
                    m.residue.d[4] = y;
                    m.residue.d[5] = x;
                    m.residue.d[1] = (x & 0xffff) << 16
                        | u32::from((((x >> 16) as u16).wrapping_neg() & !7) << 2);
                    begin_dash(m, p, t);
                    return;
                }
                PlayerGoal::Compare(dy, dx) => {
                    goal = Compare(dy, dx);
                    continue;
                }
            },
            Compare(dy, dx) => {
                goal = compare_target_distance(m, t, dy, dx);
                if goal != Compare(dy, dx) {
                    continue;
                }
                target_direction(exits, dy, dx, None)
            }
            Home(dy, dx) => target_direction(exits, dy, dx, Some(m.ram.b(FRAME + 1) & 1 != 0)),
            Escape(dy, dx) => {
                if p.l(0x8adec + u32::from(m.ram.w(FRAME) & 28)) == 0x8a63c {
                    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(m.ram.w(FRAME) & 28); // 0x8ae10/0x8ae16 on the frame-target arm.
                    goal = Frame;
                    continue;
                }
                escape_direction(m, p, t, exits, dy, dx)
            }
            Reverse => {
                (y, x) = reverse_movement(m, p, t, y, x);
                let (next_y, next_x, next_exits) = navigation_exits(m, p, t, y, x);
                y = next_y;
                x = next_x;
                let Some(next_exits) = next_exits else {
                    publish_movement(m, p, t, y, x);
                    return;
                };
                exits = next_exits;
                goal = steering_target(m, p, t, y, x);
                continue;
            }
        };
        if let Some(bit) = chosen {
            let direction = [3, 1, 2, 0][usize::from(bit)];
            plan_turn(m, t, direction, y, x);
            remember_turn(m, p, t, true);
        } else if exhausted_exits(m, p, t) {
            goal = Reverse;
            continue;
        }
        publish_movement(m, p, t, y, x);
        return;
    }
}

/// Routine 0x898cc: shared ghost movement handler.
pub fn movement(m: &mut Machine, p: &Program, t: u32) {
    prepare_movement(m, p, t, m.residue.d[1]);
    if m.ram.w(PHASE) == 4 {
        begin_round_end(m, p, t);
        return;
    }
    if kind_action(m, p, t) {
        return;
    }
    if movement_state(m, p, t) {
        return;
    }
    let (y, x) = movement_step(m, p, t);
    let (y, x, exits) = navigation_exits(m, p, t, y, x);
    match exits {
        None => publish_movement(m, p, t, y, x),
        Some(exits) => {
            let goal = steering_target(m, p, t, y, x);
            steer(m, p, t, y, x, exits, goal);
        }
    }
}

/// Routine 0x89890: create the entry effect, then wait for movement release.
/// The task-exhaustion path follows the existing 0x90a00 port and is unverified.
pub fn movement_entry(m: &mut Machine, p: &Program, t: u32) {
    crate::player_turn::effect(m, p, t);
    m.ram.set_l(t + HANDLER, 0x8989e);
    movement_wait(m, p, t);
}

/// Routine 0x8989e: wait for the release byte, then enter shared movement.
pub fn movement_wait(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.b(RELEASE) == 0 {
        crate::ghost_sprite::update(m, p, t);
        return;
    }
    m.ram.set_l(t + HANDLER, 0x898cc);
    match m.ram.w(t + KIND) {
        8 => m.ram.set_b(t + DIRECTION, 3),
        12 => m.ram.set_b(t + DIRECTION, 1),
        _ => (),
    }
    movement(m, p, t);
}

/// Routine 0x8cac8: blink, drift and expire a ghost particle (inferred).
/// The shifted old +124 value overwrites the preceding addition of three.
pub fn fading_particle(m: &mut Machine, _p: &Program, t: u32) {
    let r = &mut m.ram;
    let delay = r.b(t + ANIMATION_DELAY);
    r.set_b(t + ANIMATION_DELAY, delay.wrapping_sub(1));
    if delay as i8 <= 1 {
        r.set_w(t + CONTINUATION, r.w(t + CONTINUATION) >> 3);
        r.set_w(t + ANIMATION_X, !r.w(t + ANIMATION_X));
    }
    if r.w(t + ANIMATION) as i16 <= 50 {
        r.set_w(t + VISIBLE, r.w(t + ANIMATION_X) & 1);
    }
    let life = r.w(t + ANIMATION);
    r.set_w(t + ANIMATION, life.wrapping_sub(1));
    if life as i16 <= 1 {
        tasks::kill(r, t).expect("valid particle task");
        return;
    }
    let drift = r.w(t + ANIMATION_LIMIT);
    r.set_w(t + ANIMATION_LIMIT, drift.wrapping_sub(1));
    if drift as i16 <= 1 {
        r.set_w(t + ANIMATION_LIMIT, 4);
        r.set_w(t + X, r.w(t + X).wrapping_add(1));
    }
}

/// Routine 0x89554: bob a paused ghost using the ROM offset table.
fn revival_bob(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let frame = r.b(t + PARTICLE_DELAY).wrapping_add(1);
    r.set_b(t + PARTICLE_DELAY, frame);
    let index = u32::from(frame & 30);
    m.residue.d[5] = index;
    r.set_w(
        t + OFFSET_X,
        p.w(0x8bb18 + index)
            .wrapping_add(if r.w(t + ATTRIBUTES) == 2 { 16 } else { 0 }),
    );
}

/// Routine 0x89536: consume the home-revival animation records (inferred).
pub fn revival_animation(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(PHASE) {
        8 => return,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            return;
        }
        _ => (),
    }
    if m.ram.w(UNKNOWN_406F94) != 0 {
        revival_bob(m, p, t);
        return;
    }
    let r = &mut m.ram;
    let delay = r.b(t + ANIMATION_DELAY).wrapping_sub(1);
    r.set_b(t + ANIMATION_DELAY, delay);
    if delay != 0 {
        return;
    }
    let kind = r.w(t + KIND);
    let stream = if kind as i16 <= 16 {
        0x89652
    } else {
        p.l(0x8959e + u32::from(kind.wrapping_sub(32)))
    };
    let index = r.w(t + ANIMATION_X);
    let at = stream.wrapping_add_signed(i32::from(index as i16));
    let y = p.b(at);
    if y == 127 {
        r.set_b(t + TILE_KIND, 224);
        r.set_b(t + STATE, 0);
        r.set_b(t + SAVED_STATE, 0);
        r.set_l(t + HANDLER, 0x898cc);
        r.set_b(t + REVERSE, 0);
        r.set_w(t + DISTANCE_TIMER, 0);
        r.set_w(t + BEST_DISTANCE, 32767);
        r.set_l(t + HISTORY, 0);
        r.set_w(t + HISTORY_END, 0);
        r.set_b(t + 102, 0);
        m.residue.d[1] = (m.residue.d[1] & !255) | 127;
        return;
    }
    r.set_w(t + OFFSET_Y, (y as i8 as i16).wrapping_add(8) as u16);
    let x = (p.b(at + 1) as i8 as i16).wrapping_add(8) as u16;
    r.set_w(t + OFFSET_X, x);
    let attributes = p.b(at + 2);
    r.set_b(t + ATTRIBUTES + 1, attributes);
    if attributes == 0 {
        r.set_w(t + OFFSET_Y, r.w(t + OFFSET_Y).wrapping_sub(4));
        r.set_w(t + OFFSET_X, r.w(t + OFFSET_X).wrapping_sub(4));
        r.set_w(t + COLOUR, 0);
    } else {
        r.set_b(t + COLOUR_BYTE, r.b(t + PAUSE_TIMER));
        if attributes == 2 {
            r.set_w(t + OFFSET_Y, r.w(t + OFFSET_Y).wrapping_add(8));
            r.set_w(t + OFFSET_X, r.w(t + OFFSET_X).wrapping_add(12));
        }
    }
    m.residue.d[1] = (m.residue.d[1] & !65535) | u32::from((x & !255) | u16::from(attributes));
    r.set_b(t + CODE_BYTE, p.b(at + 3));
    r.set_b(t + ANIMATION_DELAY, p.b(at + 4));
    r.set_w(t + ANIMATION_X, index.wrapping_add(5));
}

/// Routine 0x893f6: finish the home-arrival slide, then revive (inferred).
pub fn revival_slide(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_w(t + X, r.w(t + X).wrapping_add(r.w(t + PAUSE_TIMER)));
    let old = r.w(t + ANIMATION_X);
    r.set_w(t + ANIMATION_X, old.wrapping_sub(1));
    if old as i16 > 1 {
        crate::ghost_sprite::update(m, p, t);
        return;
    }
    m.ram.set_l(t + HANDLER, 0x8940e);
    revival_begin(m, p, t);
}

/// Routine 0x8940e: reset motion state and enter revival animation (inferred).
pub fn revival_begin(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(UNKNOWN_406F94) != 0 {
        revival_bob(m, p, t);
        return;
    }
    let r = &mut m.ram;
    for field in [
        MOTION,
        TRANSITION_Y,
        TRANSITION_X,
        Y + 2,
        X + 2,
        DISTANCE_TIMER,
        HISTORY_END,
        ANIMATION,
        ANIMATION_LIMIT,
        ANIMATION_X,
    ] {
        r.set_w(t + field, 0);
    }
    for field in [
        SLOW,
        REVERSE,
        102,
        SEARCH_MODE,
        55,
        ANIMATION_DELAY,
        PARTICLE_DELAY,
        103,
    ] {
        r.set_b(t + field, 0);
    }
    r.set_w(t + TARGET_Y, 1024);
    r.set_w(t + TARGET_X, 1024);
    r.set_w(t + DIRECTION, 514);
    r.set_w(t + BEST_DISTANCE, 32767);
    r.set_l(t + HISTORY, 0);
    r.set_b(t + TILE_KIND, 224);
    r.set_l(t + HANDLER, 0x89536);
    let kind = r.w(t + KIND);
    crate::ghost_sprite::sound(m, p, if (kind as i16) < 32 { 375 } else { 376 }, 2);
    let r = &mut m.ram;
    r.set_w(t + ATTRIBUTES, 1);
    r.set_w(t + OFFSET_Y, 8);
    r.set_w(t + OFFSET_X, 7);
    r.set_w(t + CODE, 133);
    r.set_b(t + ANIMATION_DELAY, 1);
    let address = r.l(PALETTES) + u32::from(((kind & 31) >> 2) + 2);
    let colour = if address < 0x100000 {
        p.b(address)
    } else {
        r.b(address)
    };
    r.set_b(t + PAUSE_TIMER, colour);
    r.set_b(t + COLOUR_BYTE, colour);
    revival_animation(m, p, t);
}

/// Mirror-effect owner flag word (inferred).
const MIRROR_ACTIVE: u32 = 0x406fc4;
/// Particle-effect owner flag word (inferred).
const PARTICLE_ACTIVE: u32 = 0x406fc2;

/// Routine 0x8e314: mirror a source ghost's sprite and position (inferred).
pub fn mirror_sprite(m: &mut Machine, p: &Program, t: u32) {
    let source = m.ram.l(t + CONTINUATION);
    if !matches!(m.ram.b(source + STATE), 0 | 3)
        || m.ram.w(UNKNOWN_406F94) as i16 > 0
        || m.ram.w(source + ATTRIBUTES) == 0
    {
        m.ram.set_l(t + ANIMATION_X, 0x8e438);
        m.ram.set_l(t + HANDLER, 0x8e3e8);
        m.ram.set_w(t + VISIBLE, 0);
        m.ram.set_b(t + ANIMATION_DELAY, 0);
        mirror_dissolve(m, p, t);
        return;
    }
    if m.ram.w(t + X) as i16 <= -312 {
        mirror_remove(m, t);
        return;
    }
    let y = 248u16.wrapping_sub(m.ram.w(source + Y));
    m.ram.set_w(t + Y, y);
    m.residue.d[1] = u32::from(y);
    // The original copies all sixteen longwords, including animation locals.
    for offset in (36..100).step_by(4) {
        m.ram.set_l(t + offset, m.ram.l(source + offset));
    }
    m.residue.d[7] = 65535;
    let index = m.ram.w(source + CODE).wrapping_sub(96) as i16;
    m.ram.set_b(
        t + CODE_BYTE,
        p.b(0x8e3b0u32.wrapping_add_signed(i32::from(index))),
    );
    m.ram.set_w(
        t + VISIBLE,
        if m.ram.b(0x406e67) & 1 != 0 { 65535 } else { 0 },
    );
    if !matches!(m.ram.w(PHASE), 4 | 8 | 12) && m.ram.b(source + MOTION) != 255 {
        crate::ghost_sprite::contacts(m, p, t);
    }
}

/// Routine 0x8e3e8: blink while consuming the mirror dissolution records.
pub fn mirror_dissolve(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_w(t + VISIBLE, !m.ram.w(t + VISIBLE));
    match m.ram.w(PHASE) {
        8 => return,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            return;
        }
        _ => (),
    }
    let delay = m.ram.b(t + ANIMATION_DELAY);
    m.ram.set_b(t + ANIMATION_DELAY, delay.wrapping_sub(1));
    if delay as i8 > 1 {
        return;
    }
    let stream = m.ram.l(t + ANIMATION_X);
    let attributes = crate::ghost_sprite::read_byte(m, p, stream);
    if attributes == 0 {
        mirror_remove(m, t);
        return;
    }
    m.ram.set_b(t + ATTRIBUTES + 1, attributes);
    for (field, offset) in [
        (OFFSET_Y + 1, 1),
        (OFFSET_X + 1, 2),
        (CODE_BYTE, 3),
        (ANIMATION_DELAY, 4),
    ] {
        m.ram.set_b(
            t + field,
            crate::ghost_sprite::read_byte(m, p, stream + offset),
        );
    }
    m.ram.set_l(t + ANIMATION_X, stream + 5);
}

/// Routine 0x8e42c: clear the mirror flag and unlink its task.
fn mirror_remove(m: &mut Machine, t: u32) {
    m.ram.set_w(MIRROR_ACTIVE, 0);
    tasks::kill(&mut m.ram, t).expect("valid mirror task");
}

/// Routine 0x8defc: cycle particle colours while its owner flag remains set.
pub fn cycling_particle(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let life = r.w(t + ANIMATION);
    if life & 1 == 0 {
        let index = r.w(t + ANIMATION_LIMIT).wrapping_add(1) & 7;
        let at = r.l(PALETTES) + u32::from(index);
        r.set_b(
            t + COLOUR_BYTE,
            if at < 0x100000 { p.b(at) } else { r.b(at) },
        );
        r.set_w(t + ANIMATION_LIMIT, index);
    }
    let life = life.wrapping_sub(1);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(life);
    if r.w(PARTICLE_ACTIVE) != 0 {
        r.set_w(t + ANIMATION, life);
        if life as i16 > 0 {
            return;
        }
    }
    tasks::kill(r, t).expect("valid cycling particle task");
}

/// Routine 0x8c7be: expand the disappearance offset and remove the ghost.
pub fn disappearance(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(PHASE) {
        8 => return,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            return;
        }
        _ => (),
    }
    let r = &mut m.ram;
    r.set_w(t + OFFSET_X, r.w(t + OFFSET_X).wrapping_add(2));
    let wobble = r.w(ncv2_core::system::global(1202));
    let y = r.w(t + Y);
    r.set_w(
        t + Y,
        if (wobble as i16) < 0 {
            y.wrapping_sub(wobble & 3)
        } else {
            y.wrapping_add(wobble & 3)
        },
    );
    if r.w(t + X).wrapping_add(r.w(t + OFFSET_X)) as i16 > -8 {
        r.set_l(0x406ea0, 0);
        crate::ghost_sprite::unlink(m, t);
        tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
        tasks::kill(&mut m.ram, t).unwrap();
    }
}

/// Routine 0x8c9c6: cycle a child's sprite while its parent stays in 0x8ca06.
pub fn rotating_child(m: &mut Machine, _p: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_b(t + COLOUR_BYTE, r.b(t + COLOUR_BYTE) ^ 1);
    let parent = r.l(t + 12);
    if r.l(parent + HANDLER) != 0x8ca06 {
        tasks::kill(r, t).unwrap();
        return;
    }
    let delay = r.b(t + ANIMATION_DELAY);
    r.set_b(t + ANIMATION_DELAY, delay.wrapping_sub(1));
    if delay as i8 > 1 {
        return;
    }
    r.set_b(t + ANIMATION_DELAY, 3);
    let frame = r.b(t + PARTICLE_DELAY).wrapping_sub(1) & 3;
    r.set_b(t + PARTICLE_DELAY, frame);
    let base = r.w(t + ANIMATION_X);
    r.set_w(
        t + CODE,
        (base & 0xff00) | u16::from((base as u8).wrapping_add(frame)),
    );
}

/// Routine 0x8d796: remove a trail emitter once its children have finished.
pub fn trail_wait(m: &mut Machine, _p: &Program, t: u32) {
    if m.ram.w(t + 16) == 0 {
        tasks::kill(&mut m.ram, t).unwrap();
    }
}

/// Routine 0x8d6ee: emit up to four trails using uncleared task blocks.
pub fn trail_emit(m: &mut Machine, p: &Program, t: u32) {
    let parent = m.ram.l(t + 12);
    if m.ram.w(parent + MOTION) == 20 {
        let timer = m.ram.w(t + ANIMATION);
        m.ram.set_w(t + ANIMATION, timer.wrapping_sub(1));
        if timer as i16 > 1 {
            return;
        }
        m.ram.set_w(t + ANIMATION, 6);
        let Some(c) = tasks::spawn_keep(&mut m.ram, t, 3) else {
            crate::task::overflow(m, p, t);
            return;
        };
        let r = &mut m.ram;
        r.set_l(c + HANDLER, 0x8d7a4);
        for field in [
            Y, X, OFFSET_Y, OFFSET_X, ATTRIBUTES, CODE, VECTOR_Y, SPEED, 48, COLOUR,
        ] {
            r.set_w(c + field, r.w(t + field));
        }
        r.set_w(c + VISIBLE, r.w(t + 126));
        r.set_l(c + ANIMATION_X, r.l(t + ANIMATION_X));
        r.set_l(c + CONTINUATION, r.l(t + CONTINUATION));
        r.set_w(c + ANIMATION, 16);
        r.set_w(t + 126, !r.w(t + 126));
        let emitted = r.w(t + ANIMATION_LIMIT).wrapping_add(1);
        r.set_w(t + ANIMATION_LIMIT, emitted);
        if (emitted as i16) < 4 {
            return;
        }
    }
    m.ram.set_l(t + HANDLER, 0x8d796);
    trail_wait(m, p, t);
}

/// Routine 0x8d7a4: move a fading trail until it meets a wall or its owner.
pub fn trail_move(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(PHASE) {
        8 => return,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            return;
        }
        _ => (),
    }
    let r = &mut m.ram;
    r.set_w(t + VISIBLE, !r.w(t + VISIBLE));
    let priority = r.b(t + 49).wrapping_add(1);
    r.set_b(t + 49, priority.min(240));
    let delta = (i32::from((r.w(t + ANIMATION_X) ^ r.w(t + VECTOR_Y)) as i16) as u32) << 8;
    let position = r.l(t + Y).wrapping_add(delta) & 0xffffff;
    m.residue.d[4] = position;
    let y = ((position >> 16) as u16).wrapping_add(if r.b(t + DIRECTION) & 2 != 0 { 8 } else { 0 })
        & 255;
    let x = (r.w(t + X).wrapping_neg() & !7) << 2;
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(x);
    let at = 0x407012u32.wrapping_add_signed(i32::from((y >> 3).wrapping_add(x) as i16));
    let mut finished = r.b(at) == 0;
    if !finished {
        r.set_l(t + Y, position);
        let elapsed = r.w(t + CONTINUATION).wrapping_add(1);
        r.set_w(t + CONTINUATION, elapsed);
        r.set_w(t + OFFSET_X, (elapsed >> 3).min(26));
        let speed = r.w(t + ANIMATION_X).wrapping_sub(7);
        r.set_w(t + ANIMATION_X, speed);
        finished = r.w(t + SPEED) as i16 >= speed as i16;
        if !finished {
            r.set_w(t + ANIMATION, r.w(t + ANIMATION).wrapping_sub(1));
            if r.w(t + ANIMATION) as i16 <= 13 {
                let owner = r.l(r.l(t + 12) + 12);
                let distance = r.w(t + Y).wrapping_sub(r.w(owner + Y));
                finished = distance.wrapping_sub(2).overflowing_add(4).1;
            }
        }
    }
    if finished {
        tasks::kill(&mut m.ram, t).unwrap();
    }
}

/// Routine 0x8de4a: consume the copied-player animation (inferred).
pub fn copied_animation(m: &mut Machine, p: &Program, t: u32) {
    let delay = m.ram.b(t + ANIMATION_DELAY);
    m.ram.set_b(t + ANIMATION_DELAY, delay.wrapping_sub(1));
    if delay as i8 <= 1 {
        let stream = m.ram.l(t + CONTINUATION);
        let code = crate::ghost_sprite::read_byte(m, p, stream);
        if code == 0 {
            copied_animation_finish(m, p, t);
            return;
        }
        m.ram.set_b(t + CODE_BYTE, code);
        m.ram.set_b(
            t + ANIMATION_DELAY,
            crate::ghost_sprite::read_byte(m, p, stream + 1),
        );
        m.ram.set_b(
            t + OFFSET_X + 1,
            crate::ghost_sprite::read_byte(m, p, stream + 2),
        );
        m.ram.set_l(t + CONTINUATION, stream + 3);
    }
    crate::ghost_sprite::contacts(m, p, t);
}

/// Routine 0xaf95a: finish copying the player's state and request its sound.
/// This is a helper for 0x8de4a; the out-of-range handler remains unregistered.
fn copied_animation_finish(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_b(t + STATE, r.b(t + STATE) | 128);
    r.set_b(t + 70, r.b(COPIED_PLAYER_LEVEL));
    r.set_b(t + 102, 0);
    r.set_l(t + HANDLER, 0xb00ca);
    r.set_w(t + TRANSITION_Y, r.w(COPIED_PLAYER_Y));
    r.set_w(t + TRANSITION_X, r.w(COPIED_PLAYER_X));
    r.set_b(t + SEARCH_MODE, r.b(t + SEARCH_MODE).wrapping_add(2));
    let y = r.w(t + Y) as i16;
    crate::ghost_sprite::sound(
        m,
        p,
        if y <= 90 {
            332
        } else if y >= 165 {
            335
        } else {
            333
        },
        2,
    );
    m.ram.set_w(PARTICLE_ACTIVE, 1);
}

/// Routine 0x8de74: follow a player while four cells allow the copied motion.
pub fn copied_particle(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let parent = r.l(t + 12);
    let player = r.l(t + ANIMATION_X);
    let direction = r.b(player + DIRECTION);
    let mut valid = direction < 4
        && direction & 1 != 0
        && r.w(player + MOTION) == 0
        && r.w(parent + MOTION) != 16;
    if valid {
        let index = (r.w(player + Y) >> 3).wrapping_add((r.w(player + X).wrapping_neg() & !7) << 2);
        let mut cell = 0x407012u32.wrapping_add_signed(i32::from(index as i16));
        let step = i32::from(r.w(player + VECTOR_Y) as i16);
        // 0x8dea4 MOVE.W leaves the copied player step in D3.W.
        m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(step as u16);
        m.residue.d[1] = 0;
        for _ in 0..4 {
            let tile = r.b(cell);
            if tile == 0 || p.b(0x89b9e + u32::from(tile >> 3)) == 0 {
                valid = false;
                break;
            }
            cell = cell.wrapping_add_signed(step);
        }
    }
    if valid {
        for (field, global) in [(Y, COPIED_PLAYER_Y), (X, COPIED_PLAYER_X)] {
            r.set_w(global, r.w(player + field));
            r.set_w(t + field, r.w(player + field));
        }
    } else {
        r.set_l(t + HANDLER, 0x8defc);
    }
    cycling_particle(m, p, t);
}

/// Routine 0x8e568: blink and increment the disappearance sprite (inferred).
pub fn disappearance_frames(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_w(t + VISIBLE, !m.ram.w(t + VISIBLE));
    match m.ram.w(PHASE) {
        8 => return,
        12 => {
            disappearance_depart(m, p, t);
            return;
        }
        _ => (),
    }
    let r = &mut m.ram;
    let delay = r.b(t + ANIMATION_DELAY);
    r.set_b(t + ANIMATION_DELAY, delay.wrapping_sub(1));
    if delay as i8 > 1 {
        return;
    }
    let code = r.w(t + CODE).wrapping_add(1);
    r.set_w(t + CODE, code);
    if code as i16 > 245 {
        tasks::kill(r, t).unwrap();
    } else {
        r.set_b(t + ANIMATION_DELAY, 4);
    }
}

/// Routine 0xb940e: fixed-speed departure helper used by 0x8e568.
fn disappearance_depart(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_l(t + HANDLER, 0xb9416);
    let x = m.ram.w(t + X).wrapping_sub(6);
    m.ram.set_w(t + X, x);
    if x as i16 <= -368 {
        tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
        tasks::kill(&mut m.ram, t).unwrap();
    }
}

/// Routine 0x8d604: consume wall-impact records, then reverse movement.
pub fn dash_impact(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(PHASE) {
        8 => return,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            return;
        }
        _ => (),
    }
    if m.ram.b(t + SAVED_STATE) == 1 {
        m.ram.set_b(t + DIRECTION, m.ram.b(t + DIRECTION) ^ 2);
        m.ram
            .set_w(t + VECTOR_Y, m.ram.w(t + VECTOR_Y).wrapping_neg());
        m.ram.set_b(t + REVERSE, 0);
        special_frightened(m, p, t);
        return;
    }
    let delay = m.ram.b(t + ANIMATION_DELAY);
    m.ram.set_b(t + ANIMATION_DELAY, delay.wrapping_sub(1));
    if delay as i8 <= 1 {
        let stream = m.ram.l(t + ANIMATION_X);
        if !dash_record(m, p, t, stream) {
            let r = &mut m.ram;
            r.set_b(t + DIRECTION, r.b(t + DIRECTION) ^ 2);
            r.set_w(t + VECTOR_Y, r.w(t + VECTOR_Y).wrapping_neg());
            r.set_w(t + MOTION, 0);
            r.set_l(t + HANDLER, 0x898cc);
        }
    }
    crate::ghost_sprite::contacts(m, p, t);
}

/// Routine 0x8d3e4 (also 0x8d62c): copy a four-byte dash record.
fn dash_record(m: &mut Machine, p: &Program, t: u32, stream: u32) -> bool {
    let code = crate::ghost_sprite::read_byte(m, p, stream);
    if code == 0 {
        return false;
    }
    m.ram.set_b(t + CODE_BYTE, code);
    for (field, offset) in [(OFFSET_Y + 1, 1), (OFFSET_X + 1, 2), (ANIMATION_DELAY, 3)] {
        m.ram.set_b(
            t + field,
            crate::ghost_sprite::read_byte(m, p, stream + offset),
        );
    }
    m.ram.set_l(t + ANIMATION_X, stream + 4);
    true
}

/// Routine 0x8d3bc: animate the dash preparation and create its emitter.
pub fn dash_prepare(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(PHASE) {
        8 => return,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            return;
        }
        _ => (),
    }
    if m.ram.b(t + SAVED_STATE) == 1 {
        special_frightened(m, p, t);
        return;
    }
    let delay = m.ram.b(t + ANIMATION_DELAY);
    m.ram.set_b(t + ANIMATION_DELAY, delay.wrapping_sub(1));
    if delay as i8 > 1 || dash_record(m, p, t, m.ram.l(t + ANIMATION_X)) {
        crate::ghost_sprite::contacts(m, p, t);
        return;
    }
    let r = &mut m.ram;
    r.set_w(t + ANIMATION_X, 992);
    r.set_w(t + CONTINUATION, 168);
    r.set_w(t + 126, 65535);
    r.set_l(t + HANDLER, 0x8d4ea);
    let Some(c) = crate::task::spawn(m, p, t, 2, 0x8d6ee, 0x8d4a0) else {
        return;
    };
    let r = &mut m.ram;
    for field in [Y, X, ANIMATION_X, CONTINUATION] {
        r.set_l(c + field, r.l(t + field));
    }
    for field in [OFFSET_Y, OFFSET_X, CODE, 48, ATTRIBUTES, SPEED, VECTOR_Y] {
        r.set_w(c + field, r.w(t + field));
    }
    let colour = crate::ghost_sprite::read_byte(m, p, m.ram.l(PALETTES) + 6);
    let r = &mut m.ram;
    r.set_b(c + COLOUR_BYTE, colour);
    r.set_b(c + DIRECTION, r.b(t + DIRECTION));
    r.set_w(c + ANIMATION, 5);
    let y = r.w(t + Y) as i16;
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(y as u16);
    crate::ghost_sprite::sound(
        m,
        p,
        if y <= 70 {
            299
        } else if y >= 186 {
            301
        } else {
            300
        },
        1,
    );
    dash_move(m, p, t);
}

/// Routine 0x8d4ea: accelerate along Y, stopping at walls or speed limits.
pub fn dash_move(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(PHASE) {
        8 => return,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            return;
        }
        _ => (),
    }
    if m.ram.b(t + SAVED_STATE) == 1 {
        special_frightened(m, p, t);
        return;
    }
    let r = &mut m.ram;
    let delta = (i32::from((r.w(t + ANIMATION_X) ^ r.w(t + VECTOR_Y)) as i16) as u32) << 8;
    let position = r.l(t + Y).wrapping_add(delta) & 0xffffff;
    m.residue.d[4] = position;
    let y = ((position >> 16) as u16).wrapping_add(if r.b(t + DIRECTION) & 2 != 0 { 8 } else { 0 })
        & 255;
    let x = (r.w(t + X).wrapping_neg() & !7) << 2;
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(x);
    let index = (y >> 3).wrapping_add(x);
    let at = 0x407012u32.wrapping_add_signed(i32::from(index as i16));
    let tile = r.b(at);
    if tile != 0 {
        // MOVE.B retains the map index's high byte before the word shift.
        if ((index & 0xff00) | u16::from(tile)) >> 3 == 8 {
            r.set_w(t + ANIMATION_X, r.w(t + ANIMATION_X).wrapping_sub(4));
        }
        r.set_l(t + Y, position);
        let elapsed = r.w(t + CONTINUATION).wrapping_add(1);
        r.set_w(t + CONTINUATION, elapsed);
        r.set_w(t + OFFSET_X, (elapsed >> 3).min(26));
        let speed = r.w(t + ANIMATION_X).wrapping_sub(7);
        r.set_w(t + ANIMATION_X, speed);
        let y = r.w(t + Y) as i16;
        if r.w(t + SPEED) as i16 >= speed as i16 || y <= 20 || y >= 236 {
            r.set_w(t + MOTION, 0);
            r.set_l(t + HANDLER, 0x898cc);
        } else {
            r.set_w(t + 126, !r.w(t + 126));
        }
        crate::ghost_sprite::contacts(m, p, t);
        return;
    }
    crate::ghost_sprite::sound(m, p, 340, 2);
    let r = &mut m.ram;
    let reverse = r.b(t + DIRECTION) & 2 != 0;
    let offset = if reverse { 16i16 } else { -16 };
    r.set_l(t + ANIMATION_X, if reverse { 0x8d914 } else { 0x8d8d0 });
    r.set_l(t + HANDLER, 0x8d604);
    r.set_b(t + ANIMATION_DELAY, 0);
    m.residue.d[1] = offset as i32 as u32;
    // 0x8d5d8/0x8d5e8 MOVEQ #0; burst 0x95b08 preserves D3.
    m.residue.d[3] = 0;
    crate::player_effects::burst(m, t, offset as u16, (-3i16) as u16, 0);
    dash_impact(m, p, t);
}

/// Routine 0x8ca06: rotate a recovering ghost and restore its saved handler.
/// The saved address is split between the two coordinate fraction words.
pub fn recovery_rotation(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(t + KIND) != 16 {
        crate::ghost_entry::state_sprite(m, p, t);
    }
    let r = &mut m.ram;
    let delay = r.b(t + ANIMATION_DELAY).min(4);
    r.set_b(t + ANIMATION_DELAY, delay.wrapping_sub(1));
    if delay as i8 > 1 {
        return;
    }
    let code = r.w(t + CODE);
    let mut direction = r.b(t + ANIMATION_X);
    if !matches!(direction, 1 | 255) {
        direction = if (r.w(FRAME) as i16) < 0 { 255 } else { 1 };
        r.set_b(t + ANIMATION_X, direction);
    }
    let next = ((code & 15) as u8).wrapping_add(direction);
    let frame = if (next as i8) < 0 {
        11
    } else if next as i8 > 11 {
        0
    } else {
        next
    };
    if frame != next {
        m.residue.d[1] = u32::from(frame);
    } else {
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(frame);
    }
    r.set_w(t + CODE, (code & !15) | u16::from(frame));
    let turns = r.b(t + PARTICLE_DELAY).wrapping_add(1);
    r.set_b(t + PARTICLE_DELAY, turns);
    if turns as i8 > 11 {
        r.set_b(t + PARTICLE_DELAY, 0);
        let stage = r.b(t + 103).wrapping_add(1);
        r.set_b(t + 103, stage);
        if stage >= 4 {
            r.set_b(t + MOTION, 0);
            r.set_l(
                t + HANDLER,
                (u32::from(r.w(t + X + 2)) << 16) | u32::from(r.w(t + Y + 2)),
            );
            r.set_l(ncv2_core::system::global(108), 0);
            r.set_w(ncv2_core::system::global(112), 0);
            r.set_w(t + BEST_DISTANCE, 32767);
            r.set_w(t + DISTANCE_TIMER, 0);
            r.set_w(t + Y + 2, 0);
            r.set_w(t + X + 2, 0);
            return;
        }
    }
    r.set_b(t + ANIMATION_DELAY, r.b(t + 103));
    crate::ghost_sprite::interactions(m, p, t);
}

/// Shared phase and frightened-state exits at 0x8da06/0x8da66/0x8dc20/0x8dc76.
fn placement_gate(m: &mut Machine, p: &Program, t: u32) -> bool {
    match m.ram.w(PHASE) {
        8 => return true,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            return true;
        }
        4 => {
            begin_round_end(m, p, t);
            return true;
        }
        _ => (),
    }
    if m.ram.b(t + SAVED_STATE) == 1 {
        m.ram.set_w(t + X, m.ram.w(t + X).wrapping_sub(8));
        m.ram
            .set_w(t + OFFSET_X, m.ram.w(t + OFFSET_X).wrapping_add(8));
        special_frightened(m, p, t);
        return true;
    }
    false
}

/// Routine 0x8da06: converge on frame four before placing an item.
pub fn placement_align(m: &mut Machine, p: &Program, t: u32) {
    if placement_gate(m, p, t) {
        return;
    }
    let frame = m.ram.w(t + CODE) & 15;
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(frame);
    if frame != 4 {
        let next = if frame > 4 { frame - 1 } else { frame + 1 };
        m.ram.set_w(t + CODE, (m.ram.w(t + CODE) & !15) | next);
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(next);
        crate::ghost_sprite::contacts(m, p, t);
    } else {
        m.ram.set_l(t + ANIMATION_X, 0x8dd15);
        m.ram.set_b(t + ANIMATION_DELAY, 0);
        m.ram.set_l(t + HANDLER, 0x8da66);
        placement_animate(m, p, t);
    }
}

/// Routine 0x8da8e (also 0x8dc48): consume a two-byte placement record.
fn placement_record(m: &mut Machine, p: &Program, t: u32) -> bool {
    let delay = m.ram.b(t + ANIMATION_DELAY);
    m.ram.set_b(t + ANIMATION_DELAY, delay.wrapping_sub(1));
    if delay as i8 > 1 {
        return true;
    }
    let stream = m.ram.l(t + ANIMATION_X);
    let code = crate::ghost_sprite::read_byte(m, p, stream);
    if code == 0 {
        return false;
    }
    m.ram.set_b(t + CODE_BYTE, code);
    m.ram.set_b(
        t + ANIMATION_DELAY,
        crate::ghost_sprite::read_byte(m, p, stream + 1),
    );
    m.ram.set_l(t + ANIMATION_X, stream + 2);
    true
}

/// Routine 0x8da66: animate, publish an item record, and start recovery.
pub fn placement_animate(m: &mut Machine, p: &Program, t: u32) {
    if placement_gate(m, p, t) {
        return;
    }
    if placement_record(m, p, t) {
        crate::ghost_sprite::contacts(m, p, t);
        return;
    }
    let r = &mut m.ram;
    let index = r.w(PLACEMENT_INDEX);
    m.residue.d[7] = (m.residue.d[7] & 0xffff0000) | u32::from(index);
    let map = r
        .l(PLACEMENT_MAP)
        .wrapping_add_signed(i32::from(r.w(PLACEMENT_CELL) as i16));
    r.set_b(map, index as u8);
    let record = r.l(PLACEMENT_RECORD);
    let phase = r.b(t + 84);
    r.set_b(record, 0);
    r.set_b(record + 1, phase | 32);
    r.set_b(t + 84, phase.wrapping_add(1) & 7);
    let y = r.b(PLACEMENT_TILE_Y) ^ 31;
    r.set_b(record + 2, y);
    r.set_b(record + 3, 0);
    let x = r.w(PLACEMENT_X) >> 3;
    r.set_b(record + 4, x as u8);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(x);
    crate::vdp::set(m, 0, y);
    crate::vdp::set(m, 1, x as u8);
    m.vdp.write(0, m.ram.b(0x406fa2));
    let Some(c) = tasks::spawn(&mut m.ram, t, 3) else {
        crate::task::overflow(m, p, t);
        return;
    };
    let r = &mut m.ram;
    r.set_l(c + HANDLER, 0x8dcd8);
    r.set_w(c + Y, u16::from(r.b(PLACEMENT_TILE_Y)) << 3);
    r.set_w(c + X, r.w(PLACEMENT_X).wrapping_neg().wrapping_add(4));
    for field in [OFFSET_Y, OFFSET_X, VISIBLE] {
        r.set_w(c + field, 4);
    }
    r.set_b(c + ANIMATION_X, r.b(0x406fa2));
    r.set_w(c + COLOUR, 2);
    r.set_w(c + ATTRIBUTES, 0);
    r.set_w(c + 48, r.w(t + 48).wrapping_sub(1));
    for at in [0x407a48, 0x407a4a] {
        r.set_w(at, r.w(at).wrapping_add(1));
    }
    crate::ghost_sprite::sound(m, p, 343, 1);
    let r = &mut m.ram;
    let count = r.w(PLACEMENT_COUNT).wrapping_add(1);
    let remaining = r.w(PLACEMENT_REMAINING).wrapping_sub(1);
    r.set_w(PLACEMENT_COUNT, count);
    r.set_w(PLACEMENT_REMAINING, remaining);
    r.set_w(PLACEMENT_TIMER, 3);
    if remaining as i16 >= 2 {
        if count as i16 >= 3 {
            r.set_w(PLACEMENT_COUNT, 0);
            r.set_w(PLACEMENT_TIMER, 180);
        }
    } else if count as i16 >= 2 {
        r.set_w(PLACEMENT_COUNT, 0);
        let delay = 180u16.wrapping_add(8u16.wrapping_sub(remaining) << 3);
        r.set_w(PLACEMENT_TIMER, delay);
        m.residue.d[1] =
            (m.residue.d[1] & 0xffff0000) | u32::from(8u16.wrapping_sub(remaining) << 3);
    }
    r.set_l(t + ANIMATION_X, 0x8dd29);
    r.set_b(t + ANIMATION_DELAY, 0);
    r.set_l(t + HANDLER, 0x8dc20);
    placement_recover(m, p, t);
}

/// Routine 0x8dc20: consume the recovery stream before restoring the old frame.
pub fn placement_recover(m: &mut Machine, p: &Program, t: u32) {
    if placement_gate(m, p, t) {
        return;
    }
    if placement_record(m, p, t) {
        crate::ghost_sprite::contacts(m, p, t);
        return;
    }
    m.ram.set_l(t + HANDLER, 0x8dc76);
    m.ram
        .set_w(t + CONTINUATION, m.ram.w(t + CONTINUATION) & 15);
    placement_restore(m, p, t);
}

/// Routine 0x8dc76: converge on the saved frame and undo the entry offset.
pub fn placement_restore(m: &mut Machine, p: &Program, t: u32) {
    if placement_gate(m, p, t) {
        return;
    }
    let r = &mut m.ram;
    let frame = r.w(t + CODE) & 15;
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(frame);
    let target = r.w(t + CONTINUATION);
    if frame != target {
        let next = if frame as i16 > target as i16 {
            frame.wrapping_sub(1)
        } else {
            frame.wrapping_add(1)
        };
        r.set_w(t + CODE, (r.w(t + CODE) & !15) | next);
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(next);
    } else {
        r.set_l(t + HANDLER, 0x898cc);
        r.set_w(t + X, r.w(t + X).wrapping_sub(8));
        r.set_w(t + OFFSET_X, r.w(t + OFFSET_X).wrapping_add(8));
    }
    crate::ghost_sprite::contacts(m, p, t);
}

/// Routine 0x8dcd8: animate the newly placed item as it slides into position.
pub fn placement_sprite(m: &mut Machine, p: &Program, t: u32) {
    let index = m.ram.w(t + ANIMATION);
    let code = p.b(0x8dd10u32.wrapping_add_signed(i32::from(index as i16)));
    m.ram.set_b(t + CODE_BYTE, code);
    if code != 0 {
        m.ram.set_w(t + X, m.ram.w(t + X).wrapping_sub(1));
        m.ram.set_w(t + ANIMATION, index.wrapping_add(1));
    } else {
        m.ram.set_b(t + CODE_BYTE, m.ram.b(t + ANIMATION_X));
        m.ram.set_w(t + ANIMATION_LIMIT, 2);
        m.ram.set_l(t + HANDLER, 0x8dd02);
        placement_sprite_wait(m, p, t);
    }
}

/// Routine 0x8dd02: remove the placement sprite when its signed timer is negative.
pub fn placement_sprite_wait(m: &mut Machine, _p: &Program, t: u32) {
    let timer = m.ram.w(t + ANIMATION_LIMIT).wrapping_sub(1);
    m.ram.set_w(t + ANIMATION_LIMIT, timer);
    if (timer as i16) < 0 {
        tasks::kill(&mut m.ram, t).unwrap();
    }
}

/// Routine 0x8e040 and subsequent horizontal states: common phase exits.
fn horizontal_phase(m: &mut Machine, p: &Program, t: u32, round_end: bool) -> bool {
    match m.ram.w(PHASE) {
        8 => true,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            true
        }
        4 if round_end => {
            begin_round_end(m, p, t);
            true
        }
        _ => false,
    }
}

/// Routine 0x8e040: animate, then create the horizontal special's two effects.
pub fn horizontal_prepare(m: &mut Machine, p: &Program, t: u32) {
    if horizontal_phase(m, p, t, true) {
        return;
    }
    if m.ram.b(t + SAVED_STATE) == 1 {
        special_frightened(m, p, t);
        return;
    }
    let timer = m.ram.b(t + ANIMATION_LIMIT).wrapping_sub(1);
    m.ram.set_b(t + ANIMATION_LIMIT, timer);
    if timer == 0 {
        crate::ghost_sprite::sound(m, p, 356, 1);
    }
    let delay = m.ram.b(t + ANIMATION_DELAY);
    m.ram.set_b(t + ANIMATION_DELAY, delay.wrapping_sub(1));
    if delay as i8 > 1 {
        crate::ghost_sprite::contacts(m, p, t);
        return;
    }
    let stream = m.ram.l(t + CONTINUATION);
    let code = crate::ghost_sprite::read_byte(m, p, stream);
    if code != 0 {
        m.ram.set_b(t + CODE_BYTE, code);
        m.ram.set_b(
            t + ANIMATION_DELAY,
            crate::ghost_sprite::read_byte(m, p, stream + 1),
        );
        m.ram.set_b(
            t + OFFSET_X + 1,
            crate::ghost_sprite::read_byte(m, p, stream + 2),
        );
        m.ram.set_l(t + CONTINUATION, stream + 3);
        crate::ghost_sprite::contacts(m, p, t);
        return;
    }
    let Some(c) = tasks::spawn_keep(&mut m.ram, t, 3) else {
        crate::task::overflow(m, p, t);
        return;
    };
    let colour = crate::ghost_sprite::read_byte(m, p, m.ram.l(PALETTES) + 5) as i8 as i16 as u16;
    let r = &mut m.ram;
    r.set_l(c + HANDLER, 0x8e276);
    r.set_w(c + ANIMATION, 0);
    for field in [Y, X] {
        r.set_w(c + field, r.w(t + field));
    }
    for (field, value) in [
        (OFFSET_Y, 16),
        (OFFSET_X, 20),
        (VISIBLE, 1),
        (COLOUR, colour),
    ] {
        r.set_w(c + field, value);
    }
    r.set_w(c + 48, r.w(t + 48).wrapping_sub(8));
    for i in 0..8 {
        r.set_b(c + 20 + i, p.b(0x8e114 + i));
    }
    let owner = r.l(t + 12);
    let Some(mirror) = crate::task::spawn(m, p, owner, 3, 0x8e23c, 0x8e17c) else {
        return;
    };
    let r = &mut m.ram;
    for offset in (32..112).step_by(4) {
        r.set_l(mirror + offset, r.l(t + offset));
    }
    m.residue.d[7] = 65535;
    r.set_w(mirror + VISIBLE, 0);
    r.set_w(mirror + ANIMATION, 16);
    r.set_l(mirror + CONTINUATION, t);
    r.set_w(mirror + KIND, 48);
    r.set_w(MIRROR_ACTIVE, 1);
    r.set_w(0x406fc6, 1);
    r.set_l(t + HANDLER, 0x8e1d4);
    r.set_w(t + ANIMATION, 16);
    crate::ghost_sprite::sound(m, p, 373, 1);
    horizontal_rise(m, p, t);
}

/// Routine 0x8e1d4: rise sixteen half-pixels and resume ghost movement.
pub fn horizontal_rise(m: &mut Machine, p: &Program, t: u32) {
    if horizontal_phase(m, p, t, true) {
        return;
    }
    let r = &mut m.ram;
    r.set_l(t + Y, r.l(t + Y).wrapping_sub(32768));
    let timer = r.w(t + ANIMATION);
    r.set_w(t + ANIMATION, timer.wrapping_sub(1));
    if timer as i16 > 1 {
        crate::ghost_sprite::contacts(m, p, t);
        return;
    }
    r.set_l(t + HANDLER, 0x898cc);
    r.set_w(0x406fc6, 0);
    if r.b(t + DIRECTION) & 1 == 0 {
        let direction = r.b(t + SAVED_DIRECTION);
        r.set_b(t + DIRECTION, direction);
        r.set_w(t + VECTOR_X, 0);
        r.set_w(t + VECTOR_Y, if direction & 2 == 0 { 65535 } else { 1 });
    }
}

/// Routine 0x8e23c: blink and descend, then follow the source sprite.
pub fn mirror_enter(m: &mut Machine, p: &Program, t: u32) {
    if horizontal_phase(m, p, t, false) {
        return;
    }
    if m.ram.w(PHASE) != 4 {
        let r = &mut m.ram;
        r.set_w(t + VISIBLE, !r.w(t + VISIBLE));
        r.set_l(t + Y, r.l(t + Y).wrapping_add(32768));
        let timer = r.w(t + ANIMATION);
        r.set_w(t + ANIMATION, timer.wrapping_sub(1));
        if timer as i16 > 1 {
            return;
        }
    }
    m.ram.set_l(t + HANDLER, 0x8e314);
}

/// Routine 0x8e276: alternate priority while consuming effect sprite pairs.
pub fn horizontal_particle(m: &mut Machine, p: &Program, t: u32) {
    if horizontal_phase(m, p, t, false) {
        return;
    }
    let r = &mut m.ram;
    let frame = r.w(t + ANIMATION);
    r.set_w(
        t + 48,
        if frame & 1 == 0 {
            r.w(t + 48).wrapping_sub(16)
        } else {
            r.w(t + 48).wrapping_add(16)
        },
    );
    let address = 0x8e2beu32.wrapping_add_signed(i32::from(frame as i16));
    let attributes = p.b(address);
    r.set_b(t + ATTRIBUTES + 1, attributes);
    if attributes == 0 {
        tasks::kill(r, t).unwrap();
        return;
    }
    r.set_b(t + CODE_BYTE, p.b(address + 1));
    r.set_w(t + ANIMATION, frame.wrapping_add(2));
}
