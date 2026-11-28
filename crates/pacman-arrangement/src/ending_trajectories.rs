//! Ending ghost trajectories (inferred), 0x8f864..0x8ffde.
//! Each task keeps a horizontal anchor at +124 and acceleration at +120.
//! Shared sprite tails 0x90060/0x900a0 are helpers; no 0x9xxxx handler is registered.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, global, tasks};
/// Sprite coordinates and horizontal anchor.
const Y: u32 = 32;
const X: u32 = 36;
const ANCHOR: u32 = 124;
/// Horizontal acceleration accumulator.
const VELOCITY: u32 = 120;
/// Sprite direction word and handler pointer.
const DIRECTION: u32 = 64;
const HANDLER: u32 = 28;
/// Sprite horizontal offset and attribute word.
const OFFSET_X: u32 = 42;
const ATTRIBUTES: u32 = 44;
/// Bobbing phase byte and sprite animation bytes.
const BOB: u32 = 79;
const DELAY: u32 = 90;
const FRAME: u32 = 91;
const CODE: u32 = 47;

/// Routine 0x90060: bob a sprite and add the shared scroll displacement.
fn bob(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let phase = r.b(t + BOB).wrapping_add(1);
    r.set_b(t + BOB, phase);
    let index = u32::from(phase & 30);
    m.residue.d[5] = index;
    r.set_w(
        t + OFFSET_X,
        p.w(0x90040 + index)
            .wrapping_add(if r.w(t + ATTRIBUTES) == 2 { 16 } else { 0 }),
    );
    r.set_w(
        t + X,
        r.w(t + X).wrapping_add(r.w(global(64)).wrapping_sub(16)),
    );
}

/// Routine 0x900a0: advance the direction-indexed animation every four ticks.
fn animate(m: &mut Machine, p: &Program, t: u32) {
    bob(m, p, t);
    let r = &mut m.ram;
    let delay = r.b(t + DELAY);
    r.set_b(t + DELAY, delay.wrapping_sub(1));
    if delay as i8 <= 1 {
        r.set_b(t + DELAY, 4);
        let frame = r.b(t + FRAME).wrapping_add(1) & 3;
        r.set_b(t + FRAME, frame);
        let direction = u32::from(r.b(t + DIRECTION)) * 4;
        m.residue.d[1] = direction;
        r.set_b(t + CODE, p.b(0x90090 + direction + u32::from(frame)));
    }
}

/// Routine 0x8fb9e (also 0x8fe5e): remove a completed trajectory and its children.
fn remove(m: &mut Machine, p: &Program, t: u32) {
    tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    tasks::kill(&mut m.ram, t).unwrap();
}

/// Repeated fixed-point motion at 0x8fac4 and subsequent vertical legs.
fn vertical(m: &mut Machine, t: u32, step: i32, drift: u32, boundary: i16) -> bool {
    let r = &mut m.ram;
    r.set_l(t + Y, r.l(t + Y).wrapping_add_signed(step));
    r.set_l(t + ANCHOR, r.l(t + ANCHOR).wrapping_add(drift));
    r.set_l(t + X, r.l(t + ANCHOR));
    let y = r.w(t + Y) as i16;
    if step > 0 {
        y >= boundary
    } else {
        y <= boundary
    }
}

/// Repeated acceleration at 0x8fb22 and subsequent horizontal legs.
fn horizontal(m: &mut Machine, t: u32, boundary: i16) -> bool {
    let r = &mut m.ram;
    r.set_l(t + ANCHOR, r.l(t + ANCHOR).wrapping_add(r.l(t + VELOCITY)));
    r.set_l(t + X, r.l(t + ANCHOR));
    r.set_l(t + VELOCITY, r.l(t + VELOCITY).wrapping_add(256));
    r.w(t + ANCHOR) as i16 >= boundary
}

/// Routine 0x8fac4: advance the ending trajectory (inferred).
pub fn stage_8fac4(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, 98304, 0, 72) {
        m.ram.set_l(t + HANDLER, 0x8fae8);
    }
    animate(m, p, t);
}

/// Routine 0x8fae8: advance the ending trajectory (inferred).
pub fn stage_8fae8(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, 81920, 73728, 88) {
        m.ram.set_l(t + HANDLER, 0x8fb22);
        m.ram.set_l(t + VELOCITY, 98304);
        m.ram.set_w(t + DIRECTION, 0);
    }
    animate(m, p, t);
}

/// Routine 0x8fbb8: advance the ending trajectory (inferred).
pub fn stage_8fbb8(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, 98304, 0, 48) {
        m.ram.set_l(t + HANDLER, 0x8fbdc);
    }
    animate(m, p, t);
}

