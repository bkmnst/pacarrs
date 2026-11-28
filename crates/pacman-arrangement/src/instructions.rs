//! Instructions scene: demonstration actors, following sprites and palette exit.
//!
//! Verified RAM state: palette colour zero at 0x409000; task state +54,
//! timer +58, animation clock +60, scene variant +62, movement speed +64,
//! ghost kind +66, score/edge index +70. The scene root shares positions and
//! event words at +74..+82 with its children. Actor descriptions are inferred
//! from the pattern selection and movement; all writes are oracle checked.
//! Original routines: 0x3dfda..0x3fcfe, with shared setup at 0x3dea4..0x3dfd8.

use crate::program::Program;
use ncv2_core::system::sprites::fields::{
    ATTRIBUTES, CODE, COLOUR, VISIBLE, X, X_OFFSET, Y, Y_OFFSET,
};
use ncv2_core::system::tasks::fields::{CHILDREN, PARENT};
use ncv2_core::system::{Machine, credits, global, tasks, video};
/// Word store spanning the high byte and sprite priority byte.
const PRIORITY_WORD: u32 = 48;
/// Word containing the sprite pattern code at +47.
const PATTERN: u32 = 46;
/// Frame countdown, decremented through zero before expiry.
const COUNTDOWN: u32 = 58;
/// Shared sound command strobe, compared with the acknowledgement word.
const SOUND_REQUEST: u32 = 0x4004fc;
/// Shared sound acknowledgement word.
const SOUND_ACK: u32 = 0x4004fe;
/// Two sound command payload words.
const SOUND_COMMAND: u32 = 0x400500;
/// Scene variant flag (root task).
const VARIANT: u32 = 62;
/// Ghost identity in its demonstration actor.
const GHOST_KIND: u32 = 66;
/// Floating score code or lower-edge index.
const GLYPH_INDEX: u32 = 70;
/// Root completion flag.
const COMPLETE: u32 = 74;
/// Pac-Man's current displayed position in the root.
const PAC_POSITION: u32 = 76;
/// Root event set when the first enemy is eaten (inferred).
const ENEMY_EATEN: u32 = 78;
/// Root event starting Pac-Man's return movement (inferred).
const RETURN: u32 = 80;
/// Root event stopping the frightened ghosts (inferred).
const GHOST_EATEN: u32 = 82;

pub const HANDLERS: &[crate::Native] = &[
    crate::Native::new(0x3f49c, first_prop),
    crate::Native::new(0x3f51c, second_prop),
    crate::Native::new(0x3f59c, prop_sprite),
    crate::Native::new(0x3f5fa, cycle_colours),
    crate::Native::new(0x3f63e, stationary_effect),
    crate::Native::new(0x3f8c6, particle_emitter),
    crate::Native::new(0x3f94c, particle),
    crate::Native::new(0x3f040, alternate_ghost_three),
    crate::Native::new(0x3f0ae, alternate_ghost_two),
    crate::Native::new(0x3f11c, alternate_ghost_one),
    crate::Native::new(0x3f18a, alternate_ghost_zero),
    crate::Native::new(0x3e960, alternate_scene),
    crate::Native::new(0x3eaa8, alternate_pacman),
    crate::Native::new(0x3edc2, alternate_enemy),
    crate::Native::new(0x3dfda, black_background),
    crate::Native::new(0x3e396, scene),
    crate::Native::new(0x3e49c, pacman),
    crate::Native::new(0x3e538, enemy),
    crate::Native::new(0x3e670, ghost_three),
    crate::Native::new(0x3e6d4, ghost_two),
    crate::Native::new(0x3e738, ghost_one),
    crate::Native::new(0x3e79c, ghost_zero),
    crate::Native::new(0x3f6c8, following_sprite),
    crate::Native::new(0x3f74a, following_eyes),
    crate::Native::new(0x3f7ca, floating_score),
    crate::Native::new(0x3f84c, score_sprite),
    crate::Native::new(0x3fb8a, outro),
    crate::Native::new(0x3fc46, lower_edge),
    crate::Native::new(0x3fc8e, edge_sprite),
];
/// First two RGB components of palette colour zero.
const BACKGROUND_RG: u32 = 0x409000;
/// Blue component of palette colour zero.
const BACKGROUND_B: u32 = 0x409002;

/// Routine 0x3dfda: set palette colour zero to black.
pub fn black_background(machine: &mut Machine, _: &Program, _: u32) {
    machine.ram.set_w(BACKGROUND_RG, 0);
    machine.ram.set_b(BACKGROUND_B, 0);
}

