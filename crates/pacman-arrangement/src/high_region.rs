//! High-address Pac-Man objects. Roles are inferred; field operations and
//! collision boundaries follow routines 0xaf5ee, 0xaf6fc and 0xaf75a.
use crate::{Native, program::Program};
use ncv2_core::system::{Halt, Machine, Residue, tasks};

pub const HANDLERS: &[Native] = &[
    Native {
        inherited: Residue {
            d: [0, 0, 0, 0, 0xffff, 0xffff, 0, 0],
            ..Residue::NONE
        },
        ..Native::new(0xaf5ee, collide)
    },
    Native::new(0xaf6d8, retire),
    Native::new(0xaf576, animation_start),
    Native::new(0xaf58a, animation_wait),
    Native::new(0xaf900, collision_effect),
    Native::new(0xb2b48, target_motion),
    Native::new(0xb2cbe, captured_release),
    Native::new(0xb5474, ending_cycle),
    Native::new(0xb5f58, affine_converge),
    Native::new(0xb2806, particle),
    Native::new(0xb287c, approach),
    Native::new(0xb28c2, approach_animation),
    Native::new(0xb2908, timed_palette),
    Native::new(0xb3886, raster_scroll),
    Native::new(0xb38f8, raster_step),
    Native::new(0xb35ce, scroll_wait),
    Native::new(0xb3994, tiles),
    Native::new(0xb519e, sprite_sequence),
    Native::new(0xb5124, letter_arrive),
    Native::new(0xb4fdc, ending_fade_wait),
    Native::new(0xb505a, ending_fade),
    Native::new(0xb5446, parked),
    Native::new(0xb5728, parked),
    Native::new(0xb59da, parked),
    Native::new(0xb5a4e, parked),
    Native::new(0xb6048, affine_shrink),
    Native::new(0xb60c6, affine_spin),
    Native::new(0xb6392, scroll_fill),
    Native::new(0xb63fc, scroll_fill_keep),
    Native::new(0xb2d60, wobble),
    Native::new(0xb2ddc, expire),
];
/// Object integer coordinates; the following words contain fractions.
const Y: u32 = 32;
const X: u32 = 36;
/// Animation countdown byte and phase byte.
const TIMER: u32 = 78;
const PHASE: u32 = 79;
/// Current ROM animation pointer.
const ANIMATION: u32 = 124;
fn word(m: &mut Machine, reg: usize, value: u16) {
    m.residue.d[reg] = (m.residue.d[reg] & 0xffff0000) | u32::from(value);
}
fn near(value: u16, centre: u16, radius: u16) -> bool {
    value.wrapping_sub(centre).wrapping_add(radius) < radius * 2
}
/// Routine 0xaf5ee: animate and collide with the linked objects and players.
pub fn collide(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(0x406ee2) {
        8 => return,
        12 => {
            m.ram.set_l(t + 28, 0xaf6d8);
            retire(m, p, t);
            return;
        }
        _ => {}
    }
    animate(m, p, t);
    let mut object = m.ram.l(0x406e88);
    if object != 0 {
        word(m, 4, m.ram.w(t + Y));
        word(m, 5, m.ram.w(t + X));
    }
    while object != 0 {
        if near(m.ram.w(object + X), m.residue.d[5] as u16, 4)
            && near(m.ram.w(object + Y), m.residue.d[4] as u16, 5)
            && m.ram.w(object + 56) != 16
            && m.ram.b(object + 55) != 255
            && !(m.ram.w(object + 20) == 16 && m.ram.b(object + 54) == 2)
            && !hit(m, p, t, object, false)
        {
            return;
        }
        object = m.ram.l(object + 116);
    }
    m.residue.d[7] = 1;
    for slot in [0x406e78, 0x406e7c] {
        let object = m.ram.l(slot);
        if object != 0
            && near(m.ram.w(object + X), m.residue.d[5] as u16, 3)
            && near(m.ram.w(object + Y), m.residue.d[4] as u16, 3)
            && m.ram.w(object + 56) != 16
            && !hit(m, p, t, object, true)
        {
            return;
        }
        word(m, 7, (m.residue.d[7] as u16).wrapping_sub(1));
    }
}
/// Routines 0xaf6fc/0xaf75a: redirect the struck object and allocate effects.
fn hit(m: &mut Machine, p: &Program, t: u32, object: u32, player: bool) -> bool {
    if !player {
        m.ram.set_b(object + 70, m.ram.b(t + 71));
        m.ram.set_b(object + 102, 0);
        m.ram
            .set_b(object + 99, m.ram.b(object + 99).wrapping_add(2));
    }
    m.ram
        .set_l(object + 28, if player { 0xaf9d6 } else { 0xb00ca });
    for f in [66, 68] {
        m.ram.set_w(object + f, m.ram.w(t + f));
    }
    let saved_d1 = m.residue.d[1];
    word(m, 1, m.ram.w(t + Y));
    if m.ram.b(0x4008c3) & 4 == 0 {
        let y = m.ram.w(t + Y) as i16;
        let code = if y <= 90 {
            332
        } else if y >= 165 {
            335
        } else {
            333
        };
        let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
            p.b(0x1481e + i as u32)
        }));
        ncv2_core::sound::request(&mut m.ram, &channels, code | 0x4000);
    }
    for (limit, first) in [(3, true), (4, false)] {
        if m.ram.w(t + 16) as i16 >= limit {
            continue;
        }
        let Some(c) = tasks::spawn_keep(&mut m.ram, t, 3) else {
            crate::task::overflow(m, p, t);
            m.halt = Some(Halt::CpuFault { address: 0x8426a });
            return false;
        };
        word(m, 1, m.ram.w(t + X));
        m.ram.set_l(c + 28, 0xaf900);
        let y = m.ram.w(t + Y);
        let speed = m.ram.w(0x406eee) as i16;
        let y = if first {
            y
        } else if speed < 0 {
            y.wrapping_sub(1)
        } else if speed >= 16384 {
            y.wrapping_add(1)
        } else {
            y
        };
        for f in [Y, 66] {
            m.ram.set_w(c + f, y);
        }
        for f in [X, 68] {
            m.ram.set_w(c + f, m.ram.w(t + X));
        }
        for (f, value) in [
            (44, 1),
            (46, 22),
            (40, 8),
            (42, u16::from(first)),
            (52, if first { 0xffff } else { 0 }),
            (58, 256),
            (62, if first { 32 } else { 16 }),
            (74, if first { 8 } else { 12 }),
            (76, if first { 8 } else { 12 }),
        ] {
            m.ram.set_w(c + f, value);
        }
        m.ram.set_b(c + TIMER, if first { 4 } else { 3 });
        m.ram.set_w(c + 50, m.ram.w(t + 50));
        m.ram.set_w(c + 48, m.ram.w(t + 48).wrapping_sub(6));
    }
    m.residue.d[1] = saved_d1;
    true
}

