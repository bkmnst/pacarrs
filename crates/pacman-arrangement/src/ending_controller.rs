//! Ending fade/controller states (inferred), 0x97bae, 0x97bd0, 0x97ce0.
//! Helpers 0xb3098 and 0xb5b0a launch the ending and credits respectively.
use crate::{Native, palette, program::Program};
use ncv2_core::system::{Machine, global, tasks};
/// Countdown uses the controller's object geometry word.
const TIMER: u32 = 40;
/// Saved continuation and linked player object.
const SAVED: u32 = 32;
const PLAYER: u32 = 42;
const PHASE: u32 = 0x406ee2;
pub const HANDLERS: &[Native] = &[
    Native::new(0x97bae, wait),
    Native::new(0x97bd0, fade),
    Native::new(0x97ce0, credits),
    Native::new(0x9875c, two_players),
];
/// Routine 0x97bae: resume after a delay and start a 200-frame fade.
pub fn wait(m: &mut Machine, p: &Program, t: u32) {
    let next = m.ram.w(t + TIMER).wrapping_sub(1);
    m.ram.set_w(t + TIMER, next);
    if next != 0 {
        return;
    }
    m.ram.set_w(global(194), 7);
    m.ram.set_w(t + TIMER, 200);
    m.ram.set_l(t + 28, 0x97bd0);
    fade(m, p, t);
}
/// Routine 0x97bd0: fade palettes, accept skip input, and select the next scene.
pub fn fade(m: &mut Machine, p: &Program, t: u32) {
    m.residue.d[1] = 0;
    let time = m.ram.w(t + TIMER);
    if (time as i16) < 200 {
        let level = time.wrapping_sub(72);
        let level = if (level as i16) < 0 { 0 } else { level };
        for at in 0x406b04..0x406b10 {
            m.ram.set_b(at, level as u8);
        }
        palette::transform(&mut m.ram, level as u8, 13, 0x406b66, 0x406800, false);
        palette::transform(&mut m.ram, level as u8, 1, 0x406c1d, 0x4068b7, false);
        m.ram.set_b(0x406b00, 255);
        m.ram.set_b(0x406b03, 255);
        m.residue.d[1] = u32::from(level);
        m.residue.d[7] = 65535;
    }
    if m.ram.w(t + TIMER) as i16 <= 140 {
        let mut input = 0;
        if m.ram.w(0x406e7a) != 0 {
            input = m.ram.b(global(37));
        }
        if m.ram.w(0x406e7e) != 0 {
            input |= m.ram.b(global(39));
        }
        if input & 0xb0 != 0 {
            m.ram.set_w(0x406f30, 1);
            m.ram.set_w(t + TIMER, 0);
        }
    }
    let old = m.ram.w(t + TIMER);
    m.ram.set_w(t + TIMER, old.wrapping_sub(1));
    if old as i16 > 1 {
        return;
    }
    m.residue.d[1] = 0;
    for at in 0x406b04..0x406b10 {
        m.ram.set_b(at, 0);
    }
    tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    if m.ram.b(0x406eec) != 0 && m.ram.b(0x406eed) != 0 {
        m.ram.set_l(t + 28, 0x9875c);
        two_players(m, p, t);
        return;
    }
    after_results(m, p, t);
}
/// Routine 0x97c96: continue after the optional two-player comparison scene.
pub(crate) fn after_results(m: &mut Machine, p: &Program, t: u32) {
    let player = m.ram.l(t + PLAYER);
    if player != 0 {
        m.ram.set_l(player + 28, 0x983da);
    }
    m.ram.set_w(PHASE, 65535);
    m.ram.set_w(global(194), 0);
    if (m.ram.w(0x406ee4) as i16) < 23 {
        m.ram.set_l(t + 28, 0x86ea0);
        return;
    }
    m.ram.set_w(global(212), 0);
    launch_ending(m, p, t);
    m.ram.set_l(t + 28, 0x97ce0);
    m.ram.set_w(0x408078, 0);
    credits(m, p, t);
}
/// Routine 0x9875c reached by 0x97bd0: prepare the two-player scene.
pub fn two_players(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(0x406f32) == 0 {
        return;
    }
    m.ram.set_b(0x406b02, 0);
    for at in 0x409000..0x409027 {
        m.ram.set_b(at, 0);
    }
    m.ram.set_w(global(72), m.ram.w(global(72)) | 1);
    let descriptor = m.ram.l(0x406b62);
    for i in 0..8 {
        let at = descriptor + i;
        let group = if at < 0x100000 { p.b(at) } else { m.ram.b(at) };
        m.ram.set_b(0x406b00 + u32::from(group), 0);
    }
    m.residue.d[7] = 65535;
    m.ram.set_w(PHASE, 16);
    m.ram.set_w(global(194), 0);
    tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    m.ram.set_l(t + SAVED, m.ram.l(t + 28));
    m.ram.set_l(t + 28, 0x987d2);
    m.ram.set_w(t + TIMER, 2);
}
/// Routine 0xb3098: create the ending root and retire the game root's children.
fn launch_ending(m: &mut Machine, p: &Program, t: u32) {
    if let Some(c) = tasks::spawn(&mut m.ram, t, 2) {
        m.ram.set_l(c + 28, 0xb30fa);
        m.ram.set_l(c + 20, p.l(0xb30c0));
        m.ram.set_l(c + 24, p.l(0xb30c4));
    }
    m.ram.set_w(PHASE, 20);
    let root = m.ram.l(0x406e6c);
    tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), root).unwrap();
    m.ram.set_w(0x406ee4, 24);
    m.ram.set_l(0x406e78, 0);
    m.ram.set_l(0x406e7c, 0);
}
/// Routine 0x97ce0: wait for the ending signal, then launch the credits tail.
pub fn credits(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(0x408078) != 22883 {
        return;
    }
    m.ram.set_l(m.ram.l(0x406e70) + 28, 0x9871c);
    let second = m.ram.l(0x406e74);
    m.ram.set_l(second + 28, 0x98738);
    credits_tail(m, p, t, second);
}
/// Routine 0xb5b0a: credits continuation, preserving the incoming player pointer.
fn credits_tail(m: &mut Machine, p: &Program, t: u32, player: u32) {
    m.ram.set_w(PHASE, 20);
    crate::ghost_sprite::sound(m, p, 407, 0);
    m.ram.set_l(t + 70, 0);
    m.ram.set_w(global(156), 0);
    m.ram.set_l(global(20), 746386);
    m.ram.set_w(global(62), 256);
    m.ram.set_w(global(60), 0);
    m.ram.set_w(global(132), 0);
    m.ram.set_l(t + 62, player);
    m.ram.set_w(global(44), 0);
    m.ram.set_l(t + SAVED, m.ram.l(t + 28));
    m.ram.set_l(t + 28, 0xb5b74);
    m.ram.set_w(t + TIMER, 1);
}
