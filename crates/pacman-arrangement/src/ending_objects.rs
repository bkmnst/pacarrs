//! Ending object animation (role inferred), routines 0xb8e44 and 0xb8df6.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};
pub const HANDLERS: &[Native] = &[
    Native::new(0xb9416, retire),
    Native::new(0xb76c6, counter_object),
    Native::new(0xb77da, counter_departure),
    Native::new(0xb89bc, stream_flight),
    Native::new(0xb8d8c, return_sequence),
    Native::new(0xb9400, marker_wait),
    Native::new(0xb928c, threshold_marker),
    Native::new(0xba5ba, resume_animation),
    Native::new(0xb9df0, parent_slowdown),
    Native::new(0xb8e44, follow),
    Native::new(0xb8df6, fly),
    Native::new(0xb9450, palette_cycle),
    Native::new(0xb94bc, palette_pulse),
    Native::new(0xb9880, seek),
    Native::new(0xb998e, seek_flash),
    Native::new(0xb99aa, seek_finish),
    Native::new(0xb9a06, fade_step),
];
/// Integer and fractional object coordinates.
const Y: u32 = 32;
const X: u32 = 36;
/// Velocity words, shifted left eight before addition to the coordinates.
const VY: u32 = 60;
const VX: u32 = 62;
/// Frame phase and byte countdown.
const PHASE: u32 = 90;
const TIMER: u32 = 91;
fn word(m: &mut Machine, reg: usize, value: u16) {
    m.residue.d[reg] = (m.residue.d[reg] & 0xffff0000) | u32::from(value);
}
/// Routine 0xb8df6: ballistic departure with signed clipping boundaries.
pub fn fly(m: &mut Machine, _: &Program, t: u32) {
    for (pos, speed) in [(Y, VY), (X, VX)] {
        m.ram.set_l(
            t + pos,
            m.ram
                .l(t + pos)
                .wrapping_add((i32::from(m.ram.w(t + speed) as i16) << 8) as u32),
        );
    }
    m.ram.set_w(t + VX, m.ram.w(t + VX).wrapping_sub(40));
    if !(-47..304).contains(&(m.ram.w(t + Y) as i16))
        || !(-351..48).contains(&(m.ram.w(t + X) as i16))
    {
        tasks::kill(&mut m.ram, t).unwrap();
    }
}
/// Routine 0xb940e/0xb9416: leave the screen and remove descendants.
pub(crate) fn retire(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_l(t + 28, 0xb9416);
    let x = m.ram.w(t + X).wrapping_sub(6);
    m.ram.set_w(t + X, x);
    if x as i16 <= -368 {
        tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
        tasks::kill(&mut m.ram, t).unwrap();
    }
}
/// Routine 0xb8e44: follow the parent and animate using ROM offset tables.
pub fn follow(m: &mut Machine, p: &Program, t: u32) {
    let state = m.ram.w(0x406ee2);
    if state == 8 {
        return;
    }
    if state == 12 {
        retire(m, p, t);
        return;
    }
    let parent = m.ram.l(t + 12);
    let index = m.ram.w(t + 20);
    if m.ram.w(parent + 56) == 22883 {
        m.ram.set_w(
            t + VY,
            p.w(0xb8dceu32.wrapping_add_signed(i32::from(index as i16))),
        );
        m.ram.set_w(
            t + VX,
            p.w(0xb8dd0u32.wrapping_add_signed(i32::from(index as i16))),
        );
        m.ram.set_l(t + 28, 0xb8df6);
        fly(m, p, t);
        return;
    }
    m.ram.set_w(t + Y, m.ram.w(parent + Y));
    m.ram.set_w(t + X, m.ram.w(parent + X));
    let frame = m.ram.w(parent + 46).wrapping_sub(64);
    m.ram.set_b(
        t + 47,
        p.b(0xb8ebau32.wrapping_add_signed(i32::from(frame as i16))),
    );
    let offset = p.b(0xb8eceu32.wrapping_add_signed(i32::from(frame as i16)));
    m.residue.d[5] = u32::from(offset);
    word(m, 2, index);
    let table =
        0xb8ee2u32.wrapping_add_signed(i32::from(frame.wrapping_shl(4).wrapping_add(index) as i16));
    word(m, 1, p.b(table) as i8 as i16 as u16);
    m.ram.set_w(t + 40, m.residue.d[1] as u16);
    word(m, 1, (p.b(table + 1) as i8 as i16).wrapping_add(32) as u16);
    m.ram.set_w(t + 42, m.residue.d[1] as u16);
    let depth = m.ram.w(parent + 48);
    word(
        m,
        1,
        (depth & 0xff00)
            | u16::from(
                (depth as u8)
                    .wrapping_add(p.b(table + 2))
                    .wrapping_add(offset),
            ),
    );
    m.ram.set_w(t + 48, m.residue.d[1] as u16);
    follow_animation(m, p, t, index);
}
/// Routine 0xb903a: shared ending animation, also entered by other followers.
pub fn follow_animation(m: &mut Machine, p: &Program, t: u32, index: u16) {
    let parent = m.ram.l(t + 12);
    let timer = m.ram.b(t + TIMER);
    m.ram.set_b(t + TIMER, timer.wrapping_sub(1));
    if timer as i8 <= 1 {
        m.residue.d[1] = if m.ram.b(t + 54) == 1 {
            4
        } else {
            p.l(0xb9022u32.wrapping_add_signed(i32::from(index as i16)))
        };
        m.ram.set_b(t + TIMER, m.residue.d[1] as u8);
        m.ram
            .set_b(t + PHASE, m.ram.b(t + PHASE).wrapping_add(1) & 3);
    }
    let phase = m.ram.b(t + PHASE);
    let mut code = m.ram.w(t + 46);
    m.residue.d[1] = u32::from(phase);
    if code as i16 <= 107 {
        let low = code & 15;
        word(m, 3, low);
        let candidate =
            (low & 0xff00) | u16::from((low as u8).wrapping_add(p.b(0xb9032 + u32::from(phase))));
        let low = if candidate & 128 != 0 {
            m.residue.d[3] = 11;
            11
        } else if candidate as i16 > 11 {
            m.residue.d[3] = 0;
            0
        } else {
            word(m, 3, candidate);
            candidate
        };
        code = (code & !15) | low;
    } else {
        code =
            (code & 0xff00) | u16::from((code as u8).wrapping_add(p.b(0xb9036 + u32::from(phase))));
    }
    m.ram.set_w(t + 46, if code == 108 { 96 } else { code });
    if m.ram.w(0x406fc8) == 0x9999
        && p.l(0xb9186u32.wrapping_add_signed(i32::from(index as i16))) as u16 as i16
            >= m.ram.w(0x407a48) as i16
    {
        if m.ram.b(t + 54) != 1 {
            crate::ghost_sprite::sound(m, p, 372, 1);
            crate::ghost_sprite::sound(m, p, 343, 1);
            m.ram.set_l(parent + 112, m.ram.l(parent + 28));
            m.ram.set_l(parent + 28, 0xb8a3c);
            if index == 0 {
                m.ram.set_w(0x406ef2, 402);
                crate::ghost_sprite::sound(m, p, 402, 0);
                m.ram.set_l(parent + 112, 0xb7e42);
            }
        }
        m.ram.set_b(t + 54, 1);
        m.ram.set_w(t + 50, 14);
    }
    if m.ram.b(t + 54) == 1 && m.ram.w(t + 46) as i16 <= 107 {
        m.ram.set_w(t + 46, (m.ram.w(t + 46) & 15) + 144);
    }
}