/// Routine 0xb3994: animate and upload an 8 by 8 pattern-name block.
pub fn tiles(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.w(t + 74);
    m.ram.set_w(t + 74, old.wrapping_sub(1));
    if old as i16 > 1 {
        return;
    }
    m.ram.set_w(t + 74, m.ram.w(t + 76));
    m.ram.set_w(t + 76, 12);
    let frame = m.ram.w(t + 46).wrapping_add(2) & 7;
    m.ram.set_w(t + 46, frame);
    let tile = p
        .w(0xb398c + u32::from(frame))
        .wrapping_add(m.ram.w(t + 50));
    word(m, 3, tile);
    let mut y = m.ram.w(t + Y);
    let x = m.ram.w(t + X) | 128;
    word(m, 5, x);
    for row in 0..8 {
        m.vdp.write(5, 1);
        m.vdp.write(4, x as u8);
        m.vdp.write(5, 0);
        m.vdp.write(4, y as u8 | 64);
        for column in 0..8 {
            let value = u16::from(p.b(0xb3a12 + row * 8 + column)).wrapping_add(tile) | 0x7000;
            m.residue.d[2] = u32::from(value);
            m.vdp.write(0, value as u8);
            m.vdp.write(0, (value >> 8) as u8);
        }
        y = y.wrapping_add(1) & 31;
    }
    word(m, 4, y);
    m.residue.d[6] = 0xffff;
    m.residue.d[7] = 0xffff;
}

