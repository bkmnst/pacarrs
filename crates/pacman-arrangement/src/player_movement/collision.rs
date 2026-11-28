//! Collision phases of 0x90b4e; axis names follow the sprite coordinates.
use super::*;
/// Routine 0x90b78: search outward when the player is in an empty tile.
pub(super) fn recover(m: &mut Machine, t: u32) {
    let r = &mut m.ram;
    let dir = r.b(t + DIRECTION);
    if dir >= 4 || r.w(t + MODE) != 0 {
        return;
    }
    let mut y = r.w(t + Y);
    let mut x = r.w(t + X).wrapping_neg();
    if dir == 3 {
        y = (y & 0xff00) | u16::from((y as u8).wrapping_add(7));
    }
    if dir == 2 {
        x = x.wrapping_add(7);
    }
    let tile = (y >> 3).wrapping_add((x & !7) << 2);
    if r.b(address(MAP, tile)) != 0 {
        return;
    }
    m.residue.d[1] = u32::MAX;
    let mut distance = 1u16;
    loop {
        let pixels = distance.wrapping_mul(8);
        let found = if r.b(address(MAP, tile.wrapping_add(distance))) != 0 {
            Some((Y, (r.w(t + Y) & 248).wrapping_add(pixels)))
        } else if r.b(address(MAP, tile.wrapping_sub(distance))) != 0 {
            Some((Y, (r.w(t + Y) & 248).wrapping_sub(pixels)))
        } else if r.b(address(MAP, tile.wrapping_add(distance.wrapping_mul(32)))) != 0 {
            Some((X, (r.w(t + X) & !7).wrapping_sub(pixels)))
        } else if r.b(address(MAP, tile.wrapping_sub(distance.wrapping_mul(32)))) != 0 {
            Some((X, (r.w(t + X) & !7).wrapping_add(pixels)))
        } else {
            None
        };
        if let Some((field, value)) = found {
            r.set_w(t + field, value);
            break;
        }
        distance = distance.wrapping_add(1);
    }
    r.set_w(t + MODE, 0);
    r.set_w(t + Y, r.w(t + Y) & 255);
}
/// Routine 0x90e52: calculate tentative fixed point movement and edge probes.
pub(super) fn advance(m: &mut Machine, p: &Program, t: u32) -> bool {
    // 0x90e52/0x90e56 load the complete fixed-point coordinates.
    m.residue.d[4] = m.ram.l(t + Y);
    m.residue.d[5] = m.ram.l(t + X);
    let mut speed = adjust_speed(m, t, true);
    if speed != 0 && m.ram.w(t + EFFECT) == 4 {
        speed = player_effects::trail(m, p, t, speed);
        if m.halt.is_some() {
            return false;
        }
    }
    if m.ram.l(t + HANDLER) == task::PARKED {
        return false;
    }
    let r = &mut m.ram;
    let sy = if speed != 0 { speed ^ r.w(t + DY) } else { 0 };
    let sx = if r.w(t + DX) != 0 {
        speed ^ r.w(t + DX)
    } else {
        0
    };
    // 0x90f0a loads DX.w; 0x90f26 replaces only D1.b with SMI.
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000)
        | u32::from(r.w(t + DX) & 0xff00)
        | if (sy as i16) < 0 { 255 } else { 0 };
    r.set_w(STEP_Y, sy);
    r.set_w(STEP_X, sx);
    let mut ey = if sy as i16 > 0 {
        7
    } else if (sy as i16) < 0 {
        65535
    } else {
        0
    };
    let ex = if sx as i16 > 0 { 7 } else { 0 };
    let delta = if sy as i16 > 0 {
        (sy as i16).max(256)
    } else if (sy as i16) < 0 {
        (sy as i16).min(-256)
    } else {
        0
    };
    let mut y = r.l(t + Y).wrapping_add((i32::from(delta) as u32) << 8) & 0xffffff;
    let mut x = r.l(t + X).wrapping_sub((i32::from(sx as i16) as u32) << 8);
    r.set_l(UNKNOWN_408092, r.l(t + Y));
    m.residue.d[4] = y;
    m.residue.d[5] = x;
    r.set_l(NEXT_Y, y);
    r.set_l(NEXT_X, x);
    r.set_w(EDGE_Y, ey);
    r.set_w(EDGE_X, ex);
    if r.w(t + DY) as i16 > 0
        && r.w(t + DX) != 0
        && (y >> 16) as u16 == r.w(OLD_Y)
        && (y >> 16) & 7 == 0
    {
        y = y.wrapping_add(65536);
    }
    let row = r
        .w(t + X)
        .wrapping_neg()
        .wrapping_add(if ex > 0 && r.b(t + DIRECTION) & 1 != 0 {
            ex >> 1
        } else {
            ex
        });
    // 0x90f56, optionally replaced by MOVE.L/SWAP at 0x90f98.
    m.residue.d[3] = if r.w(t + DY) as i16 > 0 && r.w(t + DX) != 0 {
        y.rotate_left(16)
    } else {
        (i32::from(delta) as u32) << 8
    };
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from((row & !7) << 2);
    r.set_w(ROW, row);
    let column = ((y >> 16) as u16).wrapping_add(ey).wrapping_shr(3) & 31;
    r.set_w(COLUMN, column);
    let tile = column.wrapping_add((row & !7) << 2);
    m.residue.d[4] = y;
    m.residue.d[5] = 7; // 0x90f88 saves X in A2; 0x90f8a uses D5 as a mask.
    if r.w(t + DY) != 0 {
        r.set_w(HIT, tile);
        let code = r.b(address(MAP, tile));
        let target = if code == 0 {
            0x91302
        } else {
            m.residue.d[3] = u32::from(code & !7) / 2; // 0x91002..0x9100a.
            p.l(0x91012 + u32::from(code & !7) / 2)
        };
        match target {
            0x91660 => (),
            0x912be => commit_y(m, t, &mut y),
            0x910e8..=0x91286 => {
                bumper(m, p, t, target, &mut ey);
                commit_y(m, t, &mut y);
            }
            0x91302 | 0x91408 | 0x9156a | 0x914e6 => {
                if !horizontal(m, p, t, code, tile, target, &mut y, &mut x, ey) {
                    return false;
                }
            }
            _ => panic!("Y collision {target:x}"),
        }
    }
    m.residue.d[4] = y;
    m.residue.d[5] = x; // 0x91666 restores X from A2.
    let r = &mut m.ram;
    if (ey as i16) < 0 {
        m.residue.d[7] = 0;
    }
    ey = if (ey as i16) < 0 { 0 } else { ey };
    r.set_w(UNKNOWN_4080B6, 0);
    let column = r.w(t + Y).wrapping_add(ey);
    r.set_w(COLUMN, column);
    let mut row = (((x >> 16) as u16).wrapping_neg().wrapping_add(ex) & !7) << 2;
    if (r.w(t + DX) as i16) < 0 && (x >> 16) as u16 == r.w(OLD_X) && (x >> 16) & 7 == 0 {
        row = row.wrapping_sub(32);
    }
    r.set_w(ROW, row);
    let tile = row.wrapping_add(column >> 3);
    if r.w(t + DX) != 0 {
        r.set_w(HIT, tile);
        let code = r.b(address(MAP, tile));
        let target = if code == 0 {
            0x91a42
        } else {
            m.residue.d[3] = u32::from(code & !7) / 2; // 0x916c8..0x916d0.
            p.l(0x916d8 + u32::from(code & !7) / 2)
        };
        match target {
            0x91934 => (),
            0x91930 => m.ram.set_l(t + X, x),
            0x91758..=0x918f8 => {
                bumper(m, p, t, target, &mut ey);
                m.ram.set_l(t + X, x);
            }
            0x91962 => {
                if transitions::vertical(m, p, t, code, x, ex) {
                    return false;
                }
                m.ram.set_l(t + X, x);
            }
            0x91a42 | 0x91b0a => {
                if let Some(aligned_y) = vertical_wall(m, p, t, tile, target, ey, ex, x) {
                    y = aligned_y;
                }
            }
            _ => panic!("X collision {target:x}"),
        }
    }
    m.residue.d[4] = y;
    m.residue.d[5] = x;
    let r = &mut m.ram;
    let tile = ((r.w(t + X).wrapping_neg().wrapping_add(ex) & !7) << 2)
        .wrapping_add((r.w(t + Y).wrapping_add(ey) >> 3) & 31);
    let level = r.b(address(MAP, tile)) & 7;
    if level != 0 {
        r.set_b(t + LEVEL, level);
    }
    true
}
/// Routine 0x912be: retain subpixel movement when the minimum probe crossed a tile.
fn commit_y(m: &mut Machine, t: u32, y: &mut u32) {
    let r = &mut m.ram;
    let step = r.w(STEP_Y) as i16;
    let dir = r.w(t + DY) as i16;
    if step != 0 && dir != 0 && ((dir > 0 && step < 256) || (dir < 0 && step > -256)) {
        *y = r
            .l(UNKNOWN_408092)
            .wrapping_add((i32::from(step) as u32) << 8);
    }
    *y &= 0xffffff;
    r.set_l(t + Y, *y);
}
/// Routines 0x910e8..0x912ba and 0x91758..0x9192c: directional bumpers.
fn bumper(m: &mut Machine, p: &Program, t: u32, target: u32, ey: &mut u16) {
    if m.ram.b(t + BOOST) != 0 {
        return;
    }
    let index = match target {
        0x910e8 | 0x91758 => 0,
        0x91122 | 0x91794 => 1,
        0x9115e | 0x917d0 => 2,
        0x9119a | 0x9180c => 3,
        0x911d2 | 0x91844 => 4,
        0x9120e | 0x91880 => 5,
        0x9124a | 0x918bc => 6,
        0x91286 | 0x918f8 => 7,
        _ => unreachable!(),
    };

    // The fourth arm falls through into the fifth, unlike the other arms.
    for arm in if index == 3 { 3..5 } else { index..index + 1 } {
        let direction = m.ram.b(t + DIRECTION);
        let required = [0, 2, 1, 3][(arm % 4) as usize];
        let opposite = [2, 0, 3, 1][(arm % 4) as usize];
        if direction == required {
            let (dy, dx) = match required {
                0 => (0, 4),
                2 => (0, 65532),
                1 => (4, 0),
                _ => (65532, 0),
            };
            launch(m, p, t, dy, dx);
            *ey = m.ram.w(t + 50) ^ 1;
            let tile = m.ram.w(HIT);
            let delta = match arm {
                0 => 32,
                1 => 65504,
                2 => 1,
                3 => 65535,
                4 => 65504,
                5 => 32,
                6 => 65535,
                _ => 1,
            };
            let at = address(MAP, tile.wrapping_add(delta));
            m.ram.set_b(at, m.ram.b(at) & 7);
        } else if direction == opposite {
            let factor = if arm < 4 { 31 } else { 63 };
            let shift = if arm < 4 { 5 } else { 6 };
            m.ram.set_w(
                t + SPEED,
                ((u32::from(m.ram.w(t + SPEED)) * factor) >> shift) as u16,
            );
        }
    }
}
/// Routine 0x91092: start the boosted state and clear the triggering map tile.
fn launch(m: &mut Machine, p: &Program, t: u32, dy: u16, dx: u16) {
    let r = &mut m.ram;
    r.set_w(t + Y_FRACTION, 0);
    r.set_w(t + X_FRACTION, 0);
    r.set_w(t + SPEED, 1255);
    r.set_w(t + PULSE, 100);
    r.set_b(t + BOOST, 58);
    player_effects::burst(m, t, dy, dx, 4);
    sound(m, p, 330, 2);
    let r = &mut m.ram;
    let at = address(MAP, r.w(HIT));
    r.set_b(at, r.b(at) & 7);
    r.set_w(t + Y, r.w(t + Y) & 248);
    r.set_w(t + X, r.w(t + X) & !7);
}
/// Routines 0x91302..0x9163c: horizontal wall and level transitions.
#[allow(clippy::too_many_arguments)]
fn horizontal(
    m: &mut Machine,
    p: &Program,
    t: u32,
    code: u8,
    mut tile: u16,
    target: u32,
    y: &mut u32,
    x: &mut u32,
    ey: u16,
) -> bool {
    let r = &mut m.ram;
    if target == 0x91408 {
        if r.b(t + DIRECTION) & 48 != 0 && r.b(t + REQUEST) & 1 == 0 {
            r.set_w(t + DY, 0);
            *y = u32::from(r.w(t + LIMIT_Y)) << 16;
            commit_y(m, t, y);
            return true;
        }
        if code & 7 == r.b(t + LEVEL) {
            transitions::horizontal_up(m, p, t, tile, ey);
            return false;
        }
    }
    let mut transition = target == 0x9156a && code & 7 == r.b(t + LEVEL);
    if target == 0x9156a && !transition && r.b(t + DIRECTION) & 1 != 0 {
        // This arm goes directly to the wall stop.
    } else if target == 0x91302 || (target == 0x9156a && !transition) {
        let row = (r.w(t + X).wrapping_neg() & !7) << 2;
        tile = row
            .wrapping_add(((((*y >> 16) as u16).wrapping_add(ey)) >> 3) & 31)
            .wrapping_sub(32);
        let above = r.b(address(MAP, tile));
        m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(above & 248); // 0x91320/0x91326.
        if above & 248 == 16 && (above & 7) as i8 > r.b(t + LEVEL) as i8 {
            m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(above & 7); // 0x913e2/0x913e6.
            transition =
                above & 7 != r.b(t + LEVEL) && (r.b(t + REQUEST) & 1 != 0 || r.w(OLD_DX) == 0);
        } else if r.w(STEP_Y) != 0 {
            let row = r
                .w(ROW)
                .wrapping_add(if (r.w(STEP_X) as i16) < 0 { 3 } else { 65533 })
                & !7;
            r.set_w(UNKNOWN_40808E, row);
            let at = (row << 2).wrapping_add(r.w(COLUMN));
            let next = r.b(address(MAP, at));
            if matches!(r.b(t + DIRECTION), 0 | 2)
                && next & 7 == r.b(t + LEVEL)
                && matches!(next & 240, 0 | 16 | 80 | 88 | 32)
            {
                r.set_w(t + DX, 0);
                *x = u32::from(row.wrapping_neg()) << 16;
                r.set_l(t + X, *x);
                r.set_w(t + DY, if (r.w(STEP_Y) as i16) < 0 { 65535 } else { 1 });
                r.set_b(t + DIRECTION, r.b(t + REQUEST));
                commit_y(m, t, y);
                return true;
            }
        }
    } else if transition {
        tile = tile.wrapping_sub(32);
    }
    if transition && (r.b(t + REQUEST) & 1 != 0 || r.w(OLD_DX) == 0) {
        transitions::horizontal_down(m, p, t, tile, ey, *y as u16);
        return false;
    }
    if r.b(t + BOOST) != 0 && r.b(t + DIRECTION) < 4 && r.b(t + DIRECTION) & 1 != 0 {
        let dy = if r.b(t + DIRECTION) == 1 { 65528 } else { 8 };
        r.set_b(t + BOOST, 0);
        r.set_w(t + SPEED, 120);
        sound(m, p, 340, 1);
        player_effects::burst(m, t, dy, 0, 0);
        m.ram.set_l(t + HANDLER, 613658);
    }
    let r = &mut m.ram;
    r.set_w(t + DY, 0);
    tile = (tile & 31).wrapping_add(if (ey as i16) > 0 { 65535 } else { 1 });
    *y = u32::from(tile << 3) << 16;
    commit_y(m, t, y);
    true
}
/// Routines 0x91a42..0x91b8c: vertical wall stop or axis alignment.
#[allow(clippy::too_many_arguments)]
fn vertical_wall(
    m: &mut Machine,
    p: &Program,
    t: u32,
    tile: u16,
    target: u32,
    ey: u16,
    ex: u16,
    x: u32,
) -> Option<u32> {
    let r = &mut m.ram;
    if target == 0x91a42 && r.w(STEP_X) != 0 && r.w(STEP_Y) != 0 {
        let mut probe =
            (r.w(COLUMN)
                .wrapping_add(if (r.w(STEP_Y) as i16) < 0 { 3 } else { 65533 })
                >> 3)
                .wrapping_add(r.w(ROW));
        if r.w(t + DIRECTION) == 258 && ((r.w(t + X).wrapping_neg() & !7) << 2) == r.w(ROW) {
            probe = probe.wrapping_add(if (r.w(STEP_X) as i16) < 0 { 65504 } else { 32 });
        }
        let next = r.b(address(MAP, probe));
        if next & 7 == r.b(t + LEVEL) && matches!(next & 248, 0 | 16 | 64 | 72 | 32) {
            r.set_w(t + DY, 0);
            r.set_l(t + Y, u32::from((probe & 31) << 3) << 16);
            r.set_b(t + DIRECTION, r.b(t + REQUEST));
            r.set_w(t + DX, if (r.w(STEP_X) as i16) < 0 { 65535 } else { 1 });
            r.set_l(t + X, x);
            return Some(r.l(t + Y));
        }
    }
    if r.b(t + BOOST) != 0 && r.b(t + DIRECTION) < 4 && r.b(t + DIRECTION) & 1 == 0 {
        let dx = if r.b(t + DIRECTION) == 2 { 8 } else { 65528 };
        r.set_b(t + BOOST, 0);
        r.set_w(t + SPEED, 120);
        sound(m, p, 340, 1);
        player_effects::burst(m, t, 0, dx, 0);
        m.ram.set_l(t + HANDLER, 613846);
    }
    let r = &mut m.ram;
    r.set_w(t + DX, 0);
    let row = (tile >> 5).wrapping_add(if ex != 0 { 65535 } else { 1 });
    r.set_l(t + X, u32::from((row << 3).wrapping_neg()) << 16);
    let _ = ey;
    None
}
/// Routines 0x92a0c..0x92ec8: clamp pending coordinates and choose a corner.
pub(super) fn corners(m: &mut Machine, p: &Program, t: u32) {
    m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | 1024;
    let r = &mut m.ram;
    for (old, limit, dir, pos, negative) in [(OLD_DY, 80, DY, Y, false), (OLD_DX, 82, DX, X, true)]
    {
        let movement = r.w(old) as i16;
        let bound = r.w(t + limit);
        let current = r.w(t + pos) as i16;
        if movement != 0
            && bound != 1024
            && (if (movement < 0) ^ negative {
                bound as i16 >= current
            } else {
                bound as i16 <= current
            })
        {
            r.set_w(t + dir, 0);
            r.set_l(t + pos, u32::from(bound) << 16);
            r.set_w(t + limit, 1024);
        }
    }
    let dy = r.w(t + DY);
    let dx = r.w(t + DX);
    if dy != 0 {
        m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(dx); // 0x92aac.
    }
    if dy == 0 || dx == 0 {
        set_direction(m, p, t);
        return;
    }
    if r.b(t + BOOST) != 0 && r.w(t + SPEED) as i16 > 768 {
        r.set_w(t + SPEED, 768);
    }
    let tile = ((r.w(NEXT_Y).wrapping_add(r.w(EDGE_Y)) >> 3) & 31)
        .wrapping_add(((r.w(NEXT_X).wrapping_neg().wrapping_add(r.w(EDGE_X))) & !7) << 2);
    let mut code = r.b(address(MAP, tile));
    if code == 0 {
        let mut request = r.b(t + REQUEST);
        if request >= 4 {
            vdp::set(m, 1, 17);
            vdp::set(m, 0, 29);
            vdp::write_tiles_up(
                m,
                (0x92b3e..).map(|a| p.b(a)).take_while(|&b| b != vdp::END),
            );
            vdp::set(m, 0, 29);
            vdp::set(m, 1, 18);
            crate::player_start::diagnostic(m, u32::from(request));
            request &= 3;
        }
        let r = &mut m.ram;
        match request {
            0 | 2 => {
                r.set_w(t + DY, 0);
                r.set_w(t + DX, if request == 0 { 65535 } else { 1 });
                r.set_l(t + Y, r.l(t + Y) & 0xf80000);
            }
            _ => {
                let extra = if (r.w(t + DX) as i16) < 0 { 8 } else { 0 };
                r.set_w(t + DX, 0);
                r.set_l(t + X, r.l(t + X) & 0xfff80000);
                r.set_w(t + X, r.w(t + X).wrapping_add(extra));
            }
        }
        code = 0;
    }
    let r = &mut m.ram;
    let oy = r.w(OLD_DY) as i16;
    let ox = r.w(OLD_DX) as i16;
    if oy != 0 && ox != 0 {
        return;
    }
    if oy == 0 && ox == 0 {
        return;
    }
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(dx & 3); // 0x92c2a and peers.
    let combo = ((dy & 3) << 2) | (dx & 3);
    if oy == 0 {
        if (ox > 0 && matches!(combo, 5 | 13)) || (ox < 0 && matches!(combo, 15 | 7)) {
            let mut bound = r.w(t + X) & !7;
            if ox < 0 && r.w(t + X) & 7 != 0 {
                bound = bound.wrapping_add(8);
            }
            m.residue.d[4] = (m.residue.d[4] & 0xffff0000) | u32::from(bound);
            r.set_w(t + LIMIT_X, bound);
            r.set_w(t + LIMIT_Y, 1024);
        }
    } else if (oy > 0 && matches!(combo, 5 | 7)) || (oy < 0 && matches!(combo, 13 | 15)) {
        let y = r.w(t + Y);
        let bound = if oy > 0 && y & 7 != 0 {
            (y & !7).wrapping_add(8)
        } else {
            y & !7
        };
        m.residue.d[4] = (m.residue.d[4] & 0xffff0000) | u32::from(bound);
        if oy > 0 && y & 7 == 0 {
            r.set_w(t + DY, 0);
            r.set_w(t + LIMIT_Y, 1024);
        } else {
            r.set_w(t + LIMIT_Y, bound);
        }
        r.set_w(t + LIMIT_X, 1024);
        let probe_y = if r.w(t + LIMIT_Y) == 1024 {
            y
        } else {
            r.w(t + LIMIT_Y)
        };
        let probe = (probe_y >> 3).wrapping_add(
            ((r.w(t + X).wrapping_neg() & !7).wrapping_add(if dx as i16 > 0 { 8 } else { 65528 }))
                << 2,
        );
        let neighbor = probe.wrapping_add(if oy > 0 { 65535 } else { 1 });
        if r.b(address(MAP, probe)) == 0 && r.b(address(MAP, neighbor)) != 0 {
            r.set_w(t + Y, y.wrapping_add(if oy > 0 { 65528 } else { 8 }));
            r.set_w(t + LIMIT_Y, 1024);
            let direction = if dx as i16 > 0 { 2 } else { 0 };
            r.set_b(t + DIRECTION, direction);
            r.set_b(t + REQUEST, direction);
            r.set_w(t + DY, 0);
            r.set_w(t + DX, if direction == 0 { 65535 } else { 1 });
        }
    }
    let _ = code;
    set_direction(m, p, t);
}
/// Routine 0x92eac: direction lookup from signed component low bits.
fn set_direction(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let i = ((r.w(t + DY) & 3) << 2) | (r.w(t + DX) & 3);
    r.set_b(t + DIRECTION, p.b(0x92eca + u32::from(i)));
}