/// Scene state index in the original inline branch tables.
const STATE: u32 = 54;
/// Routine 0x3deaa and matching state tails: advance the state with word arithmetic.
fn advance(m: &mut Machine, t: u32) {
    m.ram.set_w(t + STATE, m.ram.w(t + STATE).wrapping_add(1));
}
/// Routine 0x3350 and caller's handler store: allocate an unnamed scene task.
fn spawn(m: &mut Machine, t: u32, kind: u16, handler: u32) -> Option<u32> {
    let child = tasks::spawn(&mut m.ram, t, kind)?;
    m.ram.set_l(child + tasks::fields::HANDLER, handler);
    Some(child)
}
/// Routine 0x2dec: set the eight graphics bank slots on each plane.
fn banks(m: &mut Machine, a: u16, b: u16) {
    for i in 0..8 {
        m.ram.set_w(global(74 + i * 2), a);
        m.ram.set_w(global(90 + i * 2), b);
    }
}
/// Routine 0x13dea: reset video globals and immediately upload the shadow.
fn reset_video(m: &mut Machine) {
    for offset in [
        44, 46, 60, 62, 64, 66, 108, 112, 114, 116, 118, 120, 122, 124, 128, 130, 134, 136, 156,
    ] {
        m.ram.set_w(global(offset), 0);
    }
    for offset in [48, 52, 56] {
        m.ram.set_l(global(offset), 0);
    }
    for (offset, value) in [(68, 144), (70, 111), (106, 2), (126, 1), (132, 1)] {
        m.ram.set_w(global(offset), value);
    }
    banks(m, 0, 0);
    m.residue.d[1] = 0;
    video::build_shadow(&mut m.ram);
    video::upload_shadow(m);
    m.ram.set_w(global(44), 1);
}
/// Routine 0x13f50: clear both scroll tables.
fn clear_scroll(m: &mut Machine) {
    for offset in [114, 116] {
        m.ram.set_w(global(offset), 0);
    }
    for control in [0xcf, 0xdf] {
        m.vdp.write(5, 0xc2);
        m.vdp.write(4, control);
        m.vdp.write(5, 0xc4);
        m.vdp.write(4, 0);
        for _ in 0..192 {
            m.vdp.write(2, 0);
        }
    }
}
/// Routines 0x139fc / 0x13a18: fill either plane, respecting tile mode.
fn fill(m: &mut Machine, plane: u8, tile: u16) {
    m.vdp.write(5, 0xc0);
    m.vdp.write(4, plane);
    m.vdp.write(4, 0x80);
    let mode = m.ram.w(global(106));
    for _ in 0..if mode == 1 { 1024 } else { 2048 } {
        m.vdp.write(0, tile as u8);
        if mode != 0 {
            m.vdp.write(0, (tile >> 8) as u8);
        }
    }
}
/// Routine 0x3dfe8 via 0x3504: load sixteen palette groups from ROM.
fn scene_palettes(m: &mut Machine, p: &Program) {
    for (group, index) in [
        256, 257, 258, 259, 448, 449, 450, 451, 912, 913, 914, 915, 452, 453, 454, 455,
    ]
    .into_iter()
    .enumerate()
    {
        let source = 0x37fc + 48 * index;
        for i in 0..48 {
            m.ram
                .set_b(0x409000 + 48 * group as u32 + i, p.b(source + i));
        }
    }
    m.ram.set_w(global(72), 65535);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | 15;
}
/// Routine 0x3fcfe: draw the ROM rectangle, one vertical column per pass.
pub fn draw_background(m: &mut Machine, p: &Program, plane_b: bool) {
    let mut at = 0x3fd54;
    for column in 0..36 {
        for row in 0..28 {
            m.vdp.write(5, 0xc0);
            m.vdp.write(4, (27 - row) | if plane_b { 64 } else { 0 });
            m.vdp.write(4, 128 + column);
            m.vdp.write(0, p.b(at));
            at += 1;
        }
    }
}
/// Routine 0x3e396: initialize, run and remove the first instructions scene.
pub fn scene(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(t + STATE) {
        0 => {
            m.ram.set_w(global(44), 0);
            advance(m, t);
        }
        1 => {
            reset_video(m);
            clear_scroll(m);
            for (offset, value) in [
                (44, 0),
                (106, 0),
                (124, 1),
                (126, 0),
                (128, 1),
                (130, 0),
                (134, 4),
                (136, 4),
                (132, 0),
                (68, 288),
                (70, 224),
                (46, 0),
            ] {
                m.ram.set_w(global(offset), value);
            }
            m.ram.set_l(global(48), 0x80000);
            m.ram.set_l(global(52), 0xb0000);
            m.ram.set_l(
                global(56),
                if m.ram.w(t + VARIANT) == 0 {
                    0xe8000
                } else {
                    0xe0000
                },
            );
            spawn(m, t, 2, 0x3dfda);
            advance(m, t);
        }
        2 => {
            fill(m, 0, 255);
            fill(m, 64, 255);
            sound(m, p, 0x4000 | 401);
            advance(m, t);
        }
        3 => {
            banks(m, 0, 2);
            scene_palettes(m, p);
            black_background(m, p, t);
            draw_background(m, p, true);
            m.residue.d[2] = (m.residue.d[2] & 0xffff0000) | 28;
            m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | 36;
            m.residue.d[4] &= 0xffff0000;
            m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | 1;
            for handler in [0x3e538, 0x3e670, 0x3e6d4, 0x3e738, 0x3e79c, 0x3e49c] {
                spawn(m, t, 3, handler);
            }
            m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | 400;
            if let Some(child) = spawn(m, t, 3, 0x3fb8a) {
                m.ram.set_w(child + COUNTDOWN, 400);
            }
            spawn(m, t, 2, 0x3fc46);
            m.ram.set_w(global(44), 1);
            advance(m, t);
        }
        4 => {
            if m.ram.w(t + COMPLETE) != 0
                || (m.ram.w(global(214)) != 0 && m.ram.b(global(37)) & 16 != 0)
                || (m.ram.w(global(216)) != 0 && m.ram.b(global(39)) & 16 != 0)
            {
                advance(m, t);
            }
        }
        5 => {
            m.ram.set_w(global(44), 0);
            credits::reset_machine_sound(m);
            // Valid scene tasks have a complete task tree.
            if let Err(fault) = tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t) {
                m.halt = Some(ncv2_core::system::Halt::CpuFault {
                    address: match fault {
                        tasks::Fatal::AddressError { address } => address,
                        tasks::Fatal::HasChildren { .. } => 0x344c,
                    },
                });
                return;
            }
            if let Err(fault) = tasks::kill(&mut m.ram, t) {
                m.halt = Some(ncv2_core::system::Halt::CpuFault {
                    address: match fault {
                        tasks::Fatal::AddressError { address } => address,
                        tasks::Fatal::HasChildren { .. } => 0x344c,
                    },
                });
            }
        }
        _ => {}
    }
}
/// Routine 0x146b4: submit a sound request, preserving the caller's registers.
fn sound(m: &mut Machine, p: &Program, code: u16) {
    if code != 16650 && m.ram.w(global(182)) != 0 && m.ram.w(global(240)) == 0 {
        return;
    }
    let channel = u32::from(p.b(0x1481e + u32::from(code & 1023)));
    m.ram.set_w(global(864) + 2 * channel, code);
}

/// Animation clock local.
const CLOCK: u32 = 60;
/// Movement speed, shifted left eight bits for 16.16 positions.
const SPEED: u32 = 64;
/// Routine 0x3ed90: advance Pac-Man's four-frame animation.
fn pac_animation(m: &mut Machine, p: &Program, t: u32, base: u16) {
    let clock = m.ram.w(t + CLOCK).wrapping_add(1) & 15;
    m.ram.set_w(t + CLOCK, clock);
    let frame = u16::from(p.b(0x3edbe + u32::from(clock >> 2)));
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(frame);
    m.ram.set_w(t + PATTERN, base.wrapping_add(frame));
}
/// Routine 0x3f462: obtain the fixed-point movement delta.
fn delta(m: &Machine, t: u32) -> u32 {
    u32::from(m.ram.w(t + SPEED)) << 8
}
/// Routine 0x3f6ac: spawn the first following sprite.
fn follower(m: &mut Machine, t: u32, offset: u16) {
    if let Some(child) = spawn(m, t, 3, 0x3f6c8) {
        m.ram.set_w(child + X_OFFSET, offset);
    }
}
/// Routine 0x3e49c: Pac-Man crossing the instructions scene (inferred).
pub fn pacman(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(t + STATE) {
        0 => {
            for (field, value) in [
                (Y, 296),
                (X, 147),
                (ATTRIBUTES, 1),
                (PRIORITY_WORD, 32),
                (COLOUR, 4),
                (VISIBLE, 1),
                (SPEED, 304),
            ] {
                m.ram.set_w(t + field, value);
            }
            m.residue.d[1] = (-8i32) as u32;
            follower(m, t, 65528);
            advance(m, t);
        }
        1 => {
            pac_animation(m, p, t, 60);
            m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_sub(delta(m, t)));
            let parent = m.ram.l(t + PARENT);
            if m.ram.w(parent + RETURN) != 0 {
                m.ram.set_w(t + SPEED, 336);
                advance(m, t);
            }
        }
        2 => {
            pac_animation(m, p, t, 52);
            m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_add(delta(m, t)));
        }
        _ => {}
    }
    let parent = m.ram.l(t + PARENT);
    m.ram.set_w(
        parent + PAC_POSITION,
        m.ram.w(t + Y).wrapping_add(m.ram.w(t + Y_OFFSET)),
    );
}