/// Routine 0xb2d60: wobble around the shared coordinate, then begin expiry.
pub fn wobble(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(0x406f40) as i16 <= 0 {
        m.ram.set_w(t + 74, (m.ram.w(t + 20) & 28) * 18);
        m.ram.set_l(t + 28, 0xb2ddc);
        expire(m, p, t);
    } else {
        wobble_step(m, p, t, 4, 2986, 5204);
    }
}
/// Routine 0xb2ddc: wider wobble until the signed countdown expires.
pub fn expire(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.w(t + 74);
    m.ram.set_w(t + 74, old.wrapping_sub(1));
    if old as i16 <= 1 {
        m.ram.set_b(t + 55, 1);
        reset_struck(m, p, t);
    } else {
        wobble_step(m, p, t, 6, 2730, 5460);
    }
}
/// Shared arithmetic in 0xb2d68 and 0xb2de2.
fn wobble_step(m: &mut Machine, p: &Program, t: u32, radius: u16, lower: i16, upper: i16) {
    let frame = m.ram.w(0x406e66);
    word(m, 1, frame & 1);
    if frame & 1 != 0 {
        return;
    }
    let index = frame
        .wrapping_add(m.ram.w(t + 20))
        .wrapping_add(m.ram.w(0x406eee))
        & 16382;
    let random = p.w(0x99a94 + u32::from(index));
    word(m, 1, random);
    let mut y = m.ram.w(t + Y);
    if random as i16 <= lower {
        y = y.wrapping_sub(1);
    } else if random as i16 >= upper {
        y = y.wrapping_add(1);
    }
    let centre = m.ram.w(0x406f74);
    let min = centre.wrapping_sub(radius);
    let max = centre.wrapping_add(radius);
    if (y as i16) < min as i16 {
        y = min;
    }
    if (y as i16) > max as i16 {
        y = max;
    }
    word(m, 2, centre);
    word(m, 3, max);
    word(m, 4, y);
    m.ram.set_w(t + Y, y);
}
/// Routine 0x8943e, needed by 0xb2ddc: reset the struck-object animation.
/// Kept here as a dependency helper; dispatch of the low-region states is
/// owned by the ghost family.
fn reset_struck(m: &mut Machine, p: &Program, t: u32) {
    for f in [56, 66, 68, 34, 38, 104, 112, 74, 76, 120] {
        m.ram.set_w(t + f, 0);
    }
    for f in [101, 100, 102, 99, 55, 78, 79, 103] {
        m.ram.set_b(t + f, 0);
    }
    for (f, v) in [
        (80, 1024),
        (82, 1024),
        (64, 514),
        (106, 32767),
        (44, 1),
        (40, 8),
        (42, 7),
        (46, 133),
    ] {
        m.ram.set_w(t + f, v);
    }
    m.ram.set_l(t + 108, 0);
    m.ram.set_b(t + 85, 224);
    m.ram.set_l(t + 28, 0x89536);
    let index = m.ram.w(t + 20);
    crate::ghost_sprite::sound(m, p, if (index as i16) < 32 { 375 } else { 376 }, 2);
    m.ram.set_b(t + 78, 1);
    let config = m.ram.l(0x406b62) + u32::from(((index & 31) >> 2) + 2);
    let colour = if config < 0x100000 {
        p.b(config)
    } else {
        m.ram.b(config)
    };
    m.ram.set_b(t + 122, colour);
    m.ram.set_b(t + 51, colour);
    match m.ram.w(0x406ee2) {
        8 => return,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            return;
        }
        _ => {}
    }
    if m.ram.w(0x406f94) != 0 {
        let phase = m.ram.b(t + 79).wrapping_add(1);
        m.ram.set_b(t + 79, phase);
        m.residue.d[5] = u32::from(phase & 30);
        let offset = p.w(0x8bb18 + u32::from(phase & 30));
        m.ram.set_w(t + 42, offset);
        return;
    }
    m.ram.set_b(t + 78, 0);
    let script = if index as i16 <= 16 {
        0x89652
    } else {
        p.l(0x8959eu32.wrapping_add_signed(i32::from(index.wrapping_sub(32) as i16)))
    };
    let first = p.b(script);
    m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(first);
    if first == 127 {
        m.ram.set_b(t + 85, 224);
        m.ram.set_b(t + 54, 0);
        m.ram.set_b(t + 95, 0);
        m.ram.set_l(t + 28, 0x898cc);
        return;
    }
    m.ram
        .set_w(t + 40, (first as i8 as i16).wrapping_add(8) as u16);
    word(m, 1, (p.b(script + 1) as i8 as i16).wrapping_add(8) as u16);
    m.ram.set_w(t + 42, m.residue.d[1] as u16);
    let kind = p.b(script + 2);
    m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(kind);
    m.ram.set_b(t + 45, kind);
    if kind == 0 {
        m.ram.set_w(t + 40, m.ram.w(t + 40).wrapping_sub(4));
        m.ram.set_w(t + 42, m.ram.w(t + 42).wrapping_sub(4));
        m.ram.set_w(t + 50, 0);
    } else if kind == 2 {
        m.ram.set_w(t + 40, m.ram.w(t + 40).wrapping_add(8));
        m.ram.set_w(t + 42, m.ram.w(t + 42).wrapping_add(12));
    }
    m.ram.set_b(t + 47, p.b(script + 3));
    m.ram.set_b(t + 78, p.b(script + 4));
    m.ram.set_w(t + 120, 5);
}

/// Shared animation instructions at 0xaf58a and 0xaf604.
fn animate(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.b(t + TIMER);
    m.ram.set_b(t + TIMER, old.wrapping_sub(1));
    if old as i8 <= 1 {
        let phase = m.ram.b(t + PHASE).wrapping_add(1) & 15;
        m.ram.set_b(t + PHASE, phase);
        m.ram.set_b(t + 43, p.b(0xaf5de + u32::from(phase)));
        m.ram.set_b(t + TIMER, 4);
        let mut ptr = m.ram.l(t + ANIMATION) + 2;
        if p.w(ptr) == 0 {
            ptr -= 8;
        }
        m.ram.set_w(t + 46, p.w(ptr));
        m.ram.set_l(t + ANIMATION, ptr);
    }
}
/// Routine 0xaf576: save the depth and start the waiting animation.
pub fn animation_start(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_w(t + 96, m.ram.w(t + 48));
    m.ram.set_w(t + 48, 232);
    m.ram.set_l(t + 28, 0xaf58a);
    animation_wait(m, p, t);
}
/// Routine 0xaf58a: animate until the shared start flag is set.
pub fn animation_wait(m: &mut Machine, p: &Program, t: u32) {
    animate(m, p, t);
    if m.ram.b(0x406eea) != 0 {
        m.ram.set_w(t + 48, m.ram.w(t + 96));
        m.ram.set_l(t + 28, 0xaf5ee);
    }
}
/// Routine 0xaf900: flicker, accelerate and periodically reset an effect.
pub fn collision_effect(m: &mut Machine, _: &Program, t: u32) {
    m.ram.set_w(t + 52, !m.ram.w(t + 52));
    let speed = m.ram.w(t + 58).wrapping_add(m.ram.w(t + 62));
    m.ram.set_w(t + 58, speed);
    m.ram
        .set_l(t + X, m.ram.l(t + X).wrapping_add(u32::from(speed) << 8));
    let old = m.ram.w(t + 74);
    m.ram.set_w(t + 74, old.wrapping_sub(1));
    if old as i16 > 1 {
        return;
    }
    let old = m.ram.b(t + TIMER);
    m.ram.set_b(t + TIMER, old.wrapping_sub(1));
    if old as i8 <= 1 {
        tasks::kill(&mut m.ram, t).unwrap();
        return;
    }
    m.ram.set_w(t + 74, m.ram.w(t + 76));
    m.ram.set_w(t + X, m.ram.w(t + 68));
    m.ram.set_w(t + 58, 256);
    let speed = m.ram.w(0x406eee);
    word(m, 1, speed);
    let y = m.ram.w(t + Y);
    m.ram.set_w(
        t + Y,
        if (speed as i16) < 0 {
            y.wrapping_sub(1)
        } else if speed >= 16384 {
            y.wrapping_add(1)
        } else {
            y
        },
    );
}

