//! Shared fixed-point direction services, routines 0x2bee and 0x2c50.
//! Trigonometric tables remain in the caller's runtime program image.
fn word(program: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([program[at], program[at + 1]])
}
/// Routine 0x2c50: quantize a signed vector into the original word angle.
pub fn angle(program: &[u8], y: u16, x: u16) -> u16 {
    let mut octant = 0usize;
    let mut y = if (y as i16) < 0 {
        octant += 2;
        y.wrapping_neg()
    } else {
        y
    };
    let mut x = if (x as i16) < 0 {
        octant += 4;
        x.wrapping_neg()
    } else {
        x
    };
    let lookup = if x == y {
        8192
    } else {
        if x > y {
            octant += 1;
            std::mem::swap(&mut x, &mut y);
        }
        let ratio = ((u32::from(x) << 8) / u32::from(y)) as u16 & 255;
        word(program, 0x30ce + usize::from(ratio) * 2)
    };
    let direction = match octant {
        0 => lookup,
        1 => 16384u16.wrapping_sub(lookup),
        2 => 32768u16.wrapping_sub(lookup),
        3 => lookup.wrapping_add(16384),
        4 => lookup.wrapping_neg(),
        5 => lookup.wrapping_add(49152),
        6 => lookup.wrapping_add(32768),
        7 => 49152u16.wrapping_sub(lookup),
        _ => unreachable!(),
    };
    direction.wrapping_neg().wrapping_sub(16384)
}
/// Routine 0x2bee: linearly interpolate the two signed direction components.
/// ASR followed by ADDX rounds using the final shifted-out bit.
pub fn direction(program: &[u8], angle: u16) -> (u16, u16) {
    let component = |phase: u16| {
        let base = phase & 0xff00;
        let next = base.wrapping_add(256);
        let first = word(program, 0x2ece + usize::from(base >> 7));
        let second = word(program, 0x2ece + usize::from(next >> 7));
        let product = i32::from(second.wrapping_sub(first) as i16) * i32::from(angle & 255);
        first.wrapping_add(((product + 128) >> 8) as u16)
    };
    (component(angle), component(angle.wrapping_add(16384)))
}

/// Routine 0x2d42: derive affine coefficients from the system angle/scale.
pub fn transform(machine: &mut super::Machine, program: &[u8]) {
    use super::global;
    let (sin, cos) = direction(program, machine.ram.w(global(180)));
    let scale = machine.ram.w(global(178));
    let divisor = i32::from(if scale == 0 { 1 } else { scale } as i16);
    let quotient = |component: u16, shift: u32| {
        let dividend = i32::from(component as i16) << shift;
        let quotient = dividend / divisor;
        // DIVS leaves its destination unchanged when the quotient overflows.
        if i16::try_from(quotient).is_ok() {
            quotient
        } else {
            dividend as i16 as i32
        }
    };
    let a = quotient(sin, 3) as u16;
    let b = quotient(cos, 3) as u16;
    for (offset, value) in [(170, a), (172, a.wrapping_neg()), (166, b), (168, b)] {
        machine.ram.set_w(global(offset), value);
    }
    let y = machine.ram.w(global(174));
    let x = machine.ram.w(global(176));
    let product = |component, coordinate: u16| {
        quotient(component, 6)
            .wrapping_mul(i32::from(coordinate as i16))
            .wrapping_mul(4)
    };
    let first = product(cos, y).wrapping_add(product(sin, x));
    let second = product(cos, x).wrapping_sub(product(sin, y));
    for (offset, coordinate, value) in [(158, y, first), (162, x, second)] {
        let base = ((u32::from(coordinate) << 16) as i32) >> 2;
        machine
            .ram
            .set_l(global(offset), (base.wrapping_sub(value) >> 9) as u32);
    }
}