/// Routine 0x3f798: create the floating score object (inferred).
fn score(m: &mut Machine, t: u32, kind: u16) {
    if let Some(child) = spawn(m, t, 3, 0x3f7ca) {
        m.ram.set_w(child + GLYPH_INDEX, kind);
        m.ram.set_w(child + Y, m.ram.w(t + Y).wrapping_sub(8));
        m.ram.set_w(
            child + X,
            m.ram.w(t + X).wrapping_add(m.ram.w(t + X_OFFSET)),
        );
    }
}
/// Routine 0x3e538: demonstration enemy and its falling animation (inferred).
pub fn enemy(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(t + STATE) {
        0 => {
            for (field, value) in [
                (GHOST_KIND, 4),
                (Y, 256),
                (X, 139),
                (X_OFFSET, 9),
                (ATTRIBUTES, 1),
                (PRIORITY_WORD, 32),
                (COLOUR, 14),
                (VISIBLE, 1),
                (SPEED, 259),
            ] {
                m.ram.set_w(t + field, value);
            }
            m.residue.d[1] = 0;
            follower(m, t, 0);
            advance(m, t);
        }
        1 => {
            let clock = m.ram.w(t + CLOCK);
            let index = clock >> 2;
            m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(index);
            m.ram.set_b(t + CODE, p.b(0x3f03c + u32::from(index)));
            m.ram
                .set_w(t + PATTERN, m.ram.w(t + PATTERN).wrapping_add(160));
            m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_sub(delta(m, t)));
            m.ram.set_w(t + CLOCK, clock.wrapping_add(1) & 15);
            let parent = m.ram.l(t + PARENT);
            if m.ram.w(parent + PAC_POSITION).wrapping_sub(5) < m.ram.w(t + Y) {
                if !descendants(m, p, t) {
                    return;
                }
                m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | 1;
                score(m, t, 1);
                for (field, value) in [(ATTRIBUTES, 0), (PATTERN, 80), (COLOUR, 0)] {
                    m.ram.set_w(t + field, value);
                }
                m.ram.set_w(t + Y, m.ram.w(t + Y).wrapping_sub(4));
                m.ram.set_w(t + X, m.ram.w(t + X).wrapping_sub(4));
                m.ram.set_w(parent + ENEMY_EATEN, 1);
                sound(m, p, 0x4000 | 308);
                sound(m, p, 0x4000 | 349);
                m.ram.set_w(t + CLOCK, 16384);
                advance(m, t);
            }
        }
        2 => {
            let random = tasks::random(&mut m.ram);
            m.ram.set_w(
                t + Y,
                m.ram
                    .w(t + Y)
                    .wrapping_add(if random & 0x8000 == 0 { 65535 } else { 1 }),
            );
            m.ram.set_w(t + X, m.ram.w(t + X).wrapping_add(2));
            let angle = m.ram.w(t + CLOCK);
            let (sin, cos) = crate::round_banner::vector(p, angle);
            m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(sin);
            m.residue.d[2] = ((cos as i16 as i32).wrapping_mul(4)) as u32;
            m.ram
                .set_l(t + Y, m.ram.l(t + Y).wrapping_add(m.residue.d[2]));
            m.ram.set_w(t + CLOCK, angle.wrapping_add(2048));
            if m.ram.w(t + X) >= 304 {
                kill(m, t);
            }
        }
        _ => {}
    }
}
/// Routine 0x34a2: remove descendants, retaining an original CPU fault.
fn descendants(m: &mut Machine, p: &Program, t: u32) -> bool {
    if tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).is_err() {
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x34a2 });
        return false;
    }
    true
}
/// Routine 0x344c: remove a childless task.
fn kill(m: &mut Machine, t: u32) {
    if tasks::kill(&mut m.ram, t).is_err() {
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x344c });
    }
}

/// Routine 0x3f426: change the ghost's vertical offset (inferred).
fn ghost_bob(m: &mut Machine, p: &Program, t: u32) {
    let clock = m.ram.w(t + CLOCK).wrapping_add(1) & 31;
    m.ram.set_w(t + CLOCK, clock);
    let index = clock >> 1;
    let offset = u16::from(p.b(0x3f44e + u32::from(index)));
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(offset);
    m.ram.set_w(t + X_OFFSET, offset);
}
/// Routine 0x3f440: select the ghost animation frame (inferred).
fn ghost_frame(m: &mut Machine, p: &Program, t: u32) {
    let index = m.ram.w(t + CLOCK) >> 3;
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(index);
    m.ram.set_b(t + CODE, p.b(0x3f45e + u32::from(index)));
}
/// Routine 0x146f4: stop a sound channel.
fn stop_sound(m: &mut Machine, p: &Program, code: u16) {
    let channel = u32::from(p.b(0x1481e + u32::from(code & 1023)));
    m.ram.set_w(global(864) + channel * 2, 0);
    m.ram.set_w(0x400100 + channel * 2, 0);
}
/// Routines 0x3e670, 0x3e6d4, 0x3e738, 0x3e79c: four demonstration ghosts.
fn ghost(m: &mut Machine, p: &Program, t: u32, kind: u16) {
    match m.ram.w(t + STATE) {
        0 => {
            let colour = [6, 7, 12, 13][kind as usize];
            for (field, value) in [
                (GHOST_KIND, kind),
                (Y, 336 + 24 * kind),
                (X, 139),
                (ATTRIBUTES, 1),
                (PRIORITY_WORD, 32),
                (COLOUR, colour),
                (VISIBLE, 1),
                (SPEED, 312),
            ] {
                m.ram.set_w(t + field, value);
            }
            m.residue.d[1] = 0;
            follower(m, t, 0);
            if kind != 0 {
                m.ram.set_w(t + CLOCK, [0, 8, 4, 12][kind as usize]);
            }
            advance(m, t);
        }
        1 => {
            ghost_bob(m, p, t);
            ghost_frame(m, p, t);
            m.ram
                .set_w(t + PATTERN, m.ram.w(t + PATTERN).wrapping_add(96));
            m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_sub(delta(m, t)));
            if m.ram.w(m.ram.l(t + PARENT) + 78) != 0 {
                m.ram.set_w(t + X_OFFSET, 8);
                m.ram.set_w(t + CLOCK, 0);
                advance(m, t);
            }
        }
        2 => {
            m.ram
                .set_w(t + PATTERN, (m.ram.w(t + CLOCK) >> 3).wrapping_add(204));
            m.ram.set_w(t + CLOCK, m.ram.w(t + CLOCK).wrapping_add(1));
            if m.ram.w(t + CLOCK) >= 17 {
                for (field, value) in [(COLOUR, 14), (X_OFFSET, 8), (PATTERN, 150), (SPEED, 112)] {
                    m.ram.set_w(t + field, value);
                }
                if m.ram.w(t + GHOST_KIND) == 0 {
                    let parent = m.ram.l(t + PARENT);
                    m.ram.set_w(parent + RETURN, 1);
                }
                advance(m, t);
            }
        }
        3 => {
            m.ram
                .set_w(t + CLOCK, m.ram.w(t + CLOCK).wrapping_add(3) & 31);
            ghost_frame(m, p, t);
            m.ram
                .set_w(t + PATTERN, m.ram.w(t + PATTERN).wrapping_add(150));
            let parent = m.ram.l(t + PARENT);
            if m.ram.w(parent + GHOST_EATEN) == 0 {
                m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_add(delta(m, t)));
            }
            if m.ram.w(t + Y).wrapping_add(m.ram.w(t + Y_OFFSET)) < m.ram.w(parent + PAC_POSITION) {
                if !descendants(m, p, t) {
                    return;
                }
                sound(m, p, 0x4000 | 308);
                m.ram.set_w(parent + GHOST_EATEN, 1);
                if m.ram.w(t + GHOST_KIND) == 3 {
                    stop_sound(m, p, 349);
                }
                let kind = m.ram.w(t + GHOST_KIND);
                let value = (kind & 0xff00) | u16::from(p.b(0x3e926 + u32::from(kind)));
                m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(value);
                score(m, t, value);
                m.ram.set_w(t + Y, m.ram.w(t + Y).wrapping_sub(4));
                for (field, value) in [(ATTRIBUTES, 0), (COLOUR, 0), (PATTERN, 69)] {
                    m.ram.set_w(t + field, value);
                }
                m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | 4;
                // Routine 0x3f72e: allocate the following eyes sprite.
                if let Some(child) = spawn(m, t, 3, 0x3f74a) {
                    m.ram.set_w(child + X_OFFSET, 4);
                }
                advance(m, t);
            }
        }
        4 => {
            m.ram.set_w(t + SPEED, m.ram.w(t + SPEED).wrapping_add(32));
            let old = m.ram.l(t + Y);
            let step = delta(m, t);
            m.ram.set_l(t + Y, old.wrapping_sub(step));
            if old < step {
                advance(m, t);
            }
        }
        // The original sixth branch is a bare RTS.
        _ => {}
    }
}
/// Routine 0x3e670: ghost three.
pub fn ghost_three(m: &mut Machine, p: &Program, t: u32) {
    ghost(m, p, t, 3);
}
/// Routine 0x3e6d4: ghost two.
pub fn ghost_two(m: &mut Machine, p: &Program, t: u32) {
    ghost(m, p, t, 2);
}
/// Routine 0x3e738: ghost one.
pub fn ghost_one(m: &mut Machine, p: &Program, t: u32) {
    ghost(m, p, t, 1);
}
/// Routine 0x3e79c: ghost zero.
pub fn ghost_zero(m: &mut Machine, p: &Program, t: u32) {
    ghost(m, p, t, 0);
}