/// Routine 0xb2806: damp particle velocities and animate until byte expiry.
pub fn particle(m: &mut Machine, _: &Program, t: u32) {
    let old = m.ram.b(t + TIMER);
    let left = old.wrapping_sub(1);
    m.ram.set_b(t + TIMER, left);
    if old as i8 <= 1 {
        tasks::kill(&mut m.ram, t).unwrap();
        return;
    }
    if left as i8 <= 10 {
        m.ram.set_w(t + 52, !m.ram.w(t + 52));
    }
    for (pos, speed, acceleration) in [(Y, 60, 80), (X, 62, 82)] {
        let velocity = m.ram.w(t + speed).wrapping_add(m.ram.w(t + acceleration)) as i16;
        let delta = (i32::from(velocity) << 8) as u32;
        m.residue.d[1] = delta;
        m.ram.set_l(t + pos, m.ram.l(t + pos).wrapping_add(delta));
        m.ram
            .set_w(t + speed, ((i32::from(velocity) * 14) >> 4) as u16);
    }
    m.ram.set_b(t + 51, m.ram.b(t + 51) ^ 1);
    if left & 1 == 0 {
        let phase = m.ram.w(t + 74).wrapping_add(1) & 3;
        m.ram.set_w(t + 74, phase);
        m.ram.set_w(t + 46, phase.wrapping_add(m.ram.w(t + 76)));
    }
}
/// Routine 0xb287c: approach the target X, then begin the animation stream.
pub fn approach(m: &mut Machine, p: &Program, t: u32) {
    let x = m.ram.w(t + X).wrapping_sub(6);
    m.ram.set_w(t + X, x);
    let target = m.ram.w(t + 68);
    if (target as i16) < x as i16 {
        return;
    }
    crate::ghost_sprite::sound(m, p, 328, 1);
    m.ram.set_w(t + X, target);
    m.ram.set_l(t + 28, 0xb28c2);
    m.ram.set_l(t + 120, 0xb2a2d);
    m.ram.set_b(t + TIMER, 0);
    approach_animation(m, p, t);
}
/// Routine 0xb28c2: consume sprite/offset/duration triples.
pub fn approach_animation(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.b(t + TIMER);
    m.ram.set_b(t + TIMER, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    let ptr = m.ram.l(t + 120);
    if p.b(ptr) != 0 {
        m.ram.set_b(t + 47, p.b(ptr));
        m.ram.set_b(t + 43, p.b(ptr + 1));
        m.ram.set_b(t + TIMER, p.b(ptr + 2));
        m.ram.set_l(t + 120, ptr + 3);
        return;
    }
    m.ram.set_l(t + 28, 0xb2908);
    m.ram.set_w(0x406f40, 240);
    m.ram.set_l(t + 120, 0xb2a1e);
    m.ram.set_b(t + TIMER, 8);
    m.ram.set_b(t + PHASE, 8);
    timed_palette(m, p, t);
}
/// Routine 0xb2908: animate the timed object, then restore six palettes.
pub fn timed_palette(m: &mut Machine, p: &Program, t: u32) {
    let frame = m.ram.w(0x406eee);
    word(m, 1, frame);
    // The second test sees D0 already masked to 63 by the first test.
    if frame & 63 == 0 {
        crate::ghost_sprite::sound(m, p, 372, 1);
        crate::ghost_sprite::sound(m, p, 374, 1);
    }
    let left = m.ram.w(0x406f40).wrapping_sub(1);
    if left as i16 <= 90 {
        m.ram.set_w(t + 52, !m.ram.w(t + 52));
    }
    m.ram.set_w(0x406f40, left);
    if left as i16 > 0 {
        let old = m.ram.b(t + TIMER);
        m.ram.set_b(t + TIMER, old.wrapping_sub(1));
        if old as i8 > 1 {
            return;
        }
        let mut ptr = m.ram.l(t + 120);
        if p.b(ptr) == 0 {
            ptr = 0xb2a1e;
        }
        m.ram.set_b(t + 47, p.b(ptr));
        m.ram.set_b(t + 43, p.b(ptr + 1));
        m.ram.set_l(t + 120, ptr + 2);
        m.ram.set_b(t + TIMER, m.ram.b(t + PHASE));
        return;
    }
    crate::ghost_sprite::sound(m, p, 342, 1);
    let config = m.ram.l(0x406b62);
    for i in 0..6 {
        let slot = if config < 0x100000 {
            p.b(config + 2 + i)
        } else {
            m.ram.b(config + 2 + i)
        };
        m.ram.set_b(0x406b00 + u32::from(slot), 255);
        let offset = u32::from(slot) * 48;
        for j in 0..48 {
            m.ram
                .set_b(0x406800 + offset + j, m.ram.b(0x406b66 + offset + j));
        }
    }
    m.residue.d[7] = 0xffff;
    m.ram.set_w(0x406ff8, 0);
    tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    tasks::kill(&mut m.ram, t).unwrap();
}

/// Routine 0xb519e: advance a zero-terminated sprite-offset sequence.
pub fn sprite_sequence(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.w(t + 78);
    m.ram.set_w(t + 78, old.wrapping_sub(1));
    if old as i16 > 1 {
        return;
    }
    m.ram.set_w(t + 78, 4);
    let mut phase = m.ram.w(t + 74);
    let value = p.b(0xb516cu32.wrapping_add_signed(i32::from(phase as i16)));
    m.ram.set_b(
        t + 43,
        if value == 0 {
            phase = 0;
            p.b(0xb516c)
        } else {
            value
        },
    );
    m.ram.set_w(t + 74, phase.wrapping_add(1));
}
/// Routine 0xb6392: fill 31 scroll-port bytes with 34.
pub fn scroll_fill(m: &mut Machine, _: &Program, _: u32) {
    m.vdp.write(5, 194);
    m.vdp.write(4, 207);
    m.vdp.write(5, 196);
    m.vdp.write(4, 193);
    for _ in 0..31 {
        m.vdp.write(2, 34);
    }
}
/// Routine 0xb63fc: retain the fourth byte while filling 31 scroll bytes.
pub fn scroll_fill_keep(m: &mut Machine, _: &Program, _: u32) {
    m.vdp.write(5, 194);
    m.vdp.write(4, 207);
    m.vdp.write(5, 196);
    m.vdp.write(4, 192);
    let saved = m.vdp.read(2);
    m.residue.d[2] = (m.residue.d[2] & 0xffffff00) | u32::from(saved);
    for i in 0..31 {
        m.vdp.write(2, if i == 3 { saved } else { 34 });
    }
}

/// Routine 0xb6048: shrink the affine view and advance to the next state.
pub fn affine_shrink(m: &mut Machine, p: &Program, t: u32) {
    use ncv2_core::system::global;
    let size = m.ram.w(t + 120);
    if size as i16 <= 128 {
        if size as i16 <= 108 {
            m.ram.set_w(global(132), 0);
        }
        for i in 0..6 {
            m.ram.set_b(0x406b00 + i, size as u8);
        }
        m.ram.set_w(global(174), 2304);
        m.ram.set_w(global(176), 1792);
        let scale = size.wrapping_mul(2);
        m.ram.set_w(global(178), scale);
        let angle = scale.wrapping_shl(6).wrapping_sub(16384);
        m.ram.set_w(global(180), angle);
        let (sine, cosine) = crate::round_banner::vector(p, angle);
        ncv2_core::system::affine::update(&mut m.ram, sine, cosine);
    }
    let left = size.wrapping_sub(4);
    m.ram.set_w(t + 120, left);
    if left & 0x8000 != 0 {
        m.ram.set_l(t + 28, 0xb5da0);
    }
}

/// Routine 0xb60c6: rotate and enlarge the affine view while fading eight banks.
pub fn affine_spin(m: &mut Machine, p: &Program, t: u32) {
    use ncv2_core::system::global;
    let size = m.ram.w(t + 120);
    if size as i16 <= 128 {
        if size == 128 {
            if m.ram.w(0x4004fc) == m.ram.w(0x4004fe) {
                m.ram.set_w(0x400500, (-522i16) as u16);
                m.ram.set_w(0x400502, 15388);
                m.ram.set_l(0x4004fc, 256);
            }
            let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
                p.b(0x1481e + i as u32)
            }));
            ncv2_core::sound::request(&mut m.ram, &channels, 407 | 0x2000);
        }
        for i in 0..8 {
            m.ram.set_b(0x406b00 + i, size as u8);
        }
        m.ram.set_w(global(174), 2304);
        m.ram.set_w(global(176), 1792);
        m.ram.set_w(
            global(178),
            128u16.wrapping_sub(size).wrapping_mul(4).wrapping_add(256),
        );
        let angle = m.ram.w(global(180)).wrapping_add(64);
        m.ram.set_w(global(180), angle);
        let (sine, cosine) = crate::round_banner::vector(p, angle);
        ncv2_core::system::affine::update(&mut m.ram, sine, cosine);
    }
    let left = size.wrapping_sub(1);
    m.ram.set_w(t + 120, left);
    if left & 0x8000 != 0 {
        m.ram.set_l(t + 28, 0xb5da0);
    }
}
/// Routines 0xb5446, 0xb5728, 0xb59da and 0xb5a4e: bare RTS wait states.
pub fn parked(_: &mut Machine, _: &Program, _: u32) {}

