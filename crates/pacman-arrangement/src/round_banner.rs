//! Round banner construction (`0x9e9ca`, `0x9ece4`); field purposes inferred.
use crate::{Native, palette_transition, program::Program, task};
use ncv2_core::system::{Machine, global};

/// Round number and palette group descriptor pointer.
const ROUND: u32 = 0x406ee4;
const GROUPS: u32 = 0x406b62;
/// Task fields: palette group, next glyph Y, stream index, delay, fade ramp.
const GROUP: u32 = 42;
const NEXT_Y: u32 = 120;
const INDEX: u32 = 74;
const DELAY: u32 = 78;
const RAMP: u32 = 79;
pub const HANDLERS: &[Native] = &[
    Native::new(0x9e9ca, init),
    Native {
        inherited: ncv2_core::system::Residue {
            d: [0, 0x80000000, 0, 0, 0, 0, 0, 0],
            ..ncv2_core::system::Residue::NONE
        },
        ..Native::new(0x9ece4, emit)
    },
];

/// Routine `0x2c50`: angle of a signed direction pair.
pub fn angle(program: &Program, y: u16, x: u16) -> u16 {
    let mut quadrant = 0;
    let mut a = y;
    let mut b = x;
    if (a as i16) < 0 {
        quadrant += 2;
        a = a.wrapping_neg();
    }
    if (b as i16) < 0 {
        quadrant += 4;
        b = b.wrapping_neg();
    }
    let value = if a == b {
        8192
    } else {
        if b > a {
            quadrant += 1;
            std::mem::swap(&mut a, &mut b);
        }
        let ratio = (((i32::from(b as i16) as u32) << 8) / u32::from(a)) & 255;
        program.w(0x30ce + ratio * 2)
    };
    let value = match quadrant {
        0 => value,
        1 => 16384u16.wrapping_sub(value),
        2 => 32768u16.wrapping_sub(value),
        3 => value.wrapping_add(16384),
        4 => value.wrapping_neg(),
        5 => value.wrapping_add(49152),
        6 => value.wrapping_add(32768),
        7 => 49152u16.wrapping_sub(value),
        _ => unreachable!(),
    };
    value.wrapping_neg().wrapping_sub(16384)
}

/// Routine `0x2bee`: interpolated sine/cosine, including ASR's extend rounding.
pub fn vector(program: &Program, angle: u16) -> (u16, u16) {
    let component = |phase: u16| {
        let base = phase & 0xff00;
        let a = program.w(0x2ece + u32::from(base >> 7));
        let b = program.w(0x2ece + u32::from(base.wrapping_add(256) >> 7));
        let product = i32::from(b.wrapping_sub(a) as i16) * i32::from(angle & 255);
        a.wrapping_add((product >> 8) as u16)
            .wrapping_add(((product as u32 >> 7) & 1) as u16)
    };
    (component(angle), component(angle.wrapping_add(16384)))
}

/// Shared object construction at `0x9ea68`, `0x9eb36`, `0x9ec08`, `0x9ed56`.
fn glyph(
    machine: &mut Machine,
    program: &Program,
    parent: u32,
    y: u16,
    code: u16,
    moving: bool,
    name: u32,
) -> bool {
    let Some(t) = task::spawn(machine, program, parent, 3, 0x9f03c, name) else {
        return false;
    };
    if !moving {
        let value = if y == 128 {
            machine.residue.d[5]
        } else {
            machine.residue.d[5].rotate_left(16)
        };
        machine.residue.d[5] = (value & 0xffff0000) | u32::from((value as u16).wrapping_add(192));
    }
    let r = &mut machine.ram;
    let (start_y, start_x, target_x, speed) = if moving {
        (248u16, (-40i16) as u16, (-124i16) as u16, 4096)
    } else {
        (8, (-264i16) as u16, (-146i16) as u16, 2432)
    };
    for (field, value) in [
        (66, y),
        (68, target_x),
        (58, speed),
        (46, code),
        (52, 8),
        (40, 8),
        (42, 8),
        (44, 1),
        (50, r.w(parent + GROUP)),
        (32, start_y),
        (36, start_x),
        (54, u16::from(!moving)),
    ] {
        r.set_w(t + field, value);
    }
    if moving && r.w(global(182)) != 0 {
        r.set_w(t + 40, 16);
    }
    let direction = angle(
        program,
        y.wrapping_sub(start_y),
        target_x.wrapping_sub(start_x),
    );
    let (dy, dx) = vector(program, direction);
    r.set_w(t + 122, direction);
    r.set_w(t + 80, dy);
    r.set_w(t + 82, dx);
    machine.residue.d[1] = (machine.residue.d[1] & 0xffff0000) | u32::from(dy);
    true
}