/// Routine 0x3f6c8: follow a parent sprite, selecting one of three patterns.
pub fn following_sprite(m: &mut Machine, _: &Program, t: u32) {
    if m.ram.w(t + STATE) == 0 {
        for (field, value) in [(ATTRIBUTES, 1), (COLOUR, 7), (VISIBLE, 1)] {
            m.ram.set_w(t + field, value);
        }
        advance(m, t);
    }
    let parent = m.ram.l(t + PARENT);
    m.ram.set_w(t + Y, m.ram.w(parent + Y));
    m.ram.set_w(t + X, m.ram.w(parent + X).wrapping_add(5));
    m.ram.set_w(
        t + PRIORITY_WORD,
        m.ram.w(parent + PRIORITY_WORD).wrapping_add(1),
    );
    let offset = m.ram.w(parent + X_OFFSET);
    m.ram.set_w(
        t + PATTERN,
        85 + u16::from(offset >= 8) + u16::from(offset >= 10),
    );
    m.ram.set_w(t + VISIBLE, m.ram.w(t + VISIBLE) ^ 1);
}
/// Routine 0x3f74a: follow the parent with a fixed sprite pattern.
pub fn following_eyes(m: &mut Machine, _: &Program, t: u32) {
    if m.ram.w(t + STATE) == 0 {
        for (field, value) in [(ATTRIBUTES, 1), (COLOUR, 7), (VISIBLE, 1)] {
            m.ram.set_w(t + field, value);
        }
        advance(m, t);
    }
    let parent = m.ram.l(t + PARENT);
    m.ram.set_w(t + Y, m.ram.w(parent + Y).wrapping_add(3));
    m.ram.set_w(t + X, m.ram.w(parent + X).wrapping_add(5));
    m.ram.set_w(
        t + PRIORITY_WORD,
        m.ram.w(parent + PRIORITY_WORD).wrapping_add(1),
    );
    m.ram.set_w(t + PATTERN, 88);
    m.ram.set_w(t + VISIBLE, m.ram.w(t + VISIBLE) ^ 1);
}
/// Routine 0x3f7ca: rise and blink for sixty-one updates, then remove children.
pub fn floating_score(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(t + STATE) == 0 {
        for (field, value) in [
            (ATTRIBUTES, 0),
            (PRIORITY_WORD, 16),
            (VISIBLE, 1),
            (COUNTDOWN, 60),
        ] {
            m.ram.set_w(t + field, value);
        }
        m.ram
            .set_w(t + PATTERN, m.ram.w(t + GLYPH_INDEX).wrapping_add(96));
        spawn(m, t, 3, 0x3f84c);
        advance(m, t);
    }
    let clock = m.ram.w(t + CLOCK).wrapping_add(1) & 3;
    m.ram.set_w(t + CLOCK, clock);
    m.ram.set_w(t + COLOUR, if clock & 2 == 0 { 3 } else { 0 });
    m.ram.set_l(t + X, m.ram.l(t + X).wrapping_add(16384));
    let countdown = m.ram.w(t + COUNTDOWN);
    m.ram.set_w(t + COUNTDOWN, countdown.wrapping_sub(1));
    if countdown == 0 && descendants(m, p, t) {
        kill(m, t);
    }
}
/// Routine 0x3f84c: attach the score's second sprite to its parent.
pub fn score_sprite(m: &mut Machine, _: &Program, t: u32) {
    let parent = m.ram.l(t + PARENT);
    if m.ram.w(t + STATE) == 0 {
        for (field, value) in [
            (ATTRIBUTES, 0),
            (
                PATTERN,
                if m.ram.w(parent + GLYPH_INDEX) < 10 {
                    105
                } else {
                    109
                },
            ),
            (VISIBLE, 1),
        ] {
            m.ram.set_w(t + field, value);
        }
        advance(m, t);
    }
    m.ram.set_w(
        t + Y,
        m.ram.w(parent + Y).wrapping_add(m.ram.w(parent + Y_OFFSET)),
    );
    m.ram.set_w(t + Y_OFFSET, 8);
    for field in [X, X_OFFSET, COLOUR, PRIORITY_WORD] {
        m.ram.set_w(t + field, m.ram.w(parent + field));
    }
}

