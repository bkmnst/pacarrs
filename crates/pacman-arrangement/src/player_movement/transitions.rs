//! Level changes and sprite selection reached from the movement handler.
use super::*;
/// Routine 0x93a26: save sprite geometry and start disappearance (inferred).
pub fn disappear(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_b(t + ACTIVE, 0);
    for (dst, src) in [
        (SAVED_CODE, CODE),
        (SAVED_Y_OFFSET, Y_OFFSET),
        (SAVED_X_OFFSET, X_OFFSET),
        (SAVED_MODE, MODE),
    ] {
        r.set_w(t + dst, r.w(t + src));
    }
    if r.w(t + MODE) == 0 {
        r.set_w(t + X_OFFSET, 8);
    }
    let player = u32::from(r.b(t + PLAYER));
    r.set_l(PLAYERS + player * 4, 0);
    r.set_l(OTHER_PLAYERS + player * 4, 0);
    r.set_w(
        t + TRANSITION_LOCAL,
        u16::from(p.b(0x93a88 + u32::from(r.b(t + DIRECTION) & 3))),
    );
    r.set_w(t + DISAPPEAR_DELAY, 30);
    r.set_l(t + HANDLER, 604812);
}
/// Routine 0x933b6: initialize the round-end animation and execute its first step.
pub(crate) fn round_end(m: &mut Machine, _p: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_l(t + HANDLER, 603166);
    r.set_w(t + PULSE, 1);
    r.set_b(t + BOOST, 0);
    r.set_w(t + SPEED, 75);
    r.set_w(t + ANIMATION, 1);
    r.set_b(t + ANIMATION_DELAY, 4);
    r.set_b(t + PARTICLE_DELAY, 4);
    r.set_w(t + ANIMATION_LIMIT, 8);
    r.set_l(t + TRANSITION_LOCAL, r.l(t + X));
    r.set_w(t + VISIBLE, 1);
    let code = r.w(t + CODE);
    let code = if code as i16 > 79 {
        code.wrapping_sub(32)
    } else {
        code
    };
    r.set_w(t + CODE, (code & 252).wrapping_add(1));
    for i in 0..16 {
        r.set_b(PALETTE_TARGET + i, 255);
    }
    r.set_w(UNKNOWN_400884, 1);
    let next = r.l(t + TRANSITION_LOCAL).wrapping_add(75 << 8);
    r.set_l(
        t + TRANSITION_LOCAL,
        if (next as i32) < 0 { next } else { 0 },
    );
    let offset = ((r.l(t + TRANSITION_LOCAL).wrapping_sub(r.l(t + X))) >> 16) as u16;
    r.set_w(t + X_OFFSET, offset.wrapping_add(8));
    m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(offset.wrapping_add(8));
    if (r.w(t + TRANSITION_LOCAL) as i16) < -2 {
        r.set_b(t + PARTICLE_DELAY, 3);
    }
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | 8;
    m.residue.d[7] = 65535;
}
/// Routine 0x91434: enter the rising horizontal level transition.
pub(super) fn horizontal_up(m: &mut Machine, p: &Program, t: u32, tile: u16, ey: u16) {
    let r = &mut m.ram;
    let level = r.b(t + LEVEL);
    r.set_w(
        t + SPEED,
        r.w(address(SPEEDS, u16::from(level).wrapping_sub(1) * 2)),
    );
    r.set_w(t + START_Y, r.w(t + Y));
    let positive = (ey as i16) > 0;
    r.set_w(t + DY, if positive { 1 } else { 65535 });
    r.set_w(t + DX, 1);
    r.set_w(
        t + TARGET_Y,
        ((tile & 31) << 3).wrapping_add(if positive { 7 } else { 65530 }),
    );
    r.set_w(
        t + TARGET_X,
        ((tile >> 2 & !7).wrapping_add(8)).wrapping_neg(),
    );
    m.residue.d[4] = (m.residue.d[4] & 0xffff0000) | u32::from(r.w(t + TARGET_Y));
    m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(r.w(t + TARGET_X));
    r.set_w(t + Y_FRACTION, 0);
    r.set_w(t + X_FRACTION, 0);
    r.set_w(t + X, r.w(t + X).wrapping_sub(8));
    r.set_l(t + HANDLER, 597228);
    r.set_w(t + LIMIT_Y, 1024);
    r.set_w(t + LIMIT_X, 1024);
    slope_horizontal(m, p, t);
}
/// Routine 0x91598: enter the falling horizontal level transition.
pub(super) fn horizontal_down(
    m: &mut Machine,
    _p: &Program,
    t: u32,
    tile: u16,
    ey: u16,
    fraction: u16,
) {
    let r = &mut m.ram;
    r.set_l(HIT, (u32::from(fraction) << 16) | u32::from(tile));
    r.set_l(
        UNKNOWN_40809E,
        (m.residue.d[7] & 0xffff0000) | u32::from(ey),
    );
    r.set_w(UNKNOWN_408082, r.w(t + DX));
    let step = r.w(STEP_X);
    r.set_w(UNKNOWN_408086, step);
    if step as i16 >= 0 {
        let dx = r.w(t + DX).wrapping_neg();
        r.set_w(t + DX, if dx == 0 { 65535 } else { dx });
    }
    let positive = (ey as i16) > 0;
    r.set_w(t + DY, if positive { 1 } else { 65535 });
    r.set_w(
        t + TARGET_Y,
        ((tile & 31) << 3).wrapping_add(if positive { 3 } else { 65535 }),
    );
    r.set_w(
        t + TARGET_X,
        (((tile & !31) >> 2).wrapping_add(8)).wrapping_neg(),
    );
    m.residue.d[4] = (m.residue.d[4] & 0xffff0000) | u32::from(r.w(t + TARGET_Y));
    m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(r.w(t + TARGET_X));
    r.set_w(t + Y_FRACTION, 0);
    r.set_w(t + X_FRACTION, 0);
    r.set_w(t + SPEED, r.w(SPEEDS + (u32::from(r.b(t + LEVEL)) + 1) * 2));
    r.set_l(t + HANDLER, 596880);
    r.set_w(t + LIMIT_Y, 1024);
    r.set_w(t + LIMIT_X, 1024);
    r.set_w(t + START_Y, r.w(t + Y));
}
/// Routine 0x91962: initialize either vertical level transition; true ends this call.
pub(super) fn vertical(m: &mut Machine, p: &Program, t: u32, code: u8, x: u32, ex: u16) -> bool {
    let r = &mut m.ram;
    let down = ex == 0;
    let level = u16::from(r.b(t + LEVEL));
    let index = if down {
        level.wrapping_add(1)
    } else {
        level.wrapping_sub(1)
    };
    r.set_w(t + SPEED, r.w(address(SPEEDS, index.wrapping_mul(2))));
    if !down && code & 7 != r.b(t + LEVEL) {
        return false;
    }
    r.set_w(t + LIMIT_Y, 1024);
    r.set_w(t + LIMIT_X, 1024);
    if down {
        r.set_w(t + TARGET_X, ((x.wrapping_add(851968)) >> 16) as u16);
        r.set_w(t + DX, 65535);
        r.set_l(t + HANDLER, 597640);
        r.set_w(t + START_X, r.w(t + X));
        r.set_w(t + X_FRACTION, 0);
        slope_vertical(m, p, t, true);
    } else {
        if code & 7 != 1 {
            r.set_b(t + LEVEL, (code & 7).wrapping_sub(1));
        }
        let target = (r.w(t + X) & !7).wrapping_sub(20);
        r.set_w(t + TARGET_X, target);
        r.set_w(t + DX, 1);
        r.set_l(t + HANDLER, 598028);
        r.set_w(t + X, target.wrapping_add(16));
        r.set_w(t + X_OFFSET, 14);
        r.set_w(t + START_X, r.w(t + X));
        r.set_w(t + X_FRACTION, 0);
        slope_vertical(m, p, t, false);
    }
    true
}
/// Routine 0x91cec: horizontal slope integration, then shared collection.
pub fn slope_horizontal(m: &mut Machine, p: &Program, t: u32) {
    m.residue.d[7] = 14;
    if m.ram.w(t + PULSE) != 0 {
        transformation::pulse(m, p, t);
    }
    adjust_speed(m, t, false);
    m.ram.set_w(t + MODE, 8);
    let mut speed = m.ram.w(t + SPEED);
    if m.ram.w(POWER_TIME) != 0 {
        speed = speed.wrapping_add(5);
    }
    if m.ram.w(t + EFFECT) == 4 {
        speed = player_effects::trail(m, p, t, speed);
        if m.halt.is_some() {
            return;
        }
    }
    let r = &mut m.ram;
    let sy = if r.w(t + DY) != 0 {
        ((i32::from((speed ^ r.w(t + DY)) as i16) * 36) >> 5) as u16
    } else {
        0
    };
    let sx = if r.w(t + DX) != 0 {
        speed ^ r.w(t + DX)
    } else {
        0
    };
    r.set_w(STEP_Y, sy);
    r.set_w(STEP_X, sx);
    if sx == 0 {
        r.set_w(t + TARGET_X, 0);
    } else {
        let mut x = r.l(t + X).wrapping_sub((i32::from(sx as i16) as u32) << 8);
        if ((x >> 16) as u16 as i16) <= r.w(t + TARGET_X) as i16 {
            r.set_w(t + DX, 0);
            x = u32::from(r.w(t + TARGET_X)) << 16;
            r.set_w(t + TARGET_X, 0);
        }
        m.residue.d[5] = x; // 0x91d5e..0x91d80: complete X coordinate.
        r.set_l(t + X, x);
    }
    let sy = if sy == 0 {
        let delta = r.w(t + TARGET_Y).wrapping_sub(r.w(t + Y)) as i16;
        let dir = delta.signum();
        r.set_w(t + DY, dir as u16);
        (i32::from(r.w(t + SPEED) as i16) * i32::from(dir)) as u16
    } else {
        sy
    };
    let mut y = r.l(t + Y).wrapping_add((i32::from(sy as i16) as u32) << 8);
    let bound = r.w(t + TARGET_Y);
    if bound != 0
        && (if sy as i16 >= 0 {
            (y >> 16) as u16 as i16 >= bound as i16
        } else {
            (y >> 16) as u16 as i16 <= bound as i16
        })
    {
        y = u32::from(bound) << 16;
        r.set_w(t + TARGET_Y, 0);
    }
    let traveled = if sy as i16 >= 0 {
        ((y >> 16) as u16).wrapping_sub(r.w(t + START_Y))
    } else {
        r.w(t + START_Y).wrapping_sub((y >> 16) as u16)
    };
    let offset = 14u16
        .wrapping_sub(traveled)
        .wrapping_add(if sy as i16 >= 0 { 3 } else { 2 })
        >> 1;
    m.residue.d[3] = y.rotate_left(16); // 0x91dd8/0x91e14.
    if sy as i16 >= 0 {
        m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(offset);
    }
    r.set_w(t + X_OFFSET, (offset.wrapping_add(8) as i16).max(7) as u16);
    m.residue.d[4] = y; // 0x91db2..0x91e38: complete Y coordinate.
    r.set_l(t + Y, y);
    if r.w(t + TARGET_Y).wrapping_add(r.w(t + TARGET_X)) == 0 {
        r.set_l(t + HANDLER, 0x90b4e);
        let input = r.b(INPUT + u32::from(r.b(t + PLAYER) != 0) * 2);
        if input & 3 == 0 {
            r.set_w(t + X_OFFSET, 8);
            r.set_w(t + Y, r.w(t + Y).wrapping_sub(r.w(STEP_Y) >> 8));
            movement(m, p, t);
            return;
        }
    }
    if items::collect(m, p, t) {
        collision::corners(m, p, t);
        finish(m, p, t);
    }
}
/// Routines 0x91e88 / 0x9200c: vertical slope integration and shared collection.
pub fn slope_vertical(m: &mut Machine, p: &Program, t: u32, down: bool) {
    if !down {
        let r = &mut m.ram;
        let x = r.w(t + X);
        r.set_w(t + X, (x.wrapping_neg() & 511).wrapping_neg());
        if r.b(t + DIRECTION) == 0 {
            r.set_b(t + DIRECTION, 2);
        }
        if r.w(t + DX) as i16 <= 0 {
            r.set_b(t + DIRECTION, 2);
            r.set_w(t + DX, 1);
        }
    }
    if m.ram.w(t + PULSE) != 0 {
        transformation::pulse(m, p, t);
    }
    adjust_speed(m, t, false);
    m.ram.set_w(t + MODE, if down { 4 } else { 8 });
    let speed = m.ram.w(t + SPEED);
    let mut boosted = speed.wrapping_add(if m.ram.w(POWER_TIME) != 0 { 5 } else { 0 });
    if m.ram.w(t + EFFECT) == 4 {
        boosted = player_effects::trail(m, p, t, boosted);
        if m.halt.is_some() {
            return;
        }
    }
    let r = &mut m.ram;
    let sy = if r.w(t + DY) != 0 {
        (if down { boosted } else { speed }) ^ r.w(t + DY)
    } else {
        0
    };
    let sx = if r.w(t + DX) != 0 {
        ((i32::from((boosted ^ r.w(t + DX)) as i16) * if down { 31 } else { 36 }) >> 5) as u16
    } else {
        0
    };
    r.set_w(STEP_Y, sy);
    r.set_w(STEP_X, sx);
    let ey = if sy as i16 > 0 {
        7
    } else if (sy as i16) < 0 {
        65535
    } else {
        0
    };
    if !down {
        r.set_w(EDGE_Y, ey);
        r.set_w(EDGE_X, 7);
    }
    let mut x = r.l(t + X).wrapping_sub((i32::from(sx as i16) as u32) << 8);
    if !down {
        r.set_l(NEXT_X, x);
    }
    let hit = if down {
        (x >> 16) as u16 as i16 > r.w(t + TARGET_X) as i16
    } else {
        (x >> 16) as u16 as i16 <= r.w(t + TARGET_X) as i16
    };
    if hit {
        let target = r.w(t + TARGET_X);
        x = u32::from(target) << 16;
        r.set_w(t + TARGET_X, 0);
        r.set_w(t + DY, 0);
        r.set_w(STEP_Y, 0);
        let mut y = r.w(t + Y) & 248;
        let tile = (y.wrapping_add(ey) >> 3).wrapping_add((target.wrapping_neg() & !7) << 2);
        if r.b(address(MAP, tile)) == 0 {
            y = y.wrapping_add(8);
        }
        r.set_l(t + Y, u32::from(y) << 16);
        m.residue.d[3] = u32::from(y) << 16; // 0x91f2c..0x91f50 / 0x92100..0x92124.
    }
    r.set_l(t + X, x);
    let distance = ((x >> 16) as u16)
        .wrapping_sub(r.w(t + START_X))
        .wrapping_add(if down { 0 } else { 16 });
    if down {
        m.residue.d[3] = x.rotate_left(16); // 0x91f5c/0x91f5e.
    }
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(distance >> 1);
    r.set_w(t + X_OFFSET, (distance >> 1).wrapping_add(8));
    let mut y = r.l(t + Y);
    let step = r.w(STEP_Y);
    if step != 0 {
        y = y.wrapping_add((i32::from(step as i16) as u32) << 8);
        if !down {
            r.set_l(NEXT_Y, y);
        }
        let probe = (((y >> 16) as u16).wrapping_add(ey) >> 3)
            .wrapping_add((r.w(t + START_X).wrapping_neg() & !7) << 2);
        m.residue.d[3] = (m.residue.d[3] & 0xffffff00) | u32::from(r.b(address(MAP, probe))); // 0x91f96 / 0x92178.
        if r.b(address(MAP, probe)) == 0 {
            r.set_w(t + DY, 0);
            let mut snap = (probe & 31) << 3;
            if ey as i16 > 0 {
                snap = snap.wrapping_sub(ey) & 248;
            } else {
                snap = snap.wrapping_add(8);
            }
            y = u32::from(snap) << 16;
        }
        r.set_l(t + Y, y);
    }
    m.residue.d[4] = y; // 0x91f6e..0x91fbc and 0x9214a..0x9219e.
    m.residue.d[5] = x; // 0x91f08..0x91f58 and 0x920d6..0x9212c.
    if !down {
        for (field, pos) in [(LIMIT_Y, Y), (LIMIT_X, X)] {
            let bound = r.w(t + field);
            if bound == 1024 {
                continue;
            }
            let clamp = if pos == X || r.w(t + DY) as i16 >= 0 {
                (bound as i16) < r.w(t + pos) as i16
            } else {
                bound as i16 > r.w(t + pos) as i16
            };
            if clamp {
                r.set_l(t + pos, u32::from(bound) << 16);
            }
        }
    }
    if r.w(t + TARGET_X) == 0 {
        if down {
            r.set_w(t + X, (r.w(t + X) & !7).wrapping_add(12));
            r.set_b(t + LEVEL, r.b(t + LEVEL).wrapping_add(1));
        }
        r.set_w(t + X_OFFSET, 8);
        r.set_l(t + HANDLER, 0x90b4e);
    }
    if items::collect(m, p, t) {
        collision::corners(m, p, t);
        finish(m, p, t);
    }
}
/// Routine 0x92f70: mode and direction dispatch for the player's sprite.
pub(super) fn sprite(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let mode = r.w(t + MODE);
    let height = if mode == 0 { 8 } else { r.w(t + X_OFFSET) };
    let dy = r.w(t + DY) as i16;
    let dx = r.w(t + DX) as i16;
    let component = |v: i16| {
        if v == 0 {
            0
        } else if v > 0 {
            2
        } else {
            1
        }
    };
    if mode != 16 {
        m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(mode);
        m.residue.d[1] = component(dy);
    }
    let index = component(dx) * 4 + component(dy);
    let target = if mode == 16 {
        0x9320a
    } else {
        p.l(0x92fe0 + index * 4)
    };
    match target {
        0x93020 => {
            crate::player_turn::walking_sprite(m, p, t);
            return;
        }
        0x9308e | 0x9309c | 0x930aa | 0x930b8 => {
            let r = &mut m.ram;
            r.set_w(
                t + CODE,
                match target {
                    0x9308e => 63,
                    0x9309c => 51,
                    0x930aa => 59,
                    _ => 55,
                },
            );
            r.set_w(t + X_OFFSET, height);
        }
        0x930c6 | 0x93112 | 0x9315e | 0x931b0 => {
            let r = &mut m.ram;
            let code = if r.b(t + BOOST) != 0 {
                match target {
                    0x930c6 => 79,
                    0x93112 => 58,
                    0x9315e => 75,
                    _ => 67,
                }
            } else {
                let pos = r.w(t + if matches!(target, 0x930c6 | 0x93112) {
                    X
                } else {
                    Y
                });
                let index = if r.w(t + EFFECT) == 16 {
                    (pos & 7) >> 1
                } else {
                    (pos & 15) >> 2
                };
                let table = match target {
                    0x930c6 => {
                        if mode == 4 {
                            0x9310e
                        } else {
                            0x9310a
                        }
                    }
                    0x93112 => {
                        if mode == 8 {
                            0x9315a
                        } else {
                            0x93156
                        }
                    }
                    0x9315e => 0x931ac,
                    _ => 0x931fe,
                };
                p.b(table + u32::from(index))
                    .wrapping_add(if matches!(target, 0x9315e | 0x931b0) {
                        match mode {
                            4 => 13,
                            8 => 16,
                            _ => 0,
                        }
                    } else {
                        0
                    })
            };
            if matches!(target, 0x9315e | 0x931b0) && r.b(t + BOOST) == 0 {
                m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(code);
            }
            r.set_b(t + CODE_BYTE, code);
            r.set_w(t + X_OFFSET, height);
        }
        0x9307a | 0x9320a => (),
        _ => panic!("sprite {target:x}"),
    }
    let r = &mut m.ram;
    r.set_b(
        t + PRIORITY_BYTE,
        (r.w(t + X) & 511).wrapping_sub(220) as u8,
    );
}

