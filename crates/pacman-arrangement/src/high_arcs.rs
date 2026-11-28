//! Direction-dispatched player/ghost arcs, 0xaf9d6..0xb00d8 (roles inferred).
//! +66/+68 are target words, +74 the step, +76 the span/frame delay,
//! +78 a shift count, +124 the axis selector and +126 the step scale.
use crate::{Native, program::Program};
use ncv2_core::system::{Halt, Machine, Residue, tasks};
const PULSE: Residue = Residue {
    d: [0, 0x80000000, 0, 0, 0, 0, 0, 0],
    ..Residue::NONE
};
pub const HANDLERS: &[Native] = &[
    Native::new(0xaf9d6, player_dispatch),
    Native {
        inherited: PULSE,
        ..Native::new(0xafaee, up_animation)
    },
    Native::new(0xafb1e, up_motion),
    Native {
        inherited: PULSE,
        ..Native::new(0xafc34, up_finish)
    },
    Native {
        inherited: PULSE,
        ..Native::new(0xafe2e, down_animation)
    },
    Native::new(0xafe5e, down_motion),
    Native {
        inherited: PULSE,
        ..Native::new(0xaff68, down_finish)
    },
    Native::new(0xb00ca, shape_dispatch),
    Native::new(0xb0064, input_mask),
];
const Y: u32 = 32;
const X: u32 = 36;
fn word(m: &mut Machine, r: usize, v: u16) {
    m.residue.d[r] = (m.residue.d[r] & 0xffff0000) | u32::from(v);
}
fn byte(m: &mut Machine, r: usize, v: u8) {
    m.residue.d[r] = (m.residue.d[r] & 0xffffff00) | u32::from(v);
}
fn read(m: &Machine, p: &Program, a: u32) -> u8 {
    if a < 0x400000 { p.b(a) } else { m.ram.b(a) }
}
fn reverse(m: &Machine, t: u32) -> bool {
    match m.ram.b(t + 64) {
        1 => false,
        3 => true,
        0 | 2 => {
            let index = (m.ram.w(t + Y) >> 3)
                .wrapping_add((m.ram.w(t + X).wrapping_neg() & !7).wrapping_mul(4));
            let at = 0x407012u32
                .wrapping_add_signed(i32::from(index as i16))
                .wrapping_sub(2);
            m.ram.b(at) != 0
        }
        direction => panic!("invalid arc direction {direction}"),
    }
}
/// Routine 0xaf9d6 and setup entries 0xaf9f6/0xafa18/0xafd58.
pub fn player_dispatch(m: &mut Machine, p: &Program, t: u32) {
    let down = reverse(m, t);
    m.ram.set_w(t + 56, 16);
    m.ram.set_l(t + 120, if down { 0xb00b7 } else { 0xb00a4 });
    m.ram.set_l(t + 28, if down { 0xafe2e } else { 0xafaee });
    if !setup(m, p, t, down, false) {
        return;
    }
    m.ram.set_w(t + 96, 60);
    animation(m, p, t, down);
}
/// Routine 0xb00ca and setup entries 0xb00ea/0xb010c/0xb0890.
pub fn shape_dispatch(m: &mut Machine, p: &Program, t: u32) {
    let down = reverse(m, t);
    let kind = m.ram.w(t + 20);
    let state = m.ram.b(t + 54);
    let normal = (kind as i16) < 32 || state == 2;
    let index = if normal {
        (i16::from(state as i8) as u16).wrapping_mul(4)
    } else if state == 1 {
        16
    } else {
        kind.wrapping_sub(32)
    };
    word(m, 2, index);
    let table: u32 = match (down, normal, kind == 16) {
        (false, true, false) => 0xb0136,
        (false, true, true) => 0xb0196,
        (false, false, _) => 0xb0146,
        (true, true, false) => 0xb08ba,
        (true, true, true) => 0xb091a,
        (true, false, _) => 0xb08ca,
    };
    m.ram.set_w(t + 56, 16);
    m.ram.set_l(
        t + 120,
        p.l(table.wrapping_add_signed(i32::from(index as i16))),
    );
    m.ram.set_l(t + 28, if down { 0xb09fe } else { 0xb027a });
    if !setup(m, p, t, down, true) {
        return;
    }
    m.ram.set_b(t + 103, 1);
    m.ram.set_w(t + 52, 1);
    if down {
        crate::high_transitions::reverse_intro(m, p, t);
    } else {
        crate::high_transitions::intro(m, p, t);
    }
}
/// Common setup at 0xafa32/0xafd72/0xb01b8/0xb093c, including the signed
/// DIVS remainder packed into the high word before its arithmetic shift.
fn setup(m: &mut Machine, p: &Program, t: u32, down: bool, shape: bool) -> bool {
    let dy = m.ram.w(t + 66).wrapping_sub(m.ram.w(t + Y));
    let dx = m.ram.w(t + 68).wrapping_sub(m.ram.w(t + X));
    let ay = (dy as i16).wrapping_abs() as u16;
    let ax = (dx as i16).wrapping_abs() as u16;
    word(m, 3, ay);
    word(m, 4, ax);
    word(m, 1, dy);
    word(m, 2, dx);
    let y_axis = (ay as i16) >= (ax as i16);
    m.ram.set_w(t + 76, if y_axis { ay } else { ax });
    m.ram.set_w(t + 124, u16::from(!y_axis));
    let angle = crate::round_banner::angle(p, dy, dx);
    let (vy, vx) = crate::round_banner::vector(p, angle);
    m.ram.set_w(t + 80, vy);
    m.ram.set_w(t + 82, vx);
    word(m, 6, ay);
    word(m, 7, ax);
    let reg = if y_axis { 1 } else { 2 };
    let value = if y_axis { dy } else { dx };
    let divisor = if y_axis { vy } else { vx };
    m.residue.d[reg] = i32::from(value as i16) as u32;
    if divisor == 0 {
        let address = match (shape, down, y_axis) {
            (false, false, true) => 0xafa9e,
            (false, false, false) => 0xafaac,
            (false, true, true) => 0xafdde,
            (false, true, false) => 0xafdec,
            (true, false, true) => 0xb0224,
            (true, false, false) => 0xb0232,
            (true, true, true) => 0xb09a8,
            (true, true, false) => 0xb09b6,
        };
        m.halt = Some(Halt::CpuFault { address });
        return false;
    }
    let divided = divs(i32::from(value as i16), divisor as i16);
    let shifted = (divided as i32) >> 14;
    let shifted = if shifted < 0 {
        (shifted as u32 & 0xffff0000) | u32::from((shifted as u16).wrapping_neg())
    } else {
        shifted as u32
    };
    m.residue.d[reg] = shifted;
    if !y_axis {
        word(m, 1, shifted as u16);
    }
    m.residue.d[1] = u32::from(m.residue.d[1] as u16) * 9;
    word(m, 1, (m.residue.d[1] as u16) >> 2);
    let small = (ay as i16) <= 16;
    if small {
        word(m, 1, (m.residue.d[1] as u16) >> 1);
    }
    m.ram.set_w(t + 126, m.residue.d[1] as u16);
    word(
        m,
        1,
        (m.residue.d[1] as u16).wrapping_add(if small { 512 } else { 896 }),
    );
    m.ram.set_w(t + 74, m.residue.d[1] as u16);
    m.ram.set_b(t + 78, if small { 8 } else { 7 });
    true
}
fn divs(dividend: i32, divisor: i16) -> u32 {
    let n = i64::from(dividend);
    let d = i64::from(divisor);
    let q = n / d;
    if !(-32768..=32767).contains(&q) {
        dividend as u32
    } else {
        (u32::from((n % d) as i16 as u16) << 16) | u32::from(q as i16 as u16)
    }
}
/// Routine 0xafaee: palette pulse and the upward arc's byte animation.
pub fn up_animation(m: &mut Machine, p: &Program, t: u32) {
    animation(m, p, t, false)
}
/// Routine 0xafe2e: palette pulse and the downward arc's byte animation.
pub fn down_animation(m: &mut Machine, p: &Program, t: u32) {
    animation(m, p, t, true)
}
fn animation(m: &mut Machine, p: &Program, t: u32, down: bool) {
    pulse(m, p, t);
    m.ram.set_w(t + 52, 1);
    m.ram.set_w(t + 96, m.ram.w(t + 96).wrapping_add(1));
    let cursor = m.ram.l(t + 120);
    let code = read(m, p, cursor);
    if code != 255 {
        m.ram.set_b(t + 47, code);
        m.ram.set_l(t + 120, cursor + 1);
        return;
    }
    m.ram.set_l(t + 28, if down { 0xafe5e } else { 0xafb1e });
    motion(m, p, t, down);
}
/// Routine 0xafb1e: approach the upward arc's target.
pub fn up_motion(m: &mut Machine, p: &Program, t: u32) {
    motion(m, p, t, false)
}
/// Routine 0xafe5e: approach the downward arc's target.
pub fn down_motion(m: &mut Machine, p: &Program, t: u32) {
    motion(m, p, t, true)
}
fn motion(m: &mut Machine, p: &Program, t: u32, down: bool) {
    let step = i32::from(m.ram.w(t + 74) as i16);
    let dy = (step * i32::from(m.ram.w(t + 80) as i16)) >> 6;
    let dx = (step * i32::from(m.ram.w(t + 82) as i16)) >> 6;
    m.ram
        .set_l(t + Y, m.ram.l(t + Y).wrapping_sub(dy as u32) & 0xffffff);
    m.ram.set_l(t + X, m.ram.l(t + X).wrapping_sub(dx as u32));
    m.residue.d[1] = dy as u32;
    m.residue.d[2] = dx as u32;
    let y = m.ram.w(t + Y).wrapping_sub(m.ram.w(t + 66));
    let x = m.ram.w(t + X).wrapping_sub(m.ram.w(t + 68));
    word(m, 4, (y as i16).wrapping_abs() as u16);
    word(m, 5, (x as i16).wrapping_abs() as u16);
    word(m, 1, x);
    let near_y = y.wrapping_add(3) < 6;
    if near_y {
        word(m, 1, x.wrapping_add(3));
    }
    if near_y && x.wrapping_add(3) < 6 {
        m.ram.set_w(t + Y, m.ram.w(t + 66));
        m.ram.set_w(t + X, m.ram.w(t + 68));
        m.ram.set_w(t + 42, 8);
        m.ram.set_w(t + 74, 36);
        m.ram.set_w(t + 76, 1);
        m.ram.set_l(t + 28, if down { 0xaff68 } else { 0xafc34 });
        landing_sound(m, p, t);
        return;
    }
    let distance = if m.ram.w(t + 124) == 0 {
        m.residue.d[4]
    } else {
        m.residue.d[5]
    } as u16;
    let dividend = (i32::from(distance as i16) as u32).rotate_left(16) >> 1;
    m.residue.d[4] = dividend;
    let span = m.ram.w(t + 76);
    if span == 0 {
        m.halt = Some(Halt::CpuFault {
            address: if down { 0xafeba } else { 0xafb7a },
        });
        return;
    }
    let q = dividend / u32::from(span);
    let divided = if q > 65535 {
        dividend
    } else {
        ((dividend % u32::from(span)) << 16) | q
    };
    m.residue.d[4] = divided;
    let angle = divided as u16;
    crate::high_chase::vector(m, p, angle);
    let shift = m.ram.b(t + 78);
    byte(m, 7, shift);
    let height = (i32::from(m.residue.d[1] as u16 as i16) as u32)
        .checked_shr(u32::from(shift & 63))
        .unwrap_or(0);
    m.residue.d[1] = height;
    let height = (height as u16)
        .wrapping_add(8)
        .wrapping_add(if !down && m.ram.w(t + 44) == 2 { 24 } else { 0 });
    word(m, 1, height);
    m.ram.set_w(t + 42, height);
    let fraction = if (divided as u16 as i16) < 16384 {
        16384
    } else {
        divided as u16
    };
    let scale = (u32::from(fraction) * u32::from(m.ram.w(t + 126)))
        .wrapping_mul(2)
        .rotate_left(16);
    m.residue.d[4] = scale;
    word(m, 4, (scale as u16).wrapping_add(832));
    m.ram.set_w(t + 74, m.residue.d[4] as u16);
    crate::ending_objects::object_depth(m, t);
}
/// Landing suffixes 0xafbe6/0xaff1a retain byte SEQ/OR sound-variant residue.
fn landing_sound(m: &mut Machine, p: &Program, t: u32) {
    let mut code = 324u16;
    if m.ram.w(0x406eec) == 257 {
        let status = m.ram.b(t + 54);
        let flag = if status == 0 { 255 } else { 0 };
        byte(m, 2, flag);
        byte(m, 1, status | flag);
        code = (code & 0xff00) | u16::from((code as u8).wrapping_add(status | flag));
    } else {
        let y = m.ram.w(t + Y);
        word(m, 1, y);
        if y as i16 <= 70 {
            code -= 1;
        } else if y as i16 >= 185 {
            code += 1;
        }
    }
    crate::ghost_sprite::sound(m, p, code, 2);
}
/// Routine 0xafc34: pulse and finish the upward arc's landing frames.
pub fn up_finish(m: &mut Machine, p: &Program, t: u32) {
    finish(m, p, t, false)
}
/// Routine 0xaff68: pulse and finish the downward arc's landing frames.
pub fn down_finish(m: &mut Machine, p: &Program, t: u32) {
    finish(m, p, t, true)
}
fn finish(m: &mut Machine, p: &Program, t: u32, down: bool) {
    pulse(m, p, t);
    m.ram.set_w(t + 96, m.ram.w(t + 96).wrapping_add(1));
    m.ram.set_w(t + 52, 1);
    let old = m.ram.w(t + 76);
    m.ram.set_w(t + 76, old.wrapping_sub(1));
    if old as i16 > 1 {
        return;
    }
    m.ram.set_w(t + 76, 2);
    let a = (if down { 0xb007c_u32 } else { 0xafd30 })
        .wrapping_add_signed(i32::from(m.ram.w(t + 74) as i16));
    m.ram.set_w(t + 42, p.w(a));
    m.ram.set_w(t + 46, p.w(a + 2));
    let delta = if down { 73728 } else { (-73728i32) as u32 };
    m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_add(delta));
    let step = m.ram.w(t + 74).wrapping_sub(4);
    m.ram.set_w(t + 74, step);
    if step & 32768 == 0 {
        return;
    }
    m.ram.set_w(t + 42, 8);
    for f in [34, 38, 66, 68] {
        m.ram.set_w(t + f, 0);
    }
    m.ram.set_w(t + 80, 1024);
    m.ram.set_w(t + 82, 1024);
    let clock = m.ram.w(0x406fdc);
    if clock as i16 <= -300 {
        let elapsed = clock.wrapping_neg().wrapping_sub(300);
        let protection = 18i16.wrapping_sub((elapsed / 30) as i16).max(1) as u16;
        m.ram.set_w(t + 96, protection);
        let parent = m.ram.l(t + 12);
        let Some(c) = tasks::spawn(&mut m.ram, parent, 2) else {
            crate::task::overflow(m, p, parent);
            return;
        };
        m.ram.set_l(c + 28, 0xb0064);
        m.ram.set_l(
            c + 120,
            if m.ram.b(t + 54) == 0 {
                0x400824
            } else {
                0x400826
            },
        );
        m.ram.set_w(c + 74, 6);
        m.ram
            .set_w(c + 124, if down { (-3i16) as u16 } else { (-2i16) as u16 });
    }
    m.ram.set_w(t + 64, if down { 771 } else { 257 });
    m.ram.set_w(t + 60, if down { 1 } else { 65535 });
    m.ram.set_w(t + 62, 0);
    m.ram.set_l(t + 28, 0x90b4e);
    m.ram.set_w(t + 56, 0);
}
/// Routine 0xb0064: mask one input byte for the remaining word countdown.
pub fn input_mask(m: &mut Machine, _: &Program, t: u32) {
    let a = m.ram.l(t + 120);
    m.ram.set_b(a, m.ram.b(a) & m.ram.w(t + 124) as u8);
    let old = m.ram.w(t + 74);
    m.ram.set_w(t + 74, old.wrapping_sub(1));
    if old as i16 <= 1 {
        tasks::kill(&mut m.ram, t).unwrap();
    }
}

/// Routine 0x90a78: caller-side D2/D7 forwarding around the existing pulse.
/// Its early exits retain a word ramp; a palette write replaces D2 with
/// the sign-extended group multiplied unsigned by 48. D7 always retains 128.
fn pulse(m: &mut Machine, p: &Program, t: u32) {
    let amplitude = m.ram.w(t + 96).wrapping_sub(1);
    let amplitude = if amplitude & 32768 != 0 { 0 } else { amplitude };
    let mut level = amplitude.wrapping_add(128);
    let mut ramp = 128u16;
    if level as i16 > 255 {
        ramp = ramp.wrapping_add(level.wrapping_sub(255));
        level = 255;
    }
    word(m, 2, ramp);
    word(m, 7, 128);
    let frame = m.ram.w(0x406e66);
    let early = if level as i16 > 184 {
        frame & 1 == 0
    } else {
        frame & 3 == 0 && amplitude != 0
    };
    if !early {
        let a = m.ram.l(0x406b62) + u32::from(m.ram.b(t + 54) != 0);
        let group = read(m, p, a);
        m.residue.d[2] = u32::from(group as i8 as i16 as u16) * 48;
    }
    crate::transformation::pulse(m, p, t);
}
