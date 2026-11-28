//! Moving start prompts (inferred), routines 0x95776..0x95a2c.
//! Reads game phase 0x406ee2 and start flags 0x406ef8.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};
/// Fixed point vertical position.
const Y: u32 = 32;
/// Fixed point horizontal position.
const X: u32 = 36;
/// Velocity in units of 1/256 pixel.
const SPEED: u32 = 58;
/// Target vertical coordinate.
const TARGET: u32 = 66;
/// Animation countdown.
const TIMER: u32 = 74;
/// Visibility word.
const VISIBLE: u32 = 52;
/// Parent task pointer.
const PARENT: u32 = 12;
/// Next handler address.
const HANDLER: u32 = 28;
/// Sprite attributes.
const ATTRIBUTES: u32 = 44;
/// Sprite code word.
const CODE: u32 = 46;
/// Sprite colour.
const COLOUR: u32 = 50;
/// Outward acceleration.
const ACCELERATION: u32 = 60;
/// Horizontal exit acceleration.
const EXIT_ACCELERATION: u32 = 62;
/// Initial approach acceleration.
const APPROACH_ACCELERATION: u32 = 76;
/// Start flag bit index.
const START_BIT: u32 = 94;
/// Parent sequence completion word.
const PARENT_DONE: u32 = 98;
/// Code used after selection.
const SELECTED_CODE: u32 = 120;
/// Colour restored between blinks.
const BASE_COLOUR: u32 = 122;
/// Target used after selection.
const SELECTED_TARGET: u32 = 124;