/// Routine 0x91e88: descending vertical transition.
pub fn slope_down(m: &mut Machine, p: &Program, t: u32) {
    slope_vertical(m, p, t, true);
}
/// Routine 0x9200c: ascending vertical transition.
pub fn slope_up(m: &mut Machine, p: &Program, t: u32) {
    slope_vertical(m, p, t, false);
}

/// Routine 0x91b90: integrate a descending horizontal slope and collect items.
pub fn slope_falling(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(t + PULSE) != 0 {
        transformation::pulse(m, p, t);
    }
    adjust_speed(m, t, false);
    m.ram.set_w(t + MODE, 4);
    m.ram.set_w(STEP_Y, 0);
    m.ram.set_w(STEP_X, 0);
    let mut speed = m
        .ram
        .w(t + SPEED)
        .wrapping_add(if m.ram.w(POWER_TIME) != 0 { 5 } else { 0 });
    if m.ram.w(t + EFFECT) == 4 {
        speed = player_effects::trail(m, p, t, speed);
        if m.halt.is_some() {
            return;
        }
    }
    let dy = m.ram.w(t + DY);
    let dx = m.ram.w(t + DX);
    if dy != 0 {
        m.ram
            .set_w(STEP_Y, ((i32::from((speed ^ dy) as i16) * 31) >> 5) as u16);
    }
    if dx != 0 {
        m.ram.set_w(STEP_X, speed ^ dx);
    }
    let sx = m.ram.w(STEP_X);
    if sx == 0 {
        m.ram.set_w(t + TARGET_X, 0);
    } else {
        let mut x = m
            .ram
            .l(t + X)
            .wrapping_sub((i32::from(sx as i16) << 8) as u32);
        m.residue.d[1] = x.rotate_left(16);
        if (x >> 16) as u16 as i16 >= m.ram.w(t + TARGET_X).wrapping_sub(1) as i16 {
            m.ram.set_w(t + DX, 0);
            x = u32::from(m.ram.w(t + TARGET_X)) << 16;
            m.ram.set_w(t + TARGET_X, 0);
        }
        m.residue.d[5] = x;
        m.ram.set_l(t + X, x);
    }
    let sy = m.ram.w(STEP_Y);
    if sy != 0 {
        let delta = (i32::from(sy as i16) << 8) as u32;
        let mut y = m.ram.l(t + Y).wrapping_add(delta);
        m.residue.d[1] = y.rotate_left(16);
        let target = m.ram.w(t + TARGET_Y);
        if target != 0
            && if delta as i32 >= 0 {
                (y >> 16) as u16 as i16 >= target as i16
            } else {
                (y >> 16) as u16 as i16 <= target as i16
            }
        {
            y = u32::from(target) << 16;
            m.ram.set_w(t + TARGET_Y, 0);
        }
        let current = (y >> 16) as u16;
        let offset = if delta as i32 >= 0 {
            current.wrapping_sub(m.ram.w(t + START_Y))
        } else {
            m.ram.w(t + START_Y).wrapping_sub(current)
        } >> 1;
        let offset = offset.wrapping_add(8);
        m.ram.set_w(t + X_OFFSET, offset);
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(offset);
        m.residue.d[4] = y;
        m.ram.set_l(t + Y, y);
    }
    if m.ram.w(t + TARGET_Y) | m.ram.w(t + TARGET_X) == 0 {
        m.ram.set_w(t + X, m.ram.w(t + X).wrapping_add(8));
        m.ram.set_w(t + X_OFFSET, 8);
        m.ram.set_l(t + HANDLER, 0x90b4e);
    } else if m.ram.w(t + DY) | m.ram.w(t + DX) == 0 {
        m.ram.set_w(
            t + DY,
            if m.ram.b(t + DIRECTION) & 15 == 1 {
                65535
            } else {
                1
            },
        );
    }
    collect_items(m, p, t);
}