/// Routine 0x8fbdc: advance the ending trajectory (inferred).
pub fn stage_8fbdc(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, 81920, 73728, 64) {
        m.ram.set_l(t + HANDLER, 0x8fc16);
        m.ram.set_l(t + VELOCITY, 98304);
        m.ram.set_w(t + DIRECTION, 0);
    }
    animate(m, p, t);
}

/// Routine 0x8fc8a: advance the ending trajectory (inferred).
pub fn stage_8fc8a(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, 98304, 0, 88) {
        m.ram.set_l(t + HANDLER, 0x8fb56);
    }
    animate(m, p, t);
}

/// Routine 0x8fcbc: advance the ending trajectory (inferred).
pub fn stage_8fcbc(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, 98304, 0, 40) {
        m.ram.set_l(t + HANDLER, 0x8fcee);
        m.ram.set_l(t + VELOCITY, 98304);
        m.ram.set_w(t + DIRECTION, 0);
    }
    animate(m, p, t);
}

/// Routine 0x8fd1e: advance the ending trajectory (inferred).
pub fn stage_8fd1e(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, 81920, 73728, 56) {
        m.ram.set_l(t + HANDLER, 0x8fd52);
        m.ram.set_l(t + VELOCITY, 98304);
    }
    animate(m, p, t);
}

/// Routine 0x8fd52: advance the ending trajectory (inferred).
pub fn stage_8fd52(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, 98304, 0, 64) {
        m.ram.set_l(t + HANDLER, 0x8fc8a);
    }
    animate(m, p, t);
}

/// Routine 0x8fd84: advance the ending trajectory (inferred).
pub fn stage_8fd84(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, -98304, 0, 176) {
        m.ram.set_l(t + HANDLER, 0x8fda8);
    }
    animate(m, p, t);
}

/// Routine 0x8fda8: advance the ending trajectory (inferred).
pub fn stage_8fda8(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, -81920, 73728, 160) {
        m.ram.set_l(t + HANDLER, 0x8fde2);
        m.ram.set_l(t + VELOCITY, 98304);
        m.ram.set_w(t + DIRECTION, 0);
    }
    animate(m, p, t);
}

/// Routine 0x8fe78: advance the ending trajectory (inferred).
pub fn stage_8fe78(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, -98304, 0, 200) {
        m.ram.set_l(t + HANDLER, 0x8fe9c);
    }
    animate(m, p, t);
}

/// Routine 0x8fe9c: advance the ending trajectory (inferred).
pub fn stage_8fe9c(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, -81920, 73728, 184) {
        m.ram.set_l(t + HANDLER, 0x8fed6);
        m.ram.set_l(t + VELOCITY, 98304);
        m.ram.set_w(t + DIRECTION, 0);
    }
    animate(m, p, t);
}

/// Routine 0x8ff4a: advance the ending trajectory (inferred).
pub fn stage_8ff4a(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, -98304, 0, 160) {
        m.ram.set_l(t + HANDLER, 0x8fe16);
    }
    animate(m, p, t);
}

/// Routine 0x8ff7c: advance the ending trajectory (inferred).
pub fn stage_8ff7c(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, -98304, 0, 208) {
        m.ram.set_l(t + HANDLER, 0x8ffae);
        m.ram.set_l(t + VELOCITY, 98304);
        m.ram.set_w(t + DIRECTION, 0);
    }
    animate(m, p, t);
}

/// Routine 0x8ffde: advance the ending trajectory (inferred).
pub fn stage_8ffde(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, -81920, 73728, 192) {
        m.ram.set_l(t + HANDLER, 0x90012);
        m.ram.set_l(t + VELOCITY, 98304);
    }
    animate(m, p, t);
}

/// Routine 0x8fb22: advance the ending trajectory (inferred).
pub fn stage_8fb22(m: &mut Machine, p: &Program, t: u32) {
    if horizontal(m, t, -12) {
        m.ram.set_w(t + DIRECTION, 771);
        m.ram.set_l(t + HANDLER, 0x8fb56);
    }
    animate(m, p, t);
}

/// Routine 0x8fde2: advance the ending trajectory (inferred).
pub fn stage_8fde2(m: &mut Machine, p: &Program, t: u32) {
    if horizontal(m, t, -12) {
        m.ram.set_w(t + DIRECTION, 257);
        m.ram.set_l(t + HANDLER, 0x8fe16);
    }
    animate(m, p, t);
}