/// Routine 0xb2b48: move toward a target and derive the sprite's height from
/// the travelled fraction of the dominant axis (role inferred).
pub fn target_motion(m: &mut Machine, p: &Program, t: u32) {
    target_motion_impl(m, p, t, false)
}
/// Routines 0xb2b48/0xb9660: shared motion with the original per-entry constants.
pub(crate) fn target_motion_impl(m: &mut Machine, p: &Program, t: u32, returning: bool) {
    m.residue.d[3] = 6;
    let speed = m.ram.w(t + 120) as i16;
    let dy = (i32::from(speed) * i32::from(m.ram.w(t + 80) as i16)) >> 6;
    let dx = (i32::from(speed) * i32::from(m.ram.w(t + 82) as i16)) >> 6;
    m.ram
        .set_l(t + Y, m.ram.l(t + Y).wrapping_sub(dy as u32) & 0xffffff);
    m.ram.set_l(t + X, m.ram.l(t + X).wrapping_sub(dx as u32));
    let next = (speed as u16).wrapping_add(if returning { 6 } else { 4 });
    m.ram
        .set_w(t + 120, if next as i16 > 496 { 496 } else { next });
    let priority = ((m.ram.w(t + X) & 511).wrapping_sub(220) as u8).wrapping_sub(8);
    m.residue.d[1] = (dy as u32 & 0xffffff00) | if priority & 128 == 0 { 255 } else { 0 };
    m.ram
        .set_b(t + 49, if priority & 128 == 0 { priority } else { 0 });
    if near(m.ram.w(t + Y), m.ram.w(t + 66), 5) && near(m.ram.w(t + X), m.ram.w(t + 68), 5) {
        if returning {
            crate::high_return::arrive(m, p, t);
            return;
        }
        m.ram.set_w(t + Y, m.ram.w(t + 66));
        m.ram.set_w(t + X, m.ram.w(t + 68));
        m.ram.set_w(t + 66, 0);
        m.ram.set_w(t + 68, 0);
        m.ram.set_w(t + 80, 1024);
        m.ram.set_w(t + 82, 1024);
        m.ram.set_l(t + 28, 0xb2cbe);
        return;
    }
    let axis = if m.ram.w(t + 112) == 0 { Y } else { X };
    let distance = (m.ram.w(t + axis).wrapping_sub(m.ram.w(t + 108)) as i16).wrapping_abs();
    let dividend = (i32::from(distance) as u32).rotate_left(16) >> 1;
    m.residue.d[4] = dividend;
    let span = m.ram.w(t + 110);
    if span == 0 {
        m.halt = Some(Halt::CpuFault {
            address: if returning { 0xb96ec } else { 0xb2bd4 },
        });
        return;
    }
    let divided = divu_word(dividend, span);
    m.residue.d[4] = divided;
    let angle = divided as u16;
    let (sine, cosine) = crate::round_banner::vector(p, angle);
    // The cosine's interpolation product supplies D2's upper word.
    let phase = angle.wrapping_add(16384) & 0xff00;
    let a = p.w(0x2ece + u32::from(phase >> 7));
    let b = p.w(0x2ece + u32::from(phase.wrapping_add(256) >> 7));
    let product = (i32::from(b.wrapping_sub(a) as i16) * i32::from(angle & 255)) >> 8;
    m.residue.d[2] = (product as u32 & 0xffff0000) | u32::from(cosine);
    let value = ((i32::from(sine as i16) as u32) >> 7).wrapping_mul(2);
    let value = divu_word(value, 3);
    m.residue.d[1] = value;
    let height = (value as u16)
        .wrapping_add(if m.ram.w(t + 44) == 2 { 24 } else { 0 })
        .wrapping_add(if returning { 4 } else { 8 });
    word(m, 1, height);
    m.ram.set_w(t + 42, height);
    let phase = (m.ram.w(t + 20) & 28) >> 2;
    word(m, 1, phase);
    if m.ram.w(0x406e66).wrapping_add(phase) & 3 != 0 {
        return;
    }
    let Some(c) = crate::task::spawn(
        m,
        p,
        t,
        3,
        0x93d98,
        if returning { 0xb9796 } else { 0xb2c7e },
    ) else {
        return;
    };
    let offset = m.ram.w(t + 42).wrapping_sub(4);
    word(m, 5, offset);
    for (field, value) in [
        (74, 0),
        (Y, m.ram.w(t + Y)),
        (X, m.ram.w(t + X)),
        (42, offset),
        (40, 8),
        (52, 8),
        (44, 1),
        (50, m.ram.w(t + 50)),
        (58, 192),
        (46, 93),
    ] {
        m.ram.set_w(c + field, value);
    }
}
/// DIVU.W at 0xb2bd4/0xb2be6: quotient overflow retains the dividend.
fn divu_word(dividend: u32, divisor: u16) -> u32 {
    let divisor = u32::from(divisor);
    let quotient = dividend / divisor;
    if quotient > 65535 {
        dividend
    } else {
        ((dividend % divisor) << 16) | quotient
    }
}