/// Routines 0x3e1ac / 0x3e292 via 0x3624: animate all sixteen palettes.
fn fade_palettes(m: &mut Machine, t: u32, alternate: bool) {
    for group in 0..16 {
        let index = match group {
            0..=3 => 256 + group,
            4..=7 => 444 + group,
            8..=11 => {
                if alternate {
                    444 + group
                } else {
                    904 + group
                }
            }
            _ => {
                if alternate {
                    900 + group
                } else {
                    440 + group
                }
            }
        };
        ncv2_core::system::palette_fade::spawn_out(m, t, index, group, 768);
    }
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | 15;
    m.residue.d[2] = (m.residue.d[2] & 0xffff0000) | 768;
}
/// Routine 0x3fb8a: stop the demonstration and wait for its palette tasks.
pub fn outro(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(t + STATE) {
        0 | 1 => {
            if m.ram.w(t + STATE) == 0 {
                advance(m, t);
            }
            let countdown = m.ram.w(t + COUNTDOWN);
            m.ram.set_w(t + COUNTDOWN, countdown.wrapping_sub(1));
            if countdown == 0 {
                if m.ram.w(SOUND_REQUEST) == m.ram.w(SOUND_ACK) {
                    m.ram.set_w(SOUND_COMMAND, (-522i16) as u16);
                    m.ram.set_w(SOUND_COMMAND + 2, (-16192i16) as u16);
                    m.ram.set_l(SOUND_REQUEST, 256);
                }
                sound(m, p, 0x2000 | 401);
                let parent = m.ram.l(t + PARENT);
                fade_palettes(m, t, m.ram.w(parent + VARIANT) != 0);
                advance(m, t);
            }
        }
        2 if m.ram.w(t + CHILDREN) == 0 => {
            let parent = m.ram.l(t + PARENT);
            m.ram.set_w(parent + COMPLETE, 1);
            kill(m, t);
        }
        _ => {}
    }
}
/// Routine 0x3fc46: allocate twelve sprites along the scene's lower edge.
pub fn lower_edge(m: &mut Machine, _: &Program, t: u32) {
    if m.ram.w(t + STATE) == 0 {
        m.ram.set_w(t + Y, 33);
        m.ram.set_w(t + X, 240);
        for index in (0..12).rev() {
            if let Some(child) = spawn(m, t, 3, 0x3fc8e) {
                m.ram.set_w(child + GLYPH_INDEX, index);
            }
        }
        m.residue.d[1] = 65535;
        advance(m, t);
    }
}
/// Routine 0x3fc8e: position one lower-edge sprite using its ROM pattern.
pub fn edge_sprite(m: &mut Machine, p: &Program, t: u32) {
    let parent = m.ram.l(t + PARENT);
    if m.ram.w(t + STATE) == 0 {
        let grandparent = m.ram.l(parent + PARENT);
        for (field, value) in [
            (ATTRIBUTES, 1),
            (PRIORITY_WORD, 4),
            (
                COLOUR,
                if m.ram.w(grandparent + VARIANT) == 0 {
                    13
                } else {
                    9
                },
            ),
            (VISIBLE, 1),
        ] {
            m.ram.set_w(t + field, value);
        }
        let index = u32::from(m.ram.w(t + GLYPH_INDEX));
        m.ram.set_b(t + CODE, p.b(0x3fcf2 + index));
        m.ram
            .set_w(t + PATTERN, m.ram.w(t + PATTERN).wrapping_add(143));
        advance(m, t);
    }
    let offset = m.ram.w(t + GLYPH_INDEX).wrapping_shl(4);
    m.ram.set_w(t + Y, offset.wrapping_add(m.ram.w(parent + Y)));
    m.ram.set_w(t + X, m.ram.w(parent + X));
}

/// Routines 0x3f49c / 0x3f51c: bobbing props, removed by parent events.
fn prop(m: &mut Machine, p: &Program, t: u32, second: bool) {
    if m.ram.w(t + STATE) == 0 {
        for (field, value) in [
            (Y, if second { 200 } else { 60 }),
            (X, 137),
            (ATTRIBUTES, 2),
            (PATTERN, if second { 191 } else { 190 }),
            (COLOUR, 6),
            (PRIORITY_WORD, 224),
            (VISIBLE, 1),
        ] {
            m.ram.set_w(t + field, value);
        }
        spawn(m, t, 3, 0x3f59c);
        advance(m, t);
    }
    let clock = m.ram.w(t + CLOCK).wrapping_add(1) & 63;
    m.ram.set_w(t + CLOCK, clock);
    m.ram
        .set_b(t + X_OFFSET + 1, p.b(0x3f5ea + u32::from(clock >> 2)));
    if m.ram.w(m.ram.l(t + PARENT) + if second { 82 } else { 80 }) != 0 && descendants(m, p, t) {
        kill(m, t);
    }
}
/// Routine 0x3f49c: first prop.
pub fn first_prop(m: &mut Machine, p: &Program, t: u32) {
    prop(m, p, t, false);
}
/// Routine 0x3f51c: second prop.
pub fn second_prop(m: &mut Machine, p: &Program, t: u32) {
    prop(m, p, t, true);
}
/// Routine 0x3f59c: prop's attached sprite.
pub fn prop_sprite(m: &mut Machine, _: &Program, t: u32) {
    if m.ram.w(t + STATE) == 0 {
        for (field, value) in [
            (ATTRIBUTES, 2),
            (PATTERN, 183),
            (COLOUR, 6),
            (PRIORITY_WORD, 24),
            (VISIBLE, 1),
        ] {
            m.ram.set_w(t + field, value);
        }
        advance(m, t);
    }
    let parent = m.ram.l(t + PARENT);
    for field in [Y, X, Y_OFFSET, X_OFFSET] {
        m.ram.set_w(t + field, m.ram.w(parent + field));
    }
    m.ram.set_w(t + X, m.ram.w(t + X).wrapping_add(16));
}
/// Routine 0x3f5fa: rotate seven palette colours every other update.
pub fn cycle_colours(m: &mut Machine, _: &Program, t: u32) {
    if m.ram.w(t + STATE) == 0 {
        advance(m, t);
    }
    let clock = m.ram.w(t + CLOCK) ^ 1;
    m.ram.set_w(t + CLOCK, clock);
    if clock == 0 {
        let first = [m.ram.b(0x40913b), m.ram.b(0x40913c), m.ram.b(0x40913d)];
        for i in 0..18 {
            m.ram.set_b(0x40913b + i, m.ram.b(0x40913e + i));
        }
        for (i, value) in first.into_iter().enumerate() {
            m.ram.set_b(0x40914d + i as u32, value);
        }
        for (reg, value) in [(1, first[1]), (2, first[2])] {
            m.residue.d[reg] = (m.residue.d[reg] & 0xffffff00) | u32::from(value);
        }
        m.residue.d[7] &= 0xffff0000;
        m.ram.set_w(global(72), m.ram.w(global(72)) | 64);
    }
}
/// Routine 0x3f63e: stationary alternating-colour animation.
pub fn stationary_effect(m: &mut Machine, _: &Program, t: u32) {
    if m.ram.w(t + STATE) == 0 {
        let parent = m.ram.l(t + PARENT);
        m.ram.set_w(t + Y, m.ram.w(parent + Y));
        m.ram.set_w(
            t + X,
            m.ram
                .w(parent + X)
                .wrapping_add(m.ram.w(parent + X_OFFSET))
                .wrapping_add(16),
        );
        for (field, value) in [(ATTRIBUTES, 1), (PRIORITY_WORD, 16), (VISIBLE, 1)] {
            m.ram.set_w(t + field, value);
        }
        advance(m, t);
    }
    let timer = m.ram.w(t + COUNTDOWN);
    m.ram.set_w(t + COUNTDOWN, timer.wrapping_sub(1));
    if timer == 0 {
        m.ram.set_w(t + COUNTDOWN, 2);
        let clock = m.ram.w(t + CLOCK).wrapping_sub(1) & 3;
        m.ram.set_w(t + CLOCK, clock);
        m.ram.set_w(t + PATTERN, clock + 139);
    }
    let colour = m.ram.w(t + 68) ^ 1;
    m.ram.set_w(t + 68, colour);
    m.ram.set_w(t + COLOUR, colour.wrapping_add(4));
}
/// Routine 0x3f8c6: emit particles until the parent sets its +72 flag.
pub fn particle_emitter(m: &mut Machine, _: &Program, t: u32) {
    let parent = m.ram.l(t + PARENT);
    let state = m.ram.w(t + STATE);
    if state == 0 {
        m.ram.set_w(parent + 72, 0);
        advance(m, t);
    }
    if state <= 1 {
        if m.ram.w(parent + 72) != 0 {
            advance(m, t);
            return;
        }
        for (field, offset) in [(Y, Y_OFFSET), (X, X_OFFSET)] {
            m.ram.set_w(
                t + field,
                m.ram
                    .w(parent + field)
                    .wrapping_add(m.ram.w(parent + offset)),
            );
        }
        let timer = m.ram.w(t + COUNTDOWN);
        m.ram.set_w(t + COUNTDOWN, timer.wrapping_sub(1));
        if timer == 0 {
            spawn(m, t, 3, 0x3f94c);
            m.ram.set_w(t + COUNTDOWN, 2);
        }
    } else if state == 2 && m.ram.w(t + CHILDREN) == 0 {
        kill(m, t);
    }
}
/// Routine 0x3f94c: drifting particle with two animation phases.
pub fn particle(m: &mut Machine, p: &Program, t: u32) {
    let state = m.ram.w(t + STATE);
    if state == 0 {
        let parent = m.ram.l(t + PARENT);
        for field in [Y, X] {
            m.ram.set_w(t + field, m.ram.w(parent + field));
        }
        for (field, value) in [(ATTRIBUTES, 1), (PRIORITY_WORD, 48), (68, 0)] {
            m.ram.set_w(t + field, value);
        }
        advance(m, t);
        return;
    }
    if state == 1 {
        m.ram.set_w(t + VISIBLE, 1);
        advance(m, t);
    }
    if state <= 2 {
        let step = (tasks::random(&mut m.ram) as i16 as i32).wrapping_mul(2) as u32;
        m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_add(step));
    } else {
        for (field, value) in [(Y_OFFSET, 65531), (X_OFFSET, 65531), (ATTRIBUTES, 0)] {
            m.ram.set_w(t + field, value);
        }
    }
    m.ram.set_l(t + X, m.ram.l(t + X).wrapping_sub(16384));
    let clock = m.ram.w(t + CLOCK);
    m.ram.set_b(t + CODE, p.b(0x3f9de + u32::from(clock >> 3)));
    let colour = m.ram.w(t + 68);
    m.ram.set_w(
        t + COLOUR,
        colour.wrapping_add(if state <= 2 { 4 } else { 8 }),
    );
    m.ram.set_w(t + 68, colour ^ 1);
    let clock = clock.wrapping_add(if state <= 2 { 3 } else { 8 });
    m.ram.set_w(t + CLOCK, clock);
    if state <= 2 {
        if clock >= 32 {
            advance(m, t);
        }
    } else if clock >= 54 {
        kill(m, t);
    }
}