/// Routine 0xb9450: select a cycling ROM palette until the ending marker.
pub fn palette_cycle(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(0x406fc8) == 0x9999 {
        m.ram.set_l(t + 28, 0xb94bc);
        m.ram.set_b(t + 78, 129);
        m.ram.set_b(t + 79, 1);
        palette_pulse(m, p, t);
        return;
    }
    match m.ram.w(0x406ee2) {
        8 => return,
        12 => {
            tasks::kill(&mut m.ram, t).unwrap();
            return;
        }
        _ => {}
    }
    let index = p.w(0xb9430 + u32::from(m.ram.w(0x406e66) & 30));
    word(m, 1, 0x4000);
    m.residue.d[2] = 0xc0001;
    crate::round_video::palettes(m, p, index, 0x4000, 0xc0001);
    m.ram.set_b(0x406b0e, 128);
    m.ram.set_b(0x406b1e, 0);
}
/// Routine 0xb94bc: transform a small palette on alternate calls.
/// The computed intensity remains in D1; task +78 is never updated.
pub fn palette_pulse(m: &mut Machine, _: &Program, t: u32) {
    match m.ram.w(0x406ee2) {
        8 => return,
        4 | 12 => {
            tasks::kill(&mut m.ram, t).unwrap();
            return;
        }
        _ => {}
    }
    let timer = m.ram.b(t + 74).wrapping_add(1);
    m.ram.set_b(t + 74, timer);
    if timer & 1 != 0 {
        return;
    }
    let level = m.ram.b(t + 78).wrapping_add(m.ram.b(t + 79));
    m.residue.d[1] = u32::from(level);
    if level == 129 || level == 240 {
        m.ram.set_b(t + 79, m.ram.b(t + 79).wrapping_neg());
    }
    crate::palette::transform(&mut m.ram, level, 13, 0x406bc9, 0x406863, false);
    m.ram.set_b(0x406b02, 255);
}