/// Routine 0xb3886: upload five horizontal scroll positions, repeating the
/// last position through the remaining 36 raster entries (role inferred).
pub fn raster_scroll(m: &mut Machine, _: &Program, _: u32) {
    m.vdp.write(5, 0xc2);
    m.vdp.write(4, 0xdf);
    m.vdp.write(5, 0xc4);
    m.vdp.write(4, 0);
    word(m, 1, 511);
    let mut last = 0;
    for address in [0x408064, 0x408068, 0x40806c, 0x408070, 0x408074] {
        last = m.ram.w(address) & 511;
        m.vdp.write(2, last as u8);
        m.vdp.write(2, (last >> 8) as u8);
    }
    for _ in 0..36 {
        m.vdp.write(2, last as u8);
        m.vdp.write(2, (last >> 8) as u8);
    }
    m.residue.d[7] = 65535;
}
/// Routine 0xb38f8: advance the five independent 16.16 scroll positions.
pub fn raster_step(m: &mut Machine, _: &Program, _: u32) {
    for (address, delta) in [
        (0x408064, -32768i32),
        (0x408068, 22528),
        (0x40806c, -22528),
        (0x408070, 32768),
        (0x408074, -38913),
    ] {
        m.ram
            .set_l(address, m.ram.l(address).wrapping_add_signed(delta));
    }
}
/// Routine 0xb35ce: wait for the signed word timer before resuming setup.
pub fn scroll_wait(m: &mut Machine, _: &Program, t: u32) {
    let old = m.ram.w(t + 40);
    m.ram.set_w(t + 40, old.wrapping_sub(1));
    if old as i16 <= 1 {
        m.ram.set_l(t + 28, 0xb33b4);
    }
}