/// Routines 0x3f46c / 0x3f47c / 0x3f48c: clamp a position and advance.
fn clamp_position(m: &mut Machine, t: u32, field: u32, target: u16, increasing: bool) {
    let position = m.ram.w(t + field);
    if if increasing {
        position > target
    } else {
        position <= target
    } {
        m.ram.set_w(t + field, target);
        advance(m, t);
    }
}
/// Routines 0x3f3da / 0x3f400: turn the ghost at a corner.
fn turn_frame(m: &mut Machine, t: u32, horizontal: bool) {
    let (field, limit, pattern) = if horizontal {
        (X, 143, 96)
    } else {
        (Y, 181, 100)
    };
    if m.ram.w(t + field) < limit && m.ram.w(t + CLOCK) & 1 == 0 && m.ram.w(t + PATTERN) != pattern
    {
        m.ram.set_w(
            t + PATTERN,
            if horizontal {
                m.ram.w(t + PATTERN).wrapping_sub(1)
            } else {
                m.ram.w(t + PATTERN).wrapping_add(1)
            },
        );
    }
}
/// Routines 0x3f040 / 0x3f0ae / 0x3f11c / 0x3f18a: alternate-scene ghosts.
fn alternate_ghost(m: &mut Machine, p: &Program, t: u32, kind: u16) {
    let parent = m.ram.l(t + PARENT);
    match m.ram.w(t + STATE) {
        0 => {
            for (field, value) in [
                (GHOST_KIND, kind),
                (Y, 320 + 20 * kind),
                (X, 187),
                (ATTRIBUTES, 1),
                (PRIORITY_WORD, 32),
                (COLOUR, 6 + kind),
                (VISIBLE, 1),
                (SPEED, 320),
            ] {
                m.ram.set_w(t + field, value);
            }
            if kind != 0 {
                m.ram.set_w(t + CLOCK, [0, 8, 4, 12][kind as usize]);
            }
            m.residue.d[1] = 0;
            follower(m, t, 0);
            advance(m, t);
        }
        1 => {
            ghost_bob(m, p, t);
            if m.ram.w(t + Y) < 181 {
                turn_frame(m, t, false);
            } else {
                ghost_frame(m, p, t);
                m.ram
                    .set_w(t + PATTERN, m.ram.w(t + PATTERN).wrapping_add(96));
            }
            m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_sub(delta(m, t)));
            clamp_position(m, t, Y, 177, false);
        }
        2 => {
            ghost_bob(m, p, t);
            turn_frame(m, t, m.ram.w(t + X) < 143);
            m.ram.set_l(t + X, m.ram.l(t + X).wrapping_sub(delta(m, t)));
            clamp_position(m, t, X, 139, false);
        }
        3 => {
            ghost_bob(m, p, t);
            turn_frame(m, t, true);
            m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_sub(delta(m, t)));
            if m.ram.w(t + PATTERN) == 96 {
                advance(m, t);
            }
        }
        4 => {
            ghost_bob(m, p, t);
            ghost_frame(m, p, t);
            m.ram
                .set_w(t + PATTERN, m.ram.w(t + PATTERN).wrapping_add(96));
            m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_sub(delta(m, t)));
            if m.ram.w(t + Y).wrapping_add(m.ram.w(t + Y_OFFSET)) < m.ram.w(parent + PAC_POSITION) {
                spawn(m, t, 3, 0x3f63e);
                m.ram.set_w(t + COUNTDOWN, 0);
                m.ram.set_w(t + CLOCK, 0);
                advance(m, t);
            }
        }
        5 => {
            let timer = m.ram.w(t + COUNTDOWN);
            m.ram.set_w(t + COUNTDOWN, timer.wrapping_sub(1));
            if timer == 0 {
                m.ram.set_w(t + COUNTDOWN, m.ram.w(t + CLOCK));
                let pattern = m.ram.w(t + PATTERN).wrapping_add(1);
                m.ram.set_w(t + PATTERN, pattern);
                if pattern == 108 {
                    m.ram.set_w(t + PATTERN, 96);
                    m.ram.set_w(t + CLOCK, m.ram.w(t + CLOCK).wrapping_add(1));
                }
            }
            if m.ram.w(parent + ENEMY_EATEN) != 0 {
                for (field, value) in [(COLOUR, 10), (X_OFFSET, 8), (PATTERN, 144), (SPEED, 112)] {
                    m.ram.set_w(t + field, value);
                }
                if !descendants(m, p, t) {
                    return;
                }
                m.residue.d[1] = 0;
                follower(m, t, 0);
                advance(m, t);
            }
        }
        6 => {
            m.ram
                .set_w(t + CLOCK, m.ram.w(t + CLOCK).wrapping_add(3) & 31);
            ghost_frame(m, p, t);
            m.ram
                .set_w(t + PATTERN, m.ram.w(t + PATTERN).wrapping_add(144));
            m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_sub(delta(m, t)));
            if m.ram.w(t + Y).wrapping_add(m.ram.w(t + Y_OFFSET)) >= m.ram.w(parent + PAC_POSITION)
            {
                if !descendants(m, p, t) {
                    return;
                }
                sound(m, p, 0x4000 | 308);
                let kind = m.ram.w(t + GHOST_KIND);
                if kind == 0 {
                    stop_sound(m, p, 349);
                }
                let glyph = (kind & 0xff00) | u16::from(p.b(0x3f3b8 + u32::from(kind)));
                m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(glyph);
                score(m, t, glyph);
                m.ram.set_w(t + Y, m.ram.w(t + Y).wrapping_sub(4));
                for (field, value) in [(ATTRIBUTES, 0), (COLOUR, 0), (CLOCK, 0), (PATTERN, 68)] {
                    m.ram.set_w(t + field, value);
                }
                m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | 4;
                if let Some(child) = spawn(m, t, 3, 0x3f74a) {
                    m.ram.set_w(child + X_OFFSET, 4);
                }
                advance(m, t);
            }
        }
        7 => {
            let clock = m.ram.w(t + CLOCK);
            let clock = if clock == 0 { 23 } else { clock - 1 };
            m.ram.set_w(t + CLOCK, clock);
            m.ram.set_w(t + PATTERN, (clock >> 1).wrapping_add(68));
        }
        _ => {}
    }
}
/// Routine 0x3f040: alternate ghost three.
pub fn alternate_ghost_three(m: &mut Machine, p: &Program, t: u32) {
    alternate_ghost(m, p, t, 3);
}
/// Routine 0x3f0ae: alternate ghost two.
pub fn alternate_ghost_two(m: &mut Machine, p: &Program, t: u32) {
    alternate_ghost(m, p, t, 2);
}
/// Routine 0x3f11c: alternate ghost one.
pub fn alternate_ghost_one(m: &mut Machine, p: &Program, t: u32) {
    alternate_ghost(m, p, t, 1);
}
/// Routine 0x3f18a: alternate ghost zero.
pub fn alternate_ghost_zero(m: &mut Machine, p: &Program, t: u32) {
    alternate_ghost(m, p, t, 0);
}