/// Routine 0x8fb56: advance the ending trajectory (inferred).
pub fn stage_8fb56(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, 81920, 73728, 104) {
        m.ram.set_l(t + HANDLER, 0x8fb86);
        m.ram.set_l(t + VELOCITY, 98304);
        stage_8fb86(m, p, t);
    } else {
        animate(m, p, t);
    }
}

/// Routine 0x8fe16: advance the ending trajectory (inferred).
pub fn stage_8fe16(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, -81920, 73728, 128) {
        m.ram.set_l(t + HANDLER, 0x8fe46);
        m.ram.set_l(t + VELOCITY, 98304);
        stage_8fe46(m, p, t);
    } else {
        animate(m, p, t);
    }
}

/// Routine 0x8fb86: advance the ending trajectory (inferred).
pub fn stage_8fb86(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, 98304, 0, 120) {
        remove(m, p, t);
    } else {
        animate(m, p, t);
    }
}

/// Routine 0x8fe46: advance the ending trajectory (inferred).
pub fn stage_8fe46(m: &mut Machine, p: &Program, t: u32) {
    if vertical(m, t, -98304, 0, 125) {
        remove(m, p, t);
    } else {
        animate(m, p, t);
    }
}

/// Routine 0x8fc16: advance the ending trajectory (inferred).
pub fn stage_8fc16(m: &mut Machine, p: &Program, t: u32) {
    if horizontal(m, t, -12) {
        if m.ram.w(global(1202)) & 12 != 0 {
            m.ram.set_w(t + DIRECTION, 771);
            m.ram.set_l(t + HANDLER, 0x8fc8a);
        } else {
            m.ram.set_l(t + HANDLER, 0x8fc5c);
            stage_8fc5c(m, p, t);
            return;
        }
    }
    animate(m, p, t);
}

/// Routine 0x8fed6: advance the ending trajectory (inferred).
pub fn stage_8fed6(m: &mut Machine, p: &Program, t: u32) {
    if horizontal(m, t, -12) {
        if m.ram.w(global(1202)) & 12 != 0 {
            m.ram.set_w(t + DIRECTION, 257);
            m.ram.set_l(t + HANDLER, 0x8ff4a);
        } else {
            m.ram.set_l(t + HANDLER, 0x8ff1c);
            stage_8ff1c(m, p, t);
            return;
        }
    }
    animate(m, p, t);
}

/// Routine 0x8fc5c: advance the ending trajectory (inferred).
pub fn stage_8fc5c(m: &mut Machine, p: &Program, t: u32) {
    if horizontal(m, t, 16) {
        remove(m, p, t);
    } else {
        animate(m, p, t);
    }
}

/// Routine 0x8ff1c: advance the ending trajectory (inferred).
pub fn stage_8ff1c(m: &mut Machine, p: &Program, t: u32) {
    if horizontal(m, t, 16) {
        remove(m, p, t);
    } else {
        animate(m, p, t);
    }
}

/// Routine 0x8fcee: advance the ending trajectory (inferred).
pub fn stage_8fcee(m: &mut Machine, p: &Program, t: u32) {
    if horizontal(m, t, -24) {
        m.ram.set_l(t + HANDLER, 0x8fd1e);
        m.ram.set_w(t + DIRECTION, 771);
        stage_8fd1e(m, p, t);
    } else {
        animate(m, p, t);
    }
}

/// Routine 0x8ffae: advance the ending trajectory (inferred).
pub fn stage_8ffae(m: &mut Machine, p: &Program, t: u32) {
    if horizontal(m, t, -24) {
        m.ram.set_l(t + HANDLER, 0x8ffde);
        m.ram.set_w(t + DIRECTION, 257);
        stage_8ffde(m, p, t);
    } else {
        animate(m, p, t);
    }
}

