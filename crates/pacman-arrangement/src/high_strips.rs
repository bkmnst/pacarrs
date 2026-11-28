//! Map-strip drawing and departure objects, routines 0xb364a..0xb3808 and
//! 0xb3cb8..0xb3d0e. Roles are inferred; +66 is the next tile row, +68 its
//! column, +80 the tile base and +120 the byte-stream cursor.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, Residue, tasks};
const MODE: Residue = Residue {
    d: [0, 0, 0, 0, 0, 65535, 0, 0],
    ..Residue::NONE
};
pub const HANDLERS: &[Native] = &[
    Native {
        inherited: MODE,
        ..Native::new(0xb364a, start_player)
    },
    Native {
        inherited: MODE,
        ..Native::new(0xb3658, player_strip)
    },
    Native {
        inherited: MODE,
        ..Native::new(0xb370a, player_depart)
    },
    Native::new(0xb3732, start_ghost),
    Native::new(0xb3740, ghost_strip),
    Native::new(0xb37e6, ghost_depart),
    Native {
        inherited: MODE,
        ..Native::new(0xb3cb8, start_player_rise)
    },
    Native {
        inherited: MODE,
        ..Native::new(0xb3cc6, player_rise)
    },
    Native::new(0xb3ce0, start_ghost_rise),
    Native::new(0xb3cee, ghost_rise),
];
const Y: u32 = 32;
const X: u32 = 36;
const CURSOR: u32 = 120;
fn word(m: &mut Machine, reg: usize, value: u16) {
    m.residue.d[reg] = (m.residue.d[reg] & 0xffff0000) | u32::from(value);
}
fn read(m: &Machine, p: &Program, a: u32) -> u8 {
    if a < 0x400000 { p.b(a) } else { m.ram.b(a) }
}
fn move_down(m: &mut Machine, t: u32) {
    let d = (i32::from(m.ram.w(t + 58) as i16) as u32) << 8;
    m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_add(d));
}
fn kill(m: &mut Machine, p: &Program, t: u32) {
    tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    tasks::kill(&mut m.ram, t).unwrap();
}
/// Routines 0x9315e/0x931b0: player vertical-motion sprites. These direct
/// entries retain the caller's D5 art mode and D6 height.
fn player_sprite(m: &mut Machine, p: &Program, t: u32, up: bool) {
    if m.ram.b(t + 89) != 0 {
        m.ram.set_b(t + 47, if up { 75 } else { 67 });
    } else {
        let y = m.ram.w(t + Y);
        let index = if m.ram.w(t + 92) == 16 {
            (y & 7) >> 1
        } else {
            (y & 15) >> 2
        };
        let code = p
            .b(if up { 0x931ac } else { 0x931fe } + u32::from(index))
            .wrapping_add(match m.residue.d[5] as u16 {
                4 => 13,
                8 => 16,
                _ => 0,
            });
        m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(code);
        m.ram.set_b(t + 47, code);
    }
    m.ram.set_w(t + 42, m.residue.d[6] as u16);
    crate::ending_objects::object_depth(m, t);
}
/// Routine 0xb364a: create the turn effect before drawing player strips.
pub fn start_player(m: &mut Machine, p: &Program, t: u32) {
    crate::player_turn::effect(m, p, t);
    m.ram.set_l(t + 28, 0xb3658);
    player_strip(m, p, t);
}
/// Routine 0xb3732: create the turn effect before drawing ghost strips.
pub fn start_ghost(m: &mut Machine, p: &Program, t: u32) {
    crate::player_turn::effect(m, p, t);
    m.ram.set_l(t + 28, 0xb3740);
    ghost_strip(m, p, t);
}
/// Routine 0xb3658: draw a two-by-two player tile group as it moves down.
pub fn player_strip(m: &mut Machine, p: &Program, t: u32) {
    strip(m, p, t, false)
}
/// Routine 0xb3740: draw a pair of ghost tiles as it moves down.
pub fn ghost_strip(m: &mut Machine, p: &Program, t: u32) {
    strip(m, p, t, true)
}
fn strip(m: &mut Machine, p: &Program, t: u32, ghost: bool) {
    move_down(m, t);
    let row = (if ghost { 30u16 } else { 31 }).wrapping_sub(m.ram.w(t + Y) >> 3);
    if row as i16 > m.ram.w(t + 66) as i16 {
        m.residue.d[6] = 8;
        if ghost {
            crate::ghost_sprite::display(m, p, t);
        } else {
            player_sprite(m, p, t, false);
        }
        return;
    }
    let cursor = m.ram.l(t + CURSOR);
    let tile = read(m, p, cursor);
    m.ram.set_l(t + CURSOR, cursor + 1);
    if tile == 191 {
        m.ram.set_l(t + 28, if ghost { 0xb37e6 } else { 0xb370a });
        depart(m, p, t, ghost);
        return;
    }
    let next = m.ram.w(t + 66).wrapping_sub(if ghost { 1 } else { 2 });
    m.ram.set_w(t + 66, next);
    let pos = next.wrapping_add(1) & 31;
    word(m, 1, pos);
    m.vdp.write(5, 0);
    m.vdp.write(4, pos as u8);
    m.vdp.write(5, 1);
    m.vdp.write(4, m.ram.b(t + 69));
    let base = m.ram.w(t + 80);
    word(m, 2, base);
    if ghost {
        let (left, right) = if tile == 188 {
            (159, 43)
        } else {
            (
                tile,
                if tile == 156 {
                    159
                } else {
                    tile.wrapping_add(32)
                },
            )
        };
        m.vdp.write(0, left);
        m.vdp.write(0, base as u8);
        let col = m.vdp.read(4).wrapping_add(1);
        m.vdp.write(4, col);
        m.vdp.write(0, right);
        m.vdp.write(0, base as u8);
        crate::ghost_sprite::display(m, p, t);
    } else {
        m.vdp.write(5, 0);
        let row = m.vdp.read(4).wrapping_sub(1);
        m.vdp.write(4, row);
        let row = m.vdp.read(4) & 31;
        m.vdp.write(4, row);
        let mut code = ((row_for_code(m, t) & 0xff00) | u16::from(tile))
            .wrapping_mul(4)
            .wrapping_add(base);
        for quadrant in 0..4 {
            m.vdp.write(0, code as u8);
            m.vdp.write(0, (code >> 8) as u8);
            code = code.wrapping_add(1);
            if quadrant < 3 {
                if quadrant == 1 {
                    let v = m.vdp.read(4).wrapping_sub(1);
                    m.vdp.write(4, v);
                    m.vdp.write(5, 0);
                    let v = m.vdp.read(4).wrapping_add(1);
                    m.vdp.write(4, v);
                    let v = m.vdp.read(4) & 31;
                    m.vdp.write(4, v);
                } else {
                    m.vdp.write(5, 1);
                    let v = m.vdp.read(4).wrapping_add(1);
                    m.vdp.write(4, v);
                }
            }
        }
        m.residue.d[6] = 8;
        player_sprite(m, p, t, false);
    }
}
fn row_for_code(m: &Machine, t: u32) -> u16 {
    31u16.wrapping_sub(m.ram.w(t + Y) >> 3)
}
/// Routine 0xb370a: depart below the player-strip drawing area.
pub fn player_depart(m: &mut Machine, p: &Program, t: u32) {
    depart(m, p, t, false)
}
/// Routine 0xb37e6: depart below the ghost-strip drawing area.
pub fn ghost_depart(m: &mut Machine, p: &Program, t: u32) {
    depart(m, p, t, true)
}
fn depart(m: &mut Machine, p: &Program, t: u32, ghost: bool) {
    move_down(m, t);
    if m.ram.w(t + Y) as i16 >= 272 {
        kill(m, p, t);
        return;
    }
    m.residue.d[6] = 8;
    if ghost {
        crate::ghost_sprite::display(m, p, t);
    } else {
        player_sprite(m, p, t, false);
    }
}
/// Routine 0xb3cb8: create the effect before the player rises.
pub fn start_player_rise(m: &mut Machine, p: &Program, t: u32) {
    crate::player_turn::effect(m, p, t);
    m.ram.set_l(t + 28, 0xb3cc6);
    player_rise(m, p, t);
}
/// Routine 0xb3cc6: rise by one integer pixel per invocation.
pub fn player_rise(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.w(t + Y);
    m.ram.set_w(t + Y, old.wrapping_sub(1));
    if old as i16 <= 1 {
        kill(m, p, t);
    } else {
        m.residue.d[6] = 8;
        player_sprite(m, p, t, true);
    }
}
/// Routine 0xb3ce0: create the effect before the ghost rises.
pub fn start_ghost_rise(m: &mut Machine, p: &Program, t: u32) {
    crate::player_turn::effect(m, p, t);
    m.ram.set_l(t + 28, 0xb3cee);
    ghost_rise(m, p, t);
}
/// Routine 0xb3cee: restore the integer X position and rise at signed speed.
pub fn ghost_rise(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_w(t + X, m.ram.w(t + 124));
    let velocity = (i32::from(m.ram.w(t + 58) as i16) as u32) << 8;
    let old = m.ram.l(t + Y);
    m.ram.set_l(t + Y, old.wrapping_sub(velocity));
    if i64::from(old as i32) - i64::from(velocity as i32) <= 0 {
        kill(m, p, t);
    } else {
        crate::ghost_sprite::display(m, p, t);
    }
}