/// Routines 0xb3886, 0xb6392 and 0xb63fc run inside the VBlank interrupt; saved registers
/// keep its scratch values from reaching the next task.
pub(crate) fn try_hook(m: &mut Machine, p: &Program, hook: u32) -> bool {
    let run = match hook {
        0xb3886 => raster_scroll,
        0xb6392 => scroll_fill,
        0xb63fc => scroll_fill_keep,
        _ => return false,
    };
    let saved = m.residue;
    run(m, p, 0);
    m.residue = saved;
    true
}
/// Routine 0xb2cbe: lower the captured ghost and restore its release state.
pub fn captured_release(m: &mut Machine, p: &Program, t: u32) {
    let offset = m.ram.w(t + 42).wrapping_sub(2);
    m.ram.set_w(t + 42, offset);
    if offset as i16 > if m.ram.w(t + 44) == 2 { 25 } else { 8 } {
        return;
    }
    m.ram.set_w(t + 48, m.ram.w(t + 126));
    m.ram.set_w(
        t + X,
        m.ram
            .w(t + X)
            .wrapping_sub(if m.ram.w(t + 20) & 28 == 0 { 8 } else { 14 }),
    );
    if m.ram.w(t + 20) == 16 && m.ram.b(t + 95) == 255 {
        m.ram.set_w(0x406ff8, 0);
        m.ram.set_l(0x406ea0, 0);
        crate::ghost_sprite::unlink(m, t);
        tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
        tasks::kill(&mut m.ram, t).unwrap();
        return;
    }
    for (f, v) in [
        (46, if m.ram.w(t + 20) == 16 { 80 } else { 71 }),
        (44, 0),
        (40, 4),
        (42, 7),
        (124, m.ram.w(t + 50)),
        (50, 0),
        (52, 1),
    ] {
        m.ram.set_w(t + f, v);
    }
    m.ram.set_l(t + 28, 0xb2d60);
    wobble(m, p, t);
}
/// Routine 0xb5474: cycle a zero-terminated ROM animation every eight ticks.
pub fn ending_cycle(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.b(t + 78);
    m.ram.set_b(t + 78, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    let mut index = m.ram.w(t + 74);
    let mut code = p.b(0xb5448 + u32::from(index));
    if code == 0 {
        index = 0;
        code = p.b(0xb5448);
    }
    m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(code);
    m.ram.set_w(t + 74, index.wrapping_add(1));
    m.ram.set_b(t + 47, code);
    m.ram.set_b(t + 78, 8);
}
/// Routine 0xb5f58: converge the two affine scales, then enter shrink/spin.
pub fn affine_converge(m: &mut Machine, p: &Program, t: u32) {
    use ncv2_core::system::global;
    m.ram.set_b(global(160), m.ram.b(global(160)) ^ 1);
    let y = m.ram.w(t + 120);
    let x = m.ram.w(t + 124);
    m.ram.set_w(global(166), y);
    m.ram.set_w(global(168), x);
    word(m, 1, x);
    let y_product = 128 * u32::from(y);
    let q = divu_word(y_product, 512) as u16;
    m.ram.set_w(global(60), 128u16.wrapping_sub(q) & 511);
    word(m, 2, (-64i16) as u16);
    word(m, 4, (-64i16) as u16);
    let divided = divu_word(u32::from((-64i16) as u16) * u32::from(x), 512);
    m.residue.d[3] = divided;
    let origin = ((-64i16) as u16).wrapping_sub(divided as u16) & 511;
    word(m, 2, origin);
    m.ram.set_w(global(62), origin);
    m.residue.d[7] = 0;
    if (x as i16) < 512 {
        let next = x.wrapping_add(if (x as i16) < 320 { 24 } else { 32 });
        m.ram.set_w(
            t + 124,
            if (x as i16) >= 320 && next as i16 > 512 {
                512
            } else {
                next
            },
        );
    } else {
        m.residue.d[7] += 1;
    }
    if y as i16 > 512 {
        let step = m.ram.w(t + 122);
        let next = y.wrapping_sub(step);
        m.ram
            .set_w(t + 120, if (next as i16) < 512 { 512 } else { next });
        m.ram.set_w(
            t + 122,
            step.wrapping_add(1)
                .wrapping_add(if next as i16 <= 1616 { 5 } else { 0 }),
        );
    } else {
        m.residue.d[7] += 1;
    }
    if m.residue.d[7] != 2 {
        return;
    }
    m.ram.set_w(t + 120, m.ram.w(t + 68));
    m.ram.set_w(t + 126, 384);
    m.ram.set_l(global(162), 0);
    m.ram.set_w(global(168), 512);
    m.ram.set_l(global(20), 0xb6392);
    if m.ram.w(t + 70) == 0 {
        m.ram.set_l(t + 28, 0xb6048);
        affine_shrink(m, p, t);
    } else {
        m.ram.set_l(t + 28, 0xb60c6);
        affine_spin(m, p, t);
    }
}

/// Routine 0xb5124: cycle offset bytes while accelerating toward a Y target.
pub fn letter_arrive(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.w(t + 78);
    m.ram.set_w(t + 78, old.wrapping_sub(1));
    if old as i16 <= 1 {
        m.ram.set_w(t + 78, 8);
        let mut index = m.ram.w(t + 74);
        let mut offset = p.b(0xb516c + u32::from(index));
        if offset == 0 {
            index = 0;
            offset = p.b(0xb516c);
        }
        m.ram.set_b(t + 43, offset);
        m.ram.set_w(t + 74, index.wrapping_add(1));
    }
    let speed = m.ram.w(t + 58);
    word(m, 1, speed);
    m.ram.set_l(
        t + Y,
        m.ram
            .l(t + Y)
            .wrapping_add((i32::from(speed as i16) as u32) << 8),
    );
    let target = m.ram.w(t + 66);
    if target as i16 <= m.ram.w(t + Y) as i16 {
        m.ram.set_l(t + 28, 0xb519e);
        m.ram.set_w(t + Y, target);
        sprite_sequence(m, p, t);
    } else {
        let speed = speed.wrapping_add(m.ram.w(t + 60));
        word(m, 1, speed);
        m.ram.set_w(t + 58, speed);
    }
}
/// Routine 0xb4fdc: shorten the ending wait on either start input, then fade.
pub fn ending_fade_wait(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(t + 40) as i16 > 1 && (m.ram.b(0x400825) | m.ram.b(0x400827)) & 16 != 0 {
        m.ram.set_w(t + 40, 1);
    }
    let old = m.ram.w(t + 40);
    m.ram.set_w(t + 40, old.wrapping_sub(1));
    if old as i16 > 1 {
        return;
    }
    m.ram.set_w(t + 40, 128);
    m.ram.set_l(t + 28, 0xb505a);
    if m.ram.w(0x4004fc) == m.ram.w(0x4004fe) {
        m.ram.set_w(0x400500, (-522i16) as u16);
        m.ram.set_w(0x400502, 15388);
        m.ram.set_l(0x4004fc, 256);
    }
    let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
        p.b(0x1481e + i as u32)
    }));
    ncv2_core::sound::request(&mut m.ram, &channels, 409 | 0x2000);
    ending_fade(m, p, t);
}
/// Routine 0xb505a: publish the fade level in all sixteen banks, then retire.
pub fn ending_fade(m: &mut Machine, p: &Program, t: u32) {
    let level = m.ram.w(t + 40);
    for i in 0..16 {
        m.ram.set_b(0x406b00 + i, level as u8);
    }
    let next = level.wrapping_sub(1);
    m.ram.set_w(t + 40, next);
    if next & 32768 != 0 {
        m.ram.set_w(0x408078, 22883);
        tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
        tasks::kill(&mut m.ram, t).unwrap();
    }
}

/// Routine 0xaf6d8: move a retiring object offscreen, then unlink it.
pub fn retire(m: &mut Machine, _: &Program, t: u32) {
    let x = m.ram.w(t + X).wrapping_sub(5);
    m.ram.set_w(t + X, x);
    if x as i16 <= -310 {
        tasks::kill(&mut m.ram, t).unwrap();
    }
}