pub const HANDLERS: &[Native] = &[
    Native::new(0x95776, approach),
    Native::new(0x95822, wait),
    Native::new(0x958aa, approach_selected),
    Native::new(0x95914, selected),
    Native::new(0x9599e, scatter),
    Native::new(0x959f2, exit),
];
/// Routine 0x344c: retire a childless prompt through the native system.
fn kill(m: &mut Machine, t: u32) {
    tasks::kill(&mut m.ram, t).expect("prompt has no children");
}
/// Routine 0x95822 and related states: read the start flags.
fn flags(m: &Machine) -> u16 {
    m.ram.w(0x406ef8)
}
/// Routine 0x9582e and related states: test the game phase.
fn phase(m: &Machine) -> bool {
    m.ram.w(0x406ee2) == 8
}
/// Routine 0x95776 and related states: test the parent completion word.
fn parent_done(m: &Machine, t: u32) -> bool {
    m.ram.w(m.ram.l(t + PARENT) + PARENT_DONE) != 0
}
/// Routine 0x9594e and equivalent instruction sequences: retain the high byte of the bit index in the visibility word.
fn visibility(m: &mut Machine, t: u32) {
    visibility_flags(m, t, flags(m));
}
/// Routine 0x957be: approach tests only the three masked start bits.
fn visibility_flags(m: &mut Machine, t: u32, start_flags: u16) {
    let index = m.ram.w(t + START_BIT);
    let v = (index & 0xff00)
        | if u32::from(start_flags) & (1 << (index % 32)) != 0 {
            255
        } else {
            0
        };
    m.ram.set_w(t + VISIBLE, v);
}
/// Routine 0x9586a (also 0x9579a): load the selected sprite and target.
fn prepare(m: &mut Machine, t: u32, start_flags: u16) {
    let r = &mut m.ram;
    let code = r.w(t + SELECTED_CODE);
    if code as i16 >= 64 {
        r.set_w(t + BASE_COLOUR, 1);
        r.set_w(t + COLOUR, 1);
    }
    r.set_w(t + CODE, code);
    r.set_w(t + TARGET, r.w(t + SELECTED_TARGET));
    visibility_flags(m, t, start_flags);
}
/// Routine 0x957c6 (also 0x958c2): move toward the target and clamp on crossing.
fn move_to(m: &mut Machine, t: u32, accel: u16) -> bool {
    let r = &mut m.ram;
    let target = r.w(t + TARGET) as i16;
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(target as u16);
    let before = r.w(t + Y) as i16;
    let delta = u32::from(r.w(t + SPEED)) << 8;
    let pos = if target > before {
        r.l(t + Y).wrapping_add(delta)
    } else {
        r.l(t + Y).wrapping_sub(delta)
    };
    r.set_l(t + Y, pos);
    let after = r.w(t + Y) as i16;
    if if target > before {
        after >= target
    } else {
        after <= target
    } {
        r.set_l(t + Y, (i32::from(target) as u32).rotate_left(16));
        m.residue.d[1] = (i32::from(target) as u32).rotate_left(16);
        true
    } else {
        r.set_w(t + SPEED, r.w(t + SPEED).wrapping_add(accel));
        false
    }
}
/// Routine 0x95776: approach the initial target.
pub fn approach(m: &mut Machine, p: &Program, t: u32) {
    if parent_done(m, t) {
        begin_scatter(m, p, t);
        return;
    }
    if !phase(m) {
        begin_exit(m, p, t);
        return;
    }
    if flags(m) & 7 != 0 {
        prepare(m, t, flags(m) & 7)
    }
    let accel = m.ram.w(t + APPROACH_ACCELERATION);
    if move_to(m, t, accel) {
        if flags(m) & 7 == 0 {
            m.ram.set_l(t + HANDLER, 0x95822);
            wait(m, p, t)
        } else {
            m.ram.set_l(t + HANDLER, 0x95914);
            selected(m, p, t)
        }
    }
}
/// Routine 0x95822: blink until a start flag appears.
pub fn wait(m: &mut Machine, p: &Program, t: u32) {
    if flags(m) & 7 != 0 {
        prepare(m, t, flags(m));
        m.ram.set_w(t + SPEED, 64);
        m.ram.set_l(t + HANDLER, 0x958aa);
        approach_selected(m, p, t);
        return;
    }
    if !phase(m) {
        begin_exit(m, p, t);
        return;
    }
    if parent_done(m, t) {
        begin_scatter(m, p, t);
        return;
    }
    blink(m, t, 17);
}
/// Routine 0x95846 (also 0x9592c): update the colour countdown.
fn blink(m: &mut Machine, t: u32, reset: u16) {
    let r = &mut m.ram;
    let timer = r.w(t + TIMER).wrapping_sub(1);
    r.set_w(t + TIMER, timer);
    if timer == 0 {
        r.set_w(t + COLOUR, 3);
        r.set_w(t + TIMER, reset)
    } else if timer & 16 == 0 {
        r.set_w(t + COLOUR, r.w(t + BASE_COLOUR));
    }
}
/// Routine 0x958aa: approach the selected target.
pub fn approach_selected(m: &mut Machine, p: &Program, t: u32) {
    if !phase(m) {
        begin_scatter(m, p, t);
        return;
    }
    if move_to(m, t, 16) {
        m.ram.set_l(t + HANDLER, 0x95914);
        selected(m, p, t)
    } else {
        visibility(m, t)
    }
}
/// Routine 0x95914: blink and track start flags.
pub fn selected(m: &mut Machine, p: &Program, t: u32) {
    if parent_done(m, t) {
        begin_scatter(m, p, t);
        return;
    }
    if !phase(m) {
        begin_exit(m, p, t);
        return;
    }
    blink(m, t, 15);
    visibility(m, t);
}
/// Routine 0x95962: select an outward acceleration.
fn begin_scatter(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_w(t + SPEED, 0);
    r.set_w(
        t + ACCELERATION,
        if r.w(t + Y) as i16 > 128 {
            32
        } else {
            (-32i16) as u16
        },
    );
    r.set_l(t + HANDLER, 0x9599e);
    if r.w(t + VISIBLE) == 0 {
        r.set_w(t + CODE, 255);
        r.set_w(t + ATTRIBUTES, 1)
    }
    r.set_w(t + VISIBLE, 65535);
    scatter(m, p, t);
}
/// Routine 0x9599e: accelerate outward and retire offscreen.
pub fn scatter(m: &mut Machine, _: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_w(t + VISIBLE, !r.w(t + VISIBLE));
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(r.w(t + ACCELERATION));
    let speed = r.w(t + SPEED).wrapping_add(r.w(t + ACCELERATION));
    r.set_w(t + SPEED, speed);
    r.set_l(
        t + Y,
        r.l(t + Y)
            .wrapping_add((i32::from(speed as i16) as u32) << 8)
            & 0xffffff,
    );
    if r.w(t + Y) as i16 <= 16 {
        kill(m, t)
    }
}
/// Routine 0x959ce: derive horizontal acceleration from vertical position.
fn begin_exit(m: &mut Machine, p: &Program, t: u32) {
    let mut pos = m.ram.w(t + Y);
    if pos as i16 > 128 {
        pos ^= 255
    }
    m.ram
        .set_w(t + EXIT_ACCELERATION, (pos >> 3).wrapping_mul(3));
    m.ram.set_w(t + SPEED, 64);
    m.ram.set_l(t + HANDLER, 0x959f2);
    exit(m, p, t);
}
/// Routine 0x959f2: accelerate left and retire offscreen. The signed
/// comparison against 32767 never clamps an overflowing speed.
pub fn exit(m: &mut Machine, _: &Program, t: u32) {
    let r = &mut m.ram;
    let speed = r.w(t + SPEED).wrapping_add(r.w(t + EXIT_ACCELERATION));
    r.set_w(t + SPEED, speed);
    r.set_l(
        t + X,
        r.l(t + X)
            .wrapping_sub((i32::from(speed as i16) as u32) << 8),
    );
    visibility(m, t);
    if m.ram.w(t + X) as i16 <= -296 {
        kill(m, t)
    }
}
