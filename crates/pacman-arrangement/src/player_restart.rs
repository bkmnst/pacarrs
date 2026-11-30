//! Player restart score/banner state (inferred), 0x943d2, 0x9450c, 0x946fc and 0x94854.
use crate::{Native, player_start, program::Program, vdp};
use ncv2_core::system::{Machine, global};
/// Player byte, start count, life count and pending restart word.
const PLAYER: u32 = 46;
const STARTS: u32 = 76;
const LIVES: u32 = 78;
const RESTART: u32 = 98;
pub const HANDLERS: &[Native] = &[
    Native::new(0x943d2, begin),
    Native::new(0x9450c, restart),
    Native::new(0x946fc, other_player_continue),
    Native::new(0x94854, wait_other_player),
];
/// Routine 0x943d2: reset score accounting and draw both banner rows.
pub fn begin(m: &mut Machine, p: &Program, t: u32) {
    reset_score(m, p, t);
    banner(m, p, t, 0x94438, 0x94476, 0x944b6, 0x944f4);
    m.ram.set_w(t + RESTART, 1);
    m.ram.set_l(t + 28, 0x9450c);
    restart(m, p, t);
}
/// Routines 0x943d2/0x94552: reset counters and the extra-life threshold cursor.
fn reset_score(m: &mut Machine, p: &Program, t: u32) {
    for at in [50, 54] {
        m.ram.set_l(t + at, 0);
    }
    for at in [80, 82, 84, 86] {
        m.ram.set_w(t + at, 0);
    }
    let table = m.ram.l(0x406ede);
    m.ram.set_l(
        t + 64,
        if table < 0x100000 {
            p.l(table)
        } else {
            m.ram.l(table)
        },
    );
    m.ram.set_l(t + 68, table + 4);
}
/// Routine 0x9450c: restore palette and wait for child cleanup before restarting.
pub fn restart(m: &mut Machine, p: &Program, t: u32) {
    for i in 0..16 {
        m.ram.set_b(0x406b00 + i, m.ram.b(0x406b10 + i));
    }
    if m.ram.w(t + 16) as i16 > 1 {
        return;
    }
    for i in 0..768 {
        m.ram.set_b(0x406800 + i, m.ram.b(0x406b66 + i));
    }
    m.residue.d[7] = (m.residue.d[7] & 0xffff0000) | 65535;
    m.ram.set_w(t + STARTS, m.ram.w(t + STARTS).wrapping_add(1));
    m.ram.set_w(t + LIVES, m.ram.w(0x406ee8));
    reset_score(m, p, t);
    m.ram.set_w(t + 94, 0);
    m.ram.set_w(t + RESTART, 0);
    let player = u16::from(m.ram.b(t + PLAYER));
    player_start::statistics(m, p, false, player);
    let second = player != 0;
    m.ram.set_w(global(if second { 216 } else { 214 }), 1);
    m.ram.set_w(global(if second { 220 } else { 218 }), 0);
    m.ram.set_b(0x406eec + u32::from(second), 1);
    m.ram.set_w(0x406ee2, 0);
    crate::ghost_sprite::sound(m, p, m.ram.w(0x406ef2), 0);
    banner(m, p, t, 0x94630, 0x9466e, 0x946b0, 0x946ee);
    player_start::spawn_player(m, p, t);
}
/// Routines 0x94404..0x946f8: print two vertical text strings for one player.
fn banner(
    m: &mut Machine,
    p: &Program,
    t: u32,
    first: u32,
    second: u32,
    other_first: u32,
    other_second: u32,
) {
    let other = m.ram.b(t + PLAYER) != 0;
    for (row, source) in [
        (2, if other { other_first } else { first }),
        (3, if other { other_second } else { second }),
    ] {
        vdp::set(m, 1, row);
        vdp::set(m, 0, if other { 9 } else { 29 });
        vdp::text_up(m, p, source);
    }
}

/// Routine 0x946fc: finish the old controller when the other player continues.
pub fn other_player_continue(m: &mut Machine, p: &Program, t: u32) {
    reset_score(m, p, t);
    let object = m.ram.l(t + 72);
    if object != 0 {
        m.ram.set_l(object + 28, 0x93cbe);
    }
    let second = m.ram.b(t + PLAYER) != 0;
    for (row, source) in [
        (2, if second { 0x947f8 } else { 0x94772 }),
        (3, if second { 0x94836 } else { 0x947b0 }),
    ] {
        vdp::set(m, 1, row);
        vdp::set(m, 0, if second { 29 } else { 9 });
        vdp::text_up(m, p, source);
    }
    m.ram.set_b(0x406eec + u32::from(second), 0);
    m.ram.set_w(t + RESTART, 1);
    m.ram.set_l(t + 28, 0x94854);
    wait_other_player(m, p, t);
}

/// Routine 0x94854: wait for all children, restore colour and retire the controller.
pub fn wait_other_player(m: &mut Machine, p: &Program, t: u32) {
    for i in 0..16 {
        m.ram.set_b(0x406b00 + i, m.ram.b(0x406b10 + i));
    }
    if m.ram.w(t + 16) != 0 {
        return;
    }
    for i in 0..768 {
        m.ram.set_b(0x406800 + i, m.ram.b(0x406b66 + i));
    }
    m.residue.d[7] = (m.residue.d[7] & 0xffff0000) | 65535;
    m.ram.set_w(t + LIVES, 0);
    reset_score(m, p, t);
    m.ram.set_w(t + 94, 0);
    m.ram.set_w(t + RESTART, 0);
    let second = m.ram.b(t + PLAYER) != 0;
    for (row, source) in [
        (2, if second { 0x948fe } else { 0x9497c }),
        (3, if second { 0x9493c } else { 0x949ba }),
    ] {
        vdp::set(m, 1, row);
        vdp::set(m, 0, if second { 29 } else { 9 });
        vdp::text_up(m, p, source);
    }
    crate::player_continue::record(m, p, m.ram.b(t + PLAYER));
    m.ram.set_w(0x406ee2, 0);
    crate::ghost_sprite::sound(m, p, m.ram.w(0x406ef2), 0);
    crate::player_continue::finish_player(m, p, t);
}