pub const HANDLERS: &[Native] = &[
    Native::new(0x8f864, follow_parent),
    Native::new(0x8f894, side_open),
    Native::new(0x8f8e0, side_wait),
    Native::new(0x8f908, side_close),
    Native::new(0x8f95a, exit_begin),
    Native::new(0x8f968, exit_move),
    Native::new(0x8fac4, stage_8fac4),
    Native::new(0x8fae8, stage_8fae8),
    Native::new(0x8fb22, stage_8fb22),
    Native::new(0x8fb56, stage_8fb56),
    Native::new(0x8fb86, stage_8fb86),
    Native::new(0x8fbb8, stage_8fbb8),
    Native::new(0x8fbdc, stage_8fbdc),
    Native::new(0x8fc16, stage_8fc16),
    Native::new(0x8fc5c, stage_8fc5c),
    Native::new(0x8fc8a, stage_8fc8a),
    Native::new(0x8fcbc, stage_8fcbc),
    Native::new(0x8fcee, stage_8fcee),
    Native::new(0x8fd1e, stage_8fd1e),
    Native::new(0x8fd52, stage_8fd52),
    Native::new(0x8fd84, stage_8fd84),
    Native::new(0x8fda8, stage_8fda8),
    Native::new(0x8fde2, stage_8fde2),
    Native::new(0x8fe16, stage_8fe16),
    Native::new(0x8fe46, stage_8fe46),
    Native::new(0x8fe78, stage_8fe78),
    Native::new(0x8fe9c, stage_8fe9c),
    Native::new(0x8fed6, stage_8fed6),
    Native::new(0x8ff1c, stage_8ff1c),
    Native::new(0x8ff4a, stage_8ff4a),
    Native::new(0x8ff7c, stage_8ff7c),
    Native::new(0x8ffae, stage_8ffae),
    Native::new(0x8ffde, stage_8ffde),
];

/// Routine 0x8f864: follow the parent and alternate the low sprite byte.
pub fn follow_parent(m: &mut Machine, _p: &Program, t: u32) {
    let r = &mut m.ram;
    let parent = r.l(t + 12);
    r.set_w(t + Y, r.w(parent + Y));
    r.set_w(t + X, r.w(parent + X));
    let timer = r.w(t + 74);
    r.set_w(t + 74, timer.wrapping_sub(1));
    if timer as i16 <= 1 {
        r.set_w(t + 74, 16);
        let code = r.w(t + VELOCITY);
        let byte = (code as u8).wrapping_add(r.b(t + 78));
        r.set_w(t + 46, (code & 0xff00) | u16::from(byte));
        r.set_b(t + 78, r.b(t + 78) ^ 1);
    }
}

/// Routine 0x8f894: move a side effect toward its opening offset (inferred).
pub fn side_open(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let step = (i32::from(r.w(t + 58) as i16) as u32) << 8;
    r.set_l(t + VELOCITY, r.l(t + VELOCITY).wrapping_add(step));
    r.set_w(t + OFFSET_X, r.w(t + VELOCITY));
    if (r.w(t + 68) as i16) < r.w(t + OFFSET_X) as i16 {
        return;
    }
    r.set_l(t + HANDLER, 0x8f8e0);
    if r.w(t + OFFSET_X) as i16 == -56 {
        crate::ghost_sprite::sound(m, p, 340, 1);
    }
    side_wait(m, p, t);
}

/// Routine 0x8f8e0: wait until the grandparent has at most two children.
pub fn side_wait(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let grandparent = r.l(r.l(t + 12) + 12);
    if r.w(grandparent + 16) as i16 > 2 {
        return;
    }
    r.set_l(t + HANDLER, 0x8f908);
    if r.w(t + OFFSET_X) as i16 != -56 {
        r.set_w(t + 76, 28);
    }
    side_close(m, p, t);
}

/// Routine 0x8f908: wait, retract the side effect, and remove it (inferred).
pub fn side_close(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let timer = r.w(t + 76);
    r.set_w(t + 76, timer.wrapping_sub(1));
    if timer as i16 > 1 {
        return;
    }
    let step = (i32::from(r.w(t + 58) as i16) as u32) << 8;
    r.set_l(t + VELOCITY, r.l(t + VELOCITY).wrapping_sub(step));
    r.set_w(t + OFFSET_X, r.w(t + VELOCITY));
    if r.w(t + 124) as i16 > r.w(t + OFFSET_X) as i16 {
        return;
    }
    r.set_l(t + HANDLER, 0x8f8e0);
    crate::ghost_sprite::sound(m, p, 340, 1);
    tasks::kill(&mut m.ram, t).unwrap();
}

/// Routine 0x8f95a: create the entry effect, then begin the exit trajectory.
pub fn exit_begin(m: &mut Machine, p: &Program, t: u32) {
    crate::player_turn::effect(m, p, t);
    m.ram.set_l(t + HANDLER, 0x8f968);
    exit_move(m, p, t);
}

/// Routine 0x8f968: advance toward X=-47, then sound and remove the family.
pub fn exit_move(m: &mut Machine, p: &Program, t: u32) {
    if (m.ram.w(t + X) as i16) < -47 {
        let step = (i32::from(m.ram.w(t + 58) as i16) as u32) << 8;
        m.ram.set_l(t + X, m.ram.l(t + X).wrapping_add(step));
        crate::ghost_sprite::display(m, p, t);
    } else {
        crate::ghost_sprite::sound(m, p, 356, 1);
        remove(m, p, t);
    }
}