/// Routine `0x9e9ca`: create the round-number glyphs and begin the banner.
pub fn init(machine: &mut Machine, program: &Program, current: u32) {
    machine.residue.d[3] = 96; // MOVEQ at 0x9ea08; refresh may replace its low word.
    let r = &mut machine.ram;
    let group = u16::from(program.b(r.l(GROUPS) + 5));
    r.set_b(0x406b00 + u32::from(group), 128);
    r.set_b(0x406b10 + u32::from(group), 0);
    r.set_w(current + GROUP, group);
    r.set_w(current + 44, group + 2);
    r.set_b(0x406b02 + u32::from(group), 1);
    r.set_b(0x406b12 + u32::from(group), 0);
    for (field, value) in [(INDEX, 0), (56, 128), (NEXT_Y, 80)] {
        r.set_w(current + field, value);
    }
    r.set_b(current + DELAY, 0);
    r.set_b(current + RAMP, 0);
    r.set_l(current + 28, 0x9ece4);
    let round = r.w(ROUND);
    machine.residue.d[1] = 48;
    machine.residue.d[5] = (u32::from(round % 10) << 16) | u32::from(round / 10);
    let hidden = r.w(global(182)) != 0 || round == 23;
    let tens = round / 10;
    let ones = round % 10;
    r.set_w(current + 126, if tens == 0 { 6 } else { 7 });
    if tens == 0 {
        if !glyph(
            machine,
            program,
            current,
            136,
            if hidden { 255 } else { 192 + ones },
            false,
            0x9eb0a,
        ) {
            return;
        }
    } else {
        if !glyph(
            machine,
            program,
            current,
            128,
            if hidden { 255 } else { 192 + tens },
            false,
            0x9ebd6,
        ) {
            return;
        }
        if round == 23 {
            machine.residue.d[5] = ((machine.residue.d[5] & 0xffff0000) | 63).rotate_left(16);
        }
        if !glyph(
            machine,
            program,
            current,
            144,
            if hidden { 255 } else { 192 + ones },
            false,
            0x9ecaa,
        ) {
            return;
        }
    }
    emit(machine, program, current);
}

/// Routine `0x9ece4`: advance fade and emit the next timed banner glyph.
pub fn emit(machine: &mut Machine, program: &Program, current: u32) {
    let ramp = machine.ram.b(current + RAMP).wrapping_add(3);
    machine
        .ram
        .set_b(current + RAMP, if ramp & 128 != 0 { 128 } else { ramp });
    if machine.ram.w(0x406b02) != 0x8080 {
        palette_transition::refresh(machine, program, current);
    }
    let r = &mut machine.ram;
    let old = r.b(current + DELAY);
    let delay = old.wrapping_sub(1);
    r.set_b(current + DELAY, delay);
    // BLE uses the signed subtraction result with overflow accounted for.
    if (old as i8) > 1 {
        return;
    }
    let table = if r.w(global(182)) != 0 {
        0x9eccc
    } else if (r.w(ROUND) as i16) >= 23 {
        0x9ecc0
    } else {
        0x9ecd8
    };
    let offset = u32::from(r.w(current + INDEX));
    let delay = program.b(table + offset);
    r.set_b(current + DELAY, delay);
    if delay & 128 != 0 {
        r.set_l(current + 28, 0x9ee28);
        r.set_w(
            current + 92,
            r.w(current + GROUP).wrapping_mul(48).wrapping_add(21),
        );
        r.set_w(current + 56, 0);
        r.set_l(current + 116, 38401);
        palette_transition::blend(machine, program, current);
        return;
    }
    let code = u16::from(program.b(table + offset + 1));
    let y = r.w(current + NEXT_Y);
    // The original advances this field only after a successful allocation.
    if glyph(machine, program, current, y, code, true, 0x9edea) {
        let r = &mut machine.ram;
        r.set_w(current + NEXT_Y, y.wrapping_add(18));
        r.set_w(current + INDEX, r.w(current + INDEX).wrapping_add(2));
    }
}
