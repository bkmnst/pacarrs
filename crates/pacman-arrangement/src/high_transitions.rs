//! Paired ghost shape transitions, routines 0xb027a..0xb101a. Roles are
//! inferred. +120 is a record pointer during animation and a word ramp
//! during travel; +124 changes from an axis selector/scale to acceleration.
use crate::{Native, program::Program};
use ncv2_core::system::{Halt, Machine};

pub const HANDLERS: &[Native] = &[
    Native::new(0xb027a, intro),
    Native::new(0xb02f2, travel),
    Native::new(0xb0526, compress),
    Native::new(0xb06a8, lift),
    Native::new(0xb09fe, reverse_intro),
    Native::new(0xb0a76, reverse_travel),
    Native::new(0xb0cb2, reverse_compress),
    Native::new(0xb0e34, reverse_lift),
];
const Y: u32 = 32;
const X: u32 = 36;
const HEIGHT: u32 = 72;
const STEP: u32 = 74;
const STREAM: u32 = 120;
const DELAY: u32 = 103;
fn word(m: &mut Machine, reg: usize, value: u16) {
    m.residue.d[reg] = (m.residue.d[reg] & 0xffff0000) | u32::from(value);
}
fn byte(p: &Program, m: &Machine, a: u32) -> u8 {
    if a < 0x400000 { p.b(a) } else { m.ram.b(a) }
}
fn active(m: &mut Machine, t: u32) -> bool {
    match m.ram.w(0x406ee2) {
        8 => false,
        12 => {
            m.ram.set_l(t + 28, 0x89858);
            false
        }
        _ => true,
    }
}
fn tick(m: &mut Machine, a: u32) -> bool {
    let old = m.ram.b(a);
    m.ram.set_b(a, old.wrapping_sub(1));
    old as i8 <= 1
}
fn geometry(m: &mut Machine, t: u32) {
    let attrs = m.ram.w(t + 44);
    m.residue.d[1] = u32::from(if attrs < 14 {
        4u16.wrapping_shl(u32::from(attrs))
    } else {
        0
    });
    word(m, 2, if attrs == 0 { 0 } else { 65535 });
    m.ram.set_w(t + 40, m.residue.d[1] as u16);
}
/// Routines 0x8911c and 0x9320a: refresh the state sprite and depth.
/// The sprite converter's MOVE.W of the attributes also escapes in D2.
fn sprite(m: &mut Machine, p: &Program, t: u32, depth: bool) {
    let state = m.ram.b(t + 54);
    let desired = m.ram.b(t + 95);
    let converts = state != 2
        && ((state != desired && desired == 1)
            || ((if state != desired { desired } else { state }) == 1 && m.ram.w(0x406f90) == 0));
    if converts {
        word(m, 2, m.ram.w(t + 44));
    }
    crate::ghost_entry::state_sprite(m, p, t);
    if depth {
        crate::ending_objects::object_depth(m, t);
    }
}
/// Routine 0xb027a: consume the initial shape records (inferred).
pub fn intro(m: &mut Machine, p: &Program, t: u32) {
    initial(m, p, t, false)
}
/// Routine 0xb09fe: consume the reverse transition's initial records.
pub fn reverse_intro(m: &mut Machine, p: &Program, t: u32) {
    initial(m, p, t, true)
}
fn initial(m: &mut Machine, p: &Program, t: u32, reverse: bool) {
    if !active(m, t) || !tick(m, t + DELAY) {
        return;
    }
    let a = m.ram.l(t + STREAM);
    let attr = byte(p, m, a);
    if attr == 255 {
        m.ram.set_b(t + DELAY, byte(p, m, a + 1));
        m.ram.set_l(t + 28, if reverse { 0xb0a76 } else { 0xb02f2 });
        m.ram.set_w(t + STREAM, 0);
        m.ram.set_w(t + 122, 6);
        moving(m, p, t, reverse);
        return;
    }
    m.residue.d[1] = u32::from(if attr < 14 {
        4u16.wrapping_shl(u32::from(attr))
    } else {
        0
    });
    m.ram.set_b(t + 45, attr);
    m.ram.set_w(t + 40, m.residue.d[1] as u16);
    m.ram.set_b(t + 47, byte(p, m, a + 1));
    m.ram.set_b(t + 43, byte(p, m, a + 2));
    m.ram.set_b(t + DELAY, byte(p, m, a + 3));
    m.ram.set_l(t + STREAM, a + 4);
    sprite(m, p, t, false);
}
/// Routine 0xb02f2: approach the transition's target (inferred).
pub fn travel(m: &mut Machine, p: &Program, t: u32) {
    moving(m, p, t, false)
}
/// Routine 0xb0a76: approach while cycling the reverse animation.
pub fn reverse_travel(m: &mut Machine, p: &Program, t: u32) {
    moving(m, p, t, true)
}
fn moving(m: &mut Machine, p: &Program, t: u32, reverse: bool) {
    if !active(m, t) {
        return;
    }
    let old = m.ram.w(t + 122);
    m.ram.set_w(t + 122, old.wrapping_sub(1));
    if old as i16 <= 1 {
        m.ram.set_w(t + 122, 3);
        let mut code = u16::from(m.ram.b(t + DELAY));
        if code & 15 == if reverse { 7 } else { 1 } {
            m.ram.set_w(t + 122, 32767);
        }
        if !reverse && code & 15 > 11 {
            code &= 240;
        }
        if m.ram.w(t + 44) == 0 {
            m.ram.set_b(t + 47, code.wrapping_add(4) as u8);
        } else {
            if m.ram.b(t + 54) == 1 {
                code = (code & 15) | if m.ram.w(t + 44) == 1 { 144 } else { 192 };
            }
            m.ram.set_b(t + 47, code as u8);
        }
        let next = if reverse {
            let n = (code as u8).wrapping_sub(1);
            if n & 240 != code as u8 & 240 {
                n.wrapping_add(12)
            } else {
                n
            }
        } else {
            (code as u8).wrapping_add(1)
        };
        m.ram.set_b(t + DELAY, next);
    }
    let speed = i32::from(m.ram.w(t + STEP) as i16);
    let dy = (speed * i32::from(m.ram.w(t + 80) as i16)) >> 6;
    let dx = (speed * i32::from(m.ram.w(t + 82) as i16)) >> 6;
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
        select_stream(m, p, t, reverse, false);
        m.ram.set_w(t + Y, m.ram.w(t + 66));
        m.ram.set_w(t + X, m.ram.w(t + 68));
        m.ram.set_w(t + STEP, 5);
        m.ram.set_w(t + 76, 1);
        m.ram.set_l(t + 28, if reverse { 0xb0cb2 } else { 0xb0526 });
        m.ram.set_b(t + DELAY, 1);
        shrinking(m, p, t, reverse);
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
            address: if reverse { 0xb0b5e } else { 0xb03d2 },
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
    let (sin, cos) = crate::round_banner::vector(p, angle);
    let phase = angle.wrapping_add(16384) & 0xff00;
    let a = p.w(0x2ece + u32::from(phase >> 7));
    let b = p.w(0x2ece + u32::from(phase.wrapping_add(256) >> 7));
    let product = (i32::from(b.wrapping_sub(a) as i16) * i32::from(angle & 255)) >> 8;
    m.residue.d[2] = (product as u32 & 0xffff0000) | u32::from(cos);
    let shift = m.ram.b(t + 78).wrapping_add(1) & 63;
    let h = (i32::from(sin as i16) as u32)
        .checked_shr(u32::from(shift))
        .unwrap_or(0);
    let ramp = m.ram.w(t + STREAM);
    word(m, 7, ramp);
    m.residue.d[1] = h;
    let h = (h as u16)
        .wrapping_add(8)
        .wrapping_add(if m.ram.w(t + 44) == 2 { 24 } else { 0 })
        .wrapping_add(ramp);
    word(m, 1, h);
    m.ram.set_w(t + 42, h);
    if (ramp as i16) < 32 {
        m.ram.set_w(t + STREAM, ramp.wrapping_add(1));
    }
    let fraction = if (divided as u16 as i16) < 4096 {
        4096
    } else {
        divided as u16
    };
    let scaled = (u32::from(fraction) * u32::from(m.ram.w(t + 126)))
        .wrapping_mul(2)
        .rotate_left(16);
    m.residue.d[4] = scaled;
    word(m, 4, (scaled as u16).wrapping_add(448));
    m.ram.set_w(t + STEP, m.residue.d[4] as u16);
    sprite(m, p, t, true);
}
/// Routines 0xb0430/0xb05c4 and 0xb0bbc/0xb0d50: choose a ROM record
/// stream using the object kind and its ordinary or combined state.
fn select_stream(m: &mut Machine, p: &Program, t: u32, reverse: bool, collapsed: bool) {
    let kind = m.ram.w(t + 20);
    let state = m.ram.b(t + 54);
    let combined = (kind as i16) >= 32;
    let state_for_combined = if collapsed { state & 127 } else { state };
    let normal = !combined || state_for_combined == 2;
    let offset = m
        .ram
        .w(t + 42)
        .wrapping_sub(if normal { 8 } else { 26 })
        .wrapping_mul(4);
    m.ram.set_w(t + HEIGHT, offset);
    let index = if normal {
        (i16::from(state as i8) as u16).wrapping_mul(4)
    } else if !collapsed && state & 128 != 0 {
        20
    } else if state_for_combined == 1 {
        16
    } else {
        kind.wrapping_sub(32)
    };
    word(m, 2, index);
    let table: u32 = match (reverse, collapsed, normal, kind == 16) {
        (false, false, true, false) => 0xb0464,
        (false, false, true, true) => 0xb04e6,
        (false, false, false, _) => 0xb0474,
        (false, true, true, false) => 0xb05f8,
        (false, true, true, true) => 0xb0674,
        (false, true, false, _) => 0xb0608,
        (true, false, true, false) => 0xb0bf0,
        (true, false, true, true) => 0xb0c72,
        (true, false, false, _) => 0xb0c00,
        (true, true, true, false) => 0xb0d84,
        (true, true, true, true) => 0xb0e00,
        (true, true, false, _) => 0xb0d94,
    };
    m.ram.set_l(
        t + STREAM,
        p.l(table.wrapping_add_signed(i32::from(index as i16))),
    );
}
/// Routine 0xb0526: shrink the shape before lifting it (inferred).
pub fn compress(m: &mut Machine, p: &Program, t: u32) {
    shrinking(m, p, t, false)
}
/// Routine 0xb0cb2: shrink the reverse transition's shape.
pub fn reverse_compress(m: &mut Machine, p: &Program, t: u32) {
    shrinking(m, p, t, true)
}
fn shrinking(m: &mut Machine, p: &Program, t: u32, reverse: bool) {
    if !active(m, t) {
        return;
    }
    if tick(m, t + DELAY) {
        let a = m.ram.l(t + STREAM);
        let attr = byte(p, m, a);
        if attr == 255 {
            m.ram
                .set_w(t + STEP, if m.ram.b(t + 54) & 128 == 0 { 3 } else { 16 });
        } else {
            m.ram.set_b(t + 45, attr);
            m.ram.set_w(t + 40, m.residue.d[1] as u16);
            m.ram.set_b(t + 47, byte(p, m, a + 1));
            m.ram.set_b(t + 43, byte(p, m, a + 2));
            m.ram.set_b(t + DELAY, byte(p, m, a + 3));
            m.ram.set_l(t + STREAM, a + 4);
        }
    }
    let height = m.ram.w(t + HEIGHT);
    let step = m.ram.w(t + STEP);
    let height_after = height.wrapping_sub(step);
    m.ram.set_w(t + HEIGHT, height_after);
    if i32::from(height as i16) - i32::from(step as i16) > 0 {
        geometry(m, t);
        let offset = (m.residue.d[1] as u16).wrapping_add(height_after >> 2);
        word(m, 1, offset);
        m.ram.set_w(t + 42, offset);
        sprite(m, p, t, true);
        return;
    }
    m.ram.set_w(t + HEIGHT, 0);
    select_stream(m, p, t, reverse, true);
    m.ram.set_l(t + 124, 32768);
    m.ram.set_l(t + 28, if reverse { 0xb0e34 } else { 0xb06a8 });
    m.ram.set_b(t + DELAY, 1);
    m.ram.set_w(t + 34, 0);
    m.ram.set_b(t + 54, m.ram.b(t + 54) & 127);
    lifting(m, p, t, reverse);
}
/// Routine 0xb06a8: accelerate upward and return to maze movement (inferred).
pub fn lift(m: &mut Machine, p: &Program, t: u32) {
    lifting(m, p, t, false)
}
/// Routine 0xb0e34: accelerate downward and return to maze movement.
pub fn reverse_lift(m: &mut Machine, p: &Program, t: u32) {
    lifting(m, p, t, true)
}
fn lifting(m: &mut Machine, p: &Program, t: u32, reverse: bool) {
    if !active(m, t) {
        return;
    }
    let velocity = m.ram.l(t + 124);
    m.ram.set_l(t + 124, velocity.wrapping_add(1024));
    m.ram.set_l(
        t + Y,
        if reverse {
            m.ram.l(t + Y).wrapping_add(velocity)
        } else {
            m.ram.l(t + Y).wrapping_sub(velocity)
        },
    );
    if !tick(m, t + DELAY) {
        sprite(m, p, t, true);
        return;
    }
    let a = m.ram.l(t + STREAM);
    let attr = byte(p, m, a);
    if attr == 255 {
        finish(m, p, t, reverse);
        return;
    }
    m.ram.set_b(t + 45, attr);
    m.ram.set_w(t + 40, m.residue.d[1] as u16);
    m.ram.set_b(t + 47, byte(p, m, a + 1));
    m.ram.set_w(t + 42, u16::from(byte(p, m, a + 2)));
    m.ram.set_b(t + DELAY, byte(p, m, a + 3));
    m.ram.set_l(t + STREAM, a + 4);
    geometry(m, t);
    word(
        m,
        1,
        (m.residue.d[1] as u16).wrapping_add((velocity as u16 & 0xff00) | u16::from(attr)),
    );
    sprite(m, p, t, true);
}
/// Routines 0xb0734..0xb088e and 0xb0ec0..0xb101a: restore movement fields
/// and search three map columns for a blocked triplet (inferred).
fn finish(m: &mut Machine, p: &Program, t: u32, reverse: bool) {
    m.ram
        .set_w(t + 42, if m.ram.w(t + 44) == 2 { 24 } else { 8 });
    for f in [34, 38, 66, 68, 72] {
        if f == 66 {
            word(m, 4, m.ram.w(t + f));
        }
        if f == 68 {
            word(m, 5, m.ram.w(t + f));
        }
        m.ram.set_w(t + f, 0);
    }
    for f in [80, 82] {
        m.ram.set_w(t + f, 1024);
    }
    for f in [100, 101, 102] {
        m.ram.set_b(t + f, 0);
    }
    m.ram.set_b(t + 99, 3);
    let y = m.residue.d[4] as u16;
    let x = m.residue.d[5] as u16;
    let index = (y >> 3).wrapping_add((x.wrapping_neg() & !7).wrapping_shl(2));
    let centre = 0x407012u32.wrapping_add_signed(i32::from(index as i16));
    m.residue.d[5] = 0;
    m.residue.d[7] = 2;
    let mut down = reverse;
    for radius in 0..3u32 {
        let mut counts = [0; 2];
        for (i, address) in [centre - radius, centre + radius].into_iter().enumerate() {
            for delta in [0, 32, -32] {
                let tile = m.ram.b(address.wrapping_add_signed(delta));
                m.residue.d[5] = u32::from(tile);
                if tile != 0 {
                    m.residue.d[5] >>= 3;
                }
                if tile == 0 || p.b(0xb101c + m.residue.d[5]) == 0 {
                    counts[i] += 1;
                }
            }
        }
        m.residue.d[1] = counts[1];
        if counts[usize::from(reverse)] == 3 {
            m.ram.set_w(
                t + Y,
                m.ram
                    .w(t + Y)
                    .wrapping_add(if reverse { (-14i16) as u16 } else { 14 }),
            );
            down = !reverse;
            break;
        }
        if counts[usize::from(!reverse)] == 3 {
            down = reverse;
            break;
        }
        m.residue.d[7] = if radius == 2 { 65535 } else { 1 - radius };
    }
    m.ram.set_w(t + 64, if down { 771 } else { 257 });
    m.ram.set_w(t + 60, if down { 1 } else { 65535 });
    m.ram.set_w(t + 62, 0);
    if m.ram.w(t + 58) as i16 > 384 {
        m.ram.set_w(t + 58, 384);
    }
    if m.ram.w(t + 20) == 44 {
        m.ram.set_w(0x406fa6, m.ram.w(0x406fa6).wrapping_add(4));
    }
    if m.ram.w(t + 20) == 36 {
        m.ram.set_w(0x406fc2, 0);
    }
    m.ram.set_b(t + 54, m.ram.b(t + 54) & 127);
    m.ram.set_l(t + 28, 0x898cc);
    m.ram.set_w(t + 56, 0);
}