/// Routine 0xb9880: accelerate toward the object stored at task +120.
pub fn seek(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(0x406ee2) {
        8 => return,
        12 => {
            retire(m, p, t);
            return;
        }
        _ => {}
    }
    let target = m.ram.l(t + 120);
    let dy = m.ram.w(t + Y).wrapping_sub(m.ram.w(target + Y));
    let dx = m.ram.w(t + X).wrapping_sub(m.ram.w(target + X));
    if dy.wrapping_add(11) >= 22 || dx.wrapping_add(11) >= 22 {
        let angle = crate::round_banner::angle(p, dy.wrapping_neg(), dx.wrapping_neg());
        m.ram.set_w(t + 124, angle);
        let (y, x) = crate::round_banner::vector(p, angle);
        m.ram.set_w(t + 80, y);
        m.ram.set_w(t + 82, x);
        let phase = angle.wrapping_add(16384) & 0xff00;
        let a = p.w(0x2ece + u32::from(phase >> 7));
        let b = p.w(0x2ece + u32::from(phase.wrapping_add(256) >> 7));
        let product = i32::from(angle & 255) * i32::from(b.wrapping_sub(a) as i16);
        m.residue.d[2] = (((product >> 8) as u32) & 0xffff0000) | u32::from(x);
        let speed = i32::from(m.ram.w(t + 58) as i16);
        let delta_y = (speed * i32::from(y as i16)) >> 6;
        let delta_x = (speed * i32::from(x as i16)) >> 6;
        m.residue.d[1] = delta_y as u32;
        m.residue.d[3] = 6;
        m.ram
            .set_l(t + Y, m.ram.l(t + Y).wrapping_sub(delta_y as u32));
        m.ram
            .set_l(t + X, m.ram.l(t + X).wrapping_sub(delta_x as u32));
        let speed = m.ram.w(t + 58).wrapping_add(80);
        m.ram
            .set_w(t + 58, if speed as i16 > 1664 { 1664 } else { speed });
        if m.ram.b(0x406e67) & 1 == 0 {
            m.ram
                .set_w(t + 46, (m.ram.w(t + 46).wrapping_add(1) & 3) + 112);
        }
        return;
    }
    let object = m.ram.l(0x406ea0);
    if m.ram.w(object + 56) == 8 {
        let parent = m.ram.l(t + 12);
        if let Some(c) = tasks::spawn(&mut m.ram, parent, 2) {
            m.ram.set_l(c + 28, 0xb9a06);
            m.ram.set_b(c + 78, 255);
        }
    }
    for (f, v) in [(44, 1), (40, 8), (42, 8), (46, 82)] {
        m.ram.set_w(t + f, v);
    }
    m.ram.set_b(t + 79, 4);
    m.ram.set_l(t + 28, 0xb998e);
    seek_flash(m, p, t);
}
/// Routine 0xb998e: show the next frame after the byte countdown.
pub fn seek_flash(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.b(t + 79);
    m.ram.set_b(t + 79, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    m.ram.set_w(t + 46, 83);
    m.ram.set_b(t + 79, 4);
    m.ram.set_l(t + 28, 0xb99aa);
    seek_finish(m, p, t);
}
/// Routine 0xb99aa: count the arrival, issue sounds and remove the object.
pub fn seek_finish(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.b(t + 79);
    m.ram.set_b(t + 79, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    if m.ram.w(0x400cb2).wrapping_add(5) & 7 == 0 {
        crate::ghost_sprite::sound(m, p, 372, 1);
    }
    crate::ghost_sprite::sound(m, p, 342, 1);
    m.ram.set_w(0x406fca, m.ram.w(0x406fca).wrapping_add(1));
    tasks::kill(&mut m.ram, t).unwrap();
}
/// Routine 0xb9a06: lower one palette level while its current level permits.
pub fn fade_step(m: &mut Machine, _: &Program, t: u32) {
    if matches!(m.ram.w(0x406ee2), 8 | 12) || m.ram.w(0x407a48) == 1 {
        tasks::kill(&mut m.ram, t).unwrap();
        return;
    }
    let level = m.ram.b(t + 78);
    m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(level);
    if level < m.ram.b(0x406b1f) {
        tasks::kill(&mut m.ram, t).unwrap();
        return;
    }
    let level = level.wrapping_sub(14);
    m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(level);
    if level < 129 {
        m.ram.set_b(0x406b1f, 128);
        tasks::kill(&mut m.ram, t).unwrap();
        return;
    }
    m.ram.set_b(0x406b0f, level);
    m.ram.set_b(t + 78, level);
}

/// Routine 0xb76c6: count remaining items, animate and touch nearby players
/// (role inferred). The threshold sequence eventually enters 0xb77da.
pub fn counter_object(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(0x406ee2) {
        8 => return,
        12 => {
            retire(m, p, t);
            return;
        }
        _ => {}
    }
    let count = m.ram.w(0x407a48).wrapping_sub(1);
    word(m, 5, count);
    if count as i16 <= m.ram.w(t + 124) as i16 {
        if !counter_marker(m, p, t) {
            return;
        }
        let phase = m.ram.w(0x406fc8).wrapping_add(4);
        m.ram.set_w(0x406fc8, phase);
        if phase as i16 <= 12 {
            let step = m.ram.w(t + 126);
            word(m, 5, step);
            m.ram.set_w(t + 124, m.ram.w(t + 124).wrapping_sub(step));
            m.ram.set_w(t + X, (-80i16) as u16);
            m.ram.set_l(t + 28, 0xb7154);
            m.ram.set_l(t + 120, 0xb8d01);
            crate::ghost_sprite::sound(m, p, 340, 1);
            // The 0xb7154 fallthrough decrements the fixed delay 30 to 29;
            // its stream-completion arm cannot occur in this invocation.
            m.ram.set_b(t + 78, 29);
            counter_contacts(m, p);
            return;
        }
        m.ram.set_w(t + 124, (-999i16) as u16);
    }
    let old = m.ram.b(t + 78);
    m.ram.set_b(t + 78, old.wrapping_sub(1));
    if old as i8 <= 1 {
        m.ram.set_b(t + 78, 4);
        let mut stream = m.ram.l(t + 120);
        if stream == 0 {
            let index = if m.ram.w(0x407a48) == 1 {
                0
            } else {
                m.ram.w(0x406eee) & 60
            };
            stream = p.l(0xb8c7c + u32::from(index));
        }
        let code = if stream < 0x400000 {
            p.b(stream)
        } else {
            m.ram.b(stream)
        };
        if code == 0 {
            m.ram.set_l(t + 120, 0);
        } else {
            m.ram.set_b(t + 47, code);
            m.ram.set_l(t + 120, stream + 1);
        }
        if m.ram.w(t + 124) == (-999i16) as u16
            && (0..4).fold(0u32, |sum, i| sum.wrapping_add(m.ram.l(0x406fcc + i * 4))) == 0
        {
            m.ram.set_w(t + 46, 66);
            m.ram.set_l(t + 28, 0xb77da);
            m.ram.set_w(t + 58, 64);
            counter_departure(m, p, t);
            return;
        }
    }
    counter_contacts(m, p);
}
/// Routine 0xb91c0: create a marker at the current threshold's ROM position.
fn counter_marker(m: &mut Machine, p: &Program, t: u32) -> bool {
    let saved = m.residue.d[5];
    let phase = m.ram.w(0x406fc8);
    word(m, 5, phase);
    let Some(c) = crate::task::spawn(m, p, t, 3, 0xb928c, 0xb922c) else {
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x8426a });
        return false;
    };
    for (field, value) in [
        (120, phase),
        (Y, p.w(0xb91b0 + u32::from(phase))),
        (X, p.w(0xb91b2 + u32::from(phase))),
        (40, 4),
        (42, 4),
        (52, 1),
        (44, 0),
        (46, 180),
        (50, 1),
        (74, phase >> 2),
    ] {
        m.ram.set_w(c + field, value);
    }
    crate::ghost_sprite::sound(m, p, 314, 1);
    m.residue.d[5] = saved;
    true
}
/// Routines 0xb7774 and 0xb8c30: damage players in the object's rectangle.
pub(crate) fn counter_contacts(m: &mut Machine, p: &Program) {
    for (slot, edge) in [(0x406e78, -96i16), (0x406e7c, -80)] {
        let player = m.ram.l(slot);
        if player == 0
            || m.ram.w(player + X) as i16 <= edge
            || !(93..=154).contains(&(m.ram.w(player + Y) as i16))
            || m.ram.w(player + 96) as i16 > 0
        {
            continue;
        }
        let old = m.ram.b(player + 55);
        let active = old.wrapping_sub(1);
        if (active as i8) < 0 {
            continue;
        }
        m.ram.set_b(player + 55, active);
        if old as i8 > 1 {
            continue;
        }
        m.ram.set_l(player + 112, m.ram.l(player + 28));
        m.ram.set_l(player + 28, 0x93a26);
        m.ram
            .set_w(player + 48, m.ram.w(player + 48).wrapping_sub(2));
        crate::ghost_sprite::sound(m, p, 369, 1);
    }
}
/// Routine 0xb77da and the fixed, nonzero first record reached at 0xb783a.
pub fn counter_departure(m: &mut Machine, p: &Program, t: u32) {
    let speed = m.ram.w(t + 58);
    word(m, 1, speed);
    m.ram.set_l(
        t + X,
        m.ram
            .l(t + X)
            .wrapping_sub((i32::from(speed as i16) as u32) << 8),
    );
    let next = speed.wrapping_add(8);
    let next = if next as i16 > 512 { 512 } else { next };
    word(m, 1, next);
    m.ram.set_w(t + 58, next);
    if m.ram.w(t + X) as i16 <= -176 {
        let stream = 0xb8c20;
        m.ram.set_l(t + 120, stream + 2);
        m.ram.set_l(t + 28, 0xb783a);
        crate::ghost_sprite::sound(m, p, 333, 1);
        // The fixed first record has a nonzero sprite byte (verified ROM).
        m.ram.set_b(t + 47, p.b(stream));
        m.ram.set_b(t + 78, p.b(stream + 1));
    }
    object_depth(m, t);
}
/// Routine 0x9320a: shared depth byte, used by high-region departing actors.
pub(crate) fn object_depth(m: &mut Machine, t: u32) {
    m.ram
        .set_b(t + 49, (m.ram.w(t + X) & 511).wrapping_sub(220) as u8);
}
/// Routine 0xb89bc: follow vertical stream hints while accelerating off screen.
pub fn stream_flight(m: &mut Machine, p: &Program, t: u32) {
    let speed = m.ram.w(t + 58);
    m.ram.set_l(
        t + X,
        m.ram
            .l(t + X)
            .wrapping_add((i32::from(speed as i16) as u32) << 8),
    );
    let stream = m.ram.l(t + 120);
    let read = |at| if at < 0x400000 { p.w(at) } else { m.ram.w(at) };
    let y_hint = read(stream);
    let x_hint = read(stream + 2);
    word(m, 1, x_hint);
    let mut speed = speed;
    if x_hint as i16 <= 2048 {
        speed = speed.wrapping_add(4);
    }
    m.ram.set_l(t + 120, stream + 14);
    if y_hint as i16 > 5000 {
        m.ram.set_w(t + Y, m.ram.w(t + Y).wrapping_sub(1));
    } else if y_hint as i16 <= 3000 {
        m.ram.set_w(t + Y, m.ram.w(t + Y).wrapping_add(1));
    }
    speed = speed.wrapping_add(4);
    m.ram
        .set_w(t + 58, if speed as i16 > 512 { 512 } else { speed });
    if m.ram.w(t + X) as i16 >= 16 {
        tasks::kill(&mut m.ram, t).unwrap();
    }
}
/// Routine 0xb8d8c: consume sprite/offset/delay triples, then resume movement.
pub fn return_sequence(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(0x406ee2) {
        8 => return,
        12 => {
            retire(m, p, t);
            return;
        }
        _ => {}
    }
    let old = m.ram.b(t + 78);
    m.ram.set_b(t + 78, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    let a = m.ram.l(t + 120);
    let read = |at| if at < 0x400000 { p.b(at) } else { m.ram.b(at) };
    let code = read(a);
    if code == 0 {
        m.ram.set_l(t + 28, 0x898cc);
        return;
    }
    let offset = read(a + 1);
    let delay = read(a + 2);
    m.ram.set_b(t + 47, code);
    m.ram.set_b(t + 43, offset);
    m.ram.set_b(t + 78, delay);
    m.ram.set_l(t + 120, a + 3);
}
/// Routine 0xb9400: remove a collected marker after its children finish.
pub fn marker_wait(m: &mut Machine, _: &Program, t: u32) {
    if m.ram.w(t + 16) as i16 <= 0 {
        tasks::kill(&mut m.ram, t).unwrap();
    }
}
/// Routine 0xb928c: animate a threshold marker and award its particle burst.
pub fn threshold_marker(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(0x406ee2) {
        8 => return,
        12 => {
            retire(m, p, t);
            return;
        }
        _ => {}
    }
    let frame = m.ram.w(0x406e66);
    let phase = (frame.wrapping_add(1) & 28) >> 2;
    word(m, 1, phase);
    let index = m.ram.w(t + 120).wrapping_mul(2).wrapping_add(phase);
    word(m, 2, index);
    m.ram.set_b(t + 51, p.b(0xb926c + u32::from(index)));
    m.ram
        .set_b(t + 47, p.b(0xb9264 + u32::from((frame & 56) >> 3)));
    object_depth(m, t);
    let old = m.ram.w(t + 48);
    let next = old.wrapping_sub(1);
    m.ram
        .set_w(t + 48, if next & 32768 != 0 { 0 } else { next });
    let mut touching = 0;
    for slot in [0x406e78, 0x406e7c] {
        let a = m.ram.l(slot);
        if a != 0
            && m.ram.w(a + Y).wrapping_sub(m.ram.w(t + Y)).wrapping_add(8) < 16
            && m.ram.w(a + X).wrapping_sub(m.ram.w(t + X)).wrapping_add(8) < 16
        {
            touching = a;
            break;
        }
    }
    if touching == 0 {
        return;
    }
    crate::ghost_sprite::sound(m, p, 379, 1);
    let controller = m.ram.l(touching + 12);
    m.ram
        .set_w(controller + 84, m.ram.w(controller + 84).wrapping_add(1));
    m.ram
        .set_w(controller + 80, m.ram.w(controller + 80).wrapping_add(4));
    m.ram.set_w(touching + 96, 60);
    let slot = m.ram.w(t + 120);
    m.ram.set_l(0x406fcc + u32::from(slot), 0);
    let cfg = m.ram.l(0x406b62) + u32::from((slot >> 2) + 2);
    let colour = if cfg < 0x400000 {
        p.b(cfg)
    } else {
        m.ram.b(cfg)
    };
    m.ram.set_b(t + 51, colour);
    m.ram.set_w(0x406f74, m.ram.w(t + Y));
    if !crate::high_items::particles(m, p, t, false) {
        return;
    }
    crate::ghost_sprite::sound(m, p, 305, 1);
    crate::ghost_sprite::sound(m, p, 374, 1);
    let parent = m.ram.l(t + 12);
    let handler = m.ram.l(parent + 28);
    if handler as i32 >= 0xba5a4 {
        m.ram.set_b(parent + 72, 0);
        m.ram.set_b(parent + 70, 0);
    } else {
        m.ram.set_l(parent + 66, handler);
        m.ram.set_l(parent + 28, 0xba5a4);
    }
    m.ram.set_l(t + 28, 0xb9400);
    m.ram.set_w(t + 52, 0);
    marker_wait(m, p, t);
}

/// Routine 0xba5ba: temporarily animate the owner, then restore its handler.
pub fn resume_animation(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.b(t + 70);
    m.ram.set_b(t + 70, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    m.ram.set_b(t + 70, 5);
    let index = m.ram.b(t + 72);
    m.ram.set_b(t + 72, index.wrapping_add(1));
    let code = p.b(0xb8cdf + u32::from(index));
    m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(code);
    if code != 0 {
        m.ram.set_b(t + 47, code);
    } else {
        m.ram.set_l(t + 28, m.ram.l(t + 66));
        m.ram.set_l(t + 66, 0);
        m.ram.set_w(t + 46, m.ram.w(t + 96));
    }
}
/// Routine 0xb9df0: slow the parent until the last child finishes.
pub fn parent_slowdown(m: &mut Machine, _: &Program, t: u32) {
    let parent = m.ram.l(t + 12);
    let speed = m.ram.w(parent + 58).wrapping_sub(24);
    m.ram
        .set_w(parent + 58, if speed as i16 > 128 { speed } else { 0 });
    if m.ram.w(t + 16) as i16 <= 0 {
        m.ram.set_w(0x407a48, 1);
        m.ram.set_w(parent + 58, 112);
        tasks::kill(&mut m.ram, t).unwrap();
    }
}