/// Routine 0x3e960: second instructions scene and its shared setup/exit.
pub fn alternate_scene(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(t + STATE) != 3 {
        scene(m, p, t);
        return;
    }
    banks(m, 0, 3);
    for group in 0..16 {
        let index = match group {
            0..=3 => 256 + group,
            4..=11 => 444 + group,
            _ => 900 + group,
        };
        for i in 0..48 {
            m.ram
                .set_b(0x409000 + 48 * group + i, p.b(0x37fc + 48 * index + i));
        }
    }
    m.ram.set_w(global(72), 65535);
    black_background(m, p, t);
    let mut at = 0x40144;
    for column in 0..36 {
        for row in 0..28 {
            m.vdp.write(5, 0xc0);
            m.vdp.write(4, 64 | (27 - row));
            m.vdp.write(4, 128 + column);
            m.vdp.write(0, p.b(at));
            at += 1;
        }
    }
    for (reg, value) in [(1, 400), (2, 28), (3, 36), (4, 0), (5, 1)] {
        m.residue.d[reg] = (m.residue.d[reg] & 0xffff0000) | value;
    }
    for (kind, handler) in [
        (3, 0x3f49c),
        (3, 0x3f51c),
        (3, 0x3edc2),
        (3, 0x3f040),
        (3, 0x3f0ae),
        (3, 0x3f11c),
        (3, 0x3f18a),
        (3, 0x3eaa8),
        (2, 0x3f5fa),
    ] {
        spawn(m, t, kind, handler);
    }
    if let Some(child) = spawn(m, t, 3, 0x3fb8a) {
        m.ram.set_w(child + COUNTDOWN, 400);
    }
    spawn(m, t, 2, 0x3fc46);
    m.ram.set_w(global(44), 1);
    advance(m, t);
}
/// Routines 0x3efe2 / 0x3f008: enemy corner frames.
fn enemy_turn(m: &mut Machine, t: u32, horizontal: bool) {
    let (field, limit, pattern) = if horizontal {
        (X, 143, 160)
    } else {
        (Y, 181, 164)
    };
    if m.ram.w(t + field) < limit && m.ram.w(t + CLOCK) & 1 == 0 && m.ram.w(t + PATTERN) != pattern
    {
        let value = m.ram.w(t + PATTERN);
        m.ram.set_w(
            t + PATTERN,
            if horizontal {
                value.wrapping_sub(1)
            } else {
                value.wrapping_add(1)
            },
        );
    }
}
/// Routine 0x3f02e: enemy frame without advancing its clock.
fn enemy_frame(m: &mut Machine, p: &Program, t: u32, base: u16) {
    let index = m.ram.w(t + CLOCK) >> 2;
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(index);
    m.ram.set_b(t + CODE, p.b(0x3f03c + u32::from(index)));
    m.ram
        .set_w(t + PATTERN, m.ram.w(t + PATTERN).wrapping_add(base));
}
/// Routine 0x3edc2: alternate enemy turns twice before being eaten.
pub fn alternate_enemy(m: &mut Machine, p: &Program, t: u32) {
    let state = m.ram.w(t + STATE);
    if state == 0 {
        for (field, value) in [
            (GHOST_KIND, 4),
            (Y, 480),
            (X, 187),
            (X_OFFSET, 9),
            (ATTRIBUTES, 1),
            (PRIORITY_WORD, 32),
            (COLOUR, 10),
            (VISIBLE, 1),
            (SPEED, 288),
        ] {
            m.ram.set_w(t + field, value);
        }
        m.residue.d[1] = 0;
        follower(m, t, 0);
        advance(m, t);
        return;
    }
    if state == 6 {
        // The falling tail is shared with the first scene.
        m.ram.set_w(t + STATE, 2);
        enemy(m, p, t);
        m.ram.set_w(t + STATE, 6);
        return;
    }
    match state {
        1 => {
            if m.ram.w(t + Y) < 181 {
                enemy_turn(m, t, false);
            } else {
                enemy_frame(m, p, t, 160);
            }
        }
        2 => enemy_turn(m, t, false),
        3 => {
            if m.ram.w(t + X) < 143 {
                enemy_turn(m, t, true);
            } else {
                enemy_frame(m, p, t, 163);
            }
        }
        4 => enemy_turn(m, t, true),
        5 => enemy_frame(m, p, t, 160),
        _ => return,
    }
    let field = if state == 2 || state == 3 { X } else { Y };
    m.ram
        .set_l(t + field, m.ram.l(t + field).wrapping_sub(delta(m, t)));
    clamp_position(
        m,
        t,
        field,
        if field == X {
            139
        } else if state == 1 {
            177
        } else {
            48
        },
        false,
    );
    m.ram
        .set_w(t + CLOCK, m.ram.w(t + CLOCK).wrapping_add(1) & 15);
    if (state == 2 && m.ram.w(t + PATTERN) == 164) || (state == 4 && m.ram.w(t + PATTERN) == 160) {
        advance(m, t);
    }
    if state == 5 {
        let parent = m.ram.l(t + PARENT);
        if m.ram.w(t + Y).wrapping_add(m.ram.w(t + Y_OFFSET)) >= m.ram.w(parent + PAC_POSITION) {
            if !descendants(m, p, t) {
                return;
            }
            m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | 1;
            score(m, t, 1);
            for (field, value) in [(ATTRIBUTES, 0), (PATTERN, 80), (COLOUR, 0)] {
                m.ram.set_w(t + field, value);
            }
            for field in [Y, X] {
                m.ram.set_w(t + field, m.ram.w(t + field).wrapping_sub(4));
            }
            m.ram.set_w(parent + ENEMY_EATEN, 1);
            sound(m, p, 0x4000 | 308);
            sound(m, p, 0x4000 | 349);
            m.ram.set_w(t + CLOCK, 16384);
            advance(m, t);
        }
    }
}
/// Routine 0x95b08 call sites: preserve the effect helper's outgoing D7.
fn scene_burst(m: &mut Machine, t: u32, y: u16) {
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(y);
    m.residue.d[2] = (m.residue.d[2] & 0xffff0000) | 8;
    m.residue.d[3] &= 0xffff0000;
    m.residue.d[7] = (m.residue.d[7] & 0xffff0000) | u32::from(m.ram.w(t + COLOUR) ^ 1);
    crate::player_effects::burst(m, t, y, 8, 0);
}
/// Routine 0x3eaa8: alternate Pac-Man path, transformations and exit.
pub fn alternate_pacman(m: &mut Machine, p: &Program, t: u32) {
    let parent = m.ram.l(t + PARENT);
    match m.ram.w(t + STATE) {
        0 => {
            for (field, value) in [
                (Y, 256),
                (X, 195),
                (ATTRIBUTES, 1),
                (PRIORITY_WORD, 32),
                (COLOUR, 4),
                (VISIBLE, 1),
                (SPEED, 304),
            ] {
                m.ram.set_w(t + field, value);
            }
            m.residue.d[1] = (-8i32) as u32;
            follower(m, t, 65528);
            advance(m, t);
        }
        state @ 1..=3 => {
            pac_animation(m, p, t, if state == 2 { 56 } else { 60 });
            let field = if state == 2 { X } else { Y };
            m.ram
                .set_l(t + field, m.ram.l(t + field).wrapping_sub(delta(m, t)));
            clamp_position(
                m,
                t,
                field,
                match state {
                    1 => 177,
                    2 => 147,
                    _ => 36,
                },
                false,
            );
        }
        4 => {
            pac_animation(m, p, t, 52);
            m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_add(delta(m, t)));
            if m.ram.w(t + Y) >= 52 {
                sound(m, p, 0x4000 | 330);
                scene_burst(m, t, 65524);
                spawn(m, t, 2, 0x3f8c6);
                m.ram.set_w(parent + RETURN, 1);
                m.ram.set_w(t + CLOCK, 0);
                advance(m, t);
                alternate_pacman(m, p, t);
                return;
            }
        }
        5 => {
            let clock = u32::from(m.ram.w(t + CLOCK));
            m.ram.set_b(t + CODE, p.b(0x3ec22 + clock));
            m.ram
                .set_w(t + Y, m.ram.w(t + Y).wrapping_add(p.w(0x3ec24 + clock * 2)));
            let offset = p.w(0x3ec28 + clock * 2);
            m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(offset);
            m.ram
                .set_w(t + X_OFFSET, m.ram.w(t + X_OFFSET).wrapping_add(offset));
            m.ram.set_w(t + CLOCK, (clock as u16).wrapping_add(1));
            if p.b(0x3ec22 + clock + 1) == 255 {
                sound(m, p, 0x4000 | 374);
                m.ram.set_w(t + SPEED, 1248);
                m.ram.set_w(t + PATTERN, 67);
                advance(m, t);
            }
        }
        6 => {
            m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_add(delta(m, t)));
            clamp_position(m, t, Y, 216, true);
            decelerate(m, t);
            m.ram.set_w(t + CLOCK, 0);
        }
        7 => {
            let clock = m.ram.w(t + CLOCK);
            if clock == 0 {
                m.ram.set_w(t + 72, 1);
                scene_burst(m, t, 0);
                sound(m, p, 0x4000 | 340);
            }
            m.ram.set_b(t + CODE, p.b(0x3ecc8 + u32::from(clock)));
            m.ram
                .set_b(t + Y_OFFSET + 1, p.b(0x3ecda + u32::from(clock)));
            m.ram
                .set_w(t + PATTERN, m.ram.w(t + PATTERN).wrapping_add(172));
            m.ram.set_w(t + CLOCK, clock.wrapping_add(1));
            if clock.wrapping_add(1) >= 18 {
                m.ram.set_w(t + Y_OFFSET, 0);
                m.ram.set_w(t + PATTERN, 52);
                m.ram.set_w(t + SPEED, 304);
                advance(m, t);
            }
        }
        8 => {
            pac_animation(m, p, t, 60);
            m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_sub(delta(m, t)));
            if m.ram.w(t + Y) < 192 {
                sound(m, p, 0x4000 | 330);
                scene_burst(m, t, 0);
                m.ram.set_w(parent + GHOST_EATEN, 1);
                m.ram.set_w(t + SPEED, 1248);
                m.ram.set_w(t + PATTERN, 75);
                spawn(m, t, 2, 0x3f8c6);
                advance(m, t);
            }
        }
        9 => {
            m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_sub(delta(m, t)));
            decelerate(m, t);
            if (m.ram.w(t + Y).wrapping_add(96) as i16) < 0 {
                m.ram.set_w(parent + 84, 1);
                if descendants(m, p, t) {
                    kill(m, t);
                }
                return;
            }
        }
        _ => {}
    }
    m.ram.set_w(
        parent + PAC_POSITION,
        m.ram.w(t + Y).wrapping_add(m.ram.w(t + Y_OFFSET)),
    );
}
/// Routines 0x3ec3c / 0x3ed58: signed speed floor after deceleration.
fn decelerate(m: &mut Machine, t: u32) {
    let speed = m.ram.w(t + SPEED).wrapping_sub(8);
    m.ram.set_w(
        t + SPEED,
        if (speed.wrapping_sub(512) as i16) < 0 {
            512
        } else {
            speed
        },
    );
}
