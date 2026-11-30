//! Animated comparison-scene actor, 0x99458..0x99a66 (roles inferred).
use super::*;
const Y: u32 = 32;
const X: u32 = 36;
const SPEED_Y: u32 = 60;
const SPEED_X: u32 = 62;
const CURSOR: u32 = 74;
const TICK: u32 = 78;
const SCRIPT: u32 = 120;
const WINNER: u32 = 0x406f18;
pub const HANDLERS: &[Native] = &[
    Native::new(0x99458, arrive),
    Native::new(0x994ec, pause),
    Native::new(0x99508, decide),
    Native::new(0x99566, right),
    Native::new(0x995fc, left),
    Native::new(0x995ce, parked),
    Native::new(0x9965c, parked),
    Native::new(0x9968e, parked),
    Native::new(0x99948, word_wave),
    Native::new(0x99966, parked),
    Native::new(0x99968, first_face),
    Native::new(0x999ec, second_face),
    Native::new(0x99a60, follow_scroll),
];
/// Routine 0x3350 and its inline object setup in the comparison scene.
pub(super) fn create(
    m: &mut Machine,
    p: &Program,
    t: u32,
    handler: u32,
    name: Option<u32>,
    fields: &[(u32, u16)],
) -> Option<u32> {
    let Some(c) = tasks::spawn(&mut m.ram, t, 3) else {
        task::overflow(m, p, t);
        return None;
    };
    m.ram.set_l(c + HANDLER, handler);
    if let Some(name) = name {
        for i in 0..8 {
            m.ram.set_b(c + 20 + i, p.b(name + i));
        }
    }
    for &(field, value) in fields {
        m.ram.set_w(c + field, value);
    }
    Some(c)
}
/// Routine 0x99458: decelerate into place, or snap there when skipped.
pub fn arrive(m: &mut Machine, p: &Program, t: u32) {
    if skip(m) {
        for (f, v) in [(Y, 124), (SPEED_Y, 0), (X, (-254i16) as u16), (SPEED_X, 0)] {
            m.ram.set_w(t + f, v);
        }
    } else {
        for (speed, position, target, deceleration) in
            [(SPEED_Y, Y, 124i16, 4), (SPEED_X, X, -254, 2)]
        {
            let value = m.ram.w(t + speed);
            if value as i16 > 0 {
                m.ram.set_w(t + speed, value.wrapping_sub(deceleration));
            }
            let next = m
                .ram
                .l(t + position)
                .wrapping_sub((i32::from(value as i16) as u32) << 8);
            m.ram.set_l(t + position, next);
            if m.ram.w(t + position) as i16 <= target {
                m.ram.set_w(t + position, target as u16);
                m.ram.set_w(t + speed, 0);
            }
        }
        if m.ram.w(t + SPEED_Y).wrapping_add(m.ram.w(t + SPEED_X)) != 0 {
            return;
        }
    }
    m.ram.set_l(t + HANDLER, 0x994ec);
    m.ram.set_w(t + 46, 242);
    m.ram.set_b(t + TICK, 16);
    pause(m, p, t);
}
/// Routine 0x994ec: pause, then begin waiting for the converted totals.
pub fn pause(m: &mut Machine, p: &Program, t: u32) {
    if !tick(m, t) {
        return;
    }
    m.ram.set_l(t + HANDLER, 0x99508);
    m.ram.set_w(t + 46, 236);
    m.ram.set_b(t + TICK, 16);
    decide(m, p, t);
}
fn tick(m: &mut Machine, t: u32) -> bool {
    let old = m.ram.b(t + TICK);
    m.ram.set_b(t + TICK, old.wrapping_sub(1));
    old as i8 <= 1
}
/// Routine 0x99508: compare binary scores and start the corresponding animation.
pub fn decide(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(READY) != 0xf0f0 {
        if tick(m, t) {
            m.ram.set_b(t + TICK, 16);
            m.ram.set_w(global(126), m.ram.w(global(126)) ^ 1);
        }
        return;
    }
    let first = m.ram.l(SCORES) as i32;
    let second = m.ram.l(SCORES + 4) as i32;
    if first == second {
        m.ram.set_w(WINNER, 0x3000);
        m.ram.set_w(WINS + 4, m.ram.w(WINS + 4).wrapping_add(1));
        m.ram.set_w(global(126), 0);
        m.ram.set_w(t + 46, 237);
        word(m, 4, m.ram.w(t + Y));
        words(m, p, t, 2);
        m.ram.set_l(t + HANDLER, 0x9968e);
        m.ram.set_w(t + Y, m.ram.w(t + Y).wrapping_sub(46));
        return;
    }
    let winner = if first > second { 0 } else { 1 };
    m.ram
        .set_w(WINNER, if winner == 0 { 0x1000 } else { 0x2000 });
    m.ram.set_w(
        WINS + winner * 2,
        m.ram.w(WINS + winner * 2).wrapping_add(1),
    );
    m.ram.set_w(global(126), winner as u16);
    m.ram.set_l(t + SCRIPT, 0x99690);
    m.ram.set_b(t + TICK, 0);
    m.ram.set_w(t + CURSOR, 0);
    m.ram
        .set_l(t + HANDLER, if winner == 0 { 0x995fc } else { 0x99566 });
    if winner == 0 {
        left(m, p, t);
    } else {
        right(m, p, t);
    }
}
/// Routine 0x99566: animate the second player's winning jump.
pub fn right(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_w(WINNER, 0x2000);
    celebrate(m, p, t, false);
}
/// Routine 0x995fc: animate the first player's winning jump.
pub fn left(m: &mut Machine, p: &Program, t: u32) {
    celebrate(m, p, t, true);
}
fn celebrate(m: &mut Machine, p: &Program, t: u32, first: bool) {
    let cursor = m.ram.w(t + CURSOR);
    if (10..=37).contains(&(cursor as i16)) {
        let y = m.ram.w(t + Y);
        m.ram.set_w(
            t + Y,
            if first {
                y.wrapping_sub(2)
            } else {
                y.wrapping_add(2)
            },
        );
    }
    m.ram.set_w(t + CURSOR, cursor.wrapping_add(1));
    if !tick(m, t) {
        return;
    }
    let script = m.ram.l(t + SCRIPT);
    let code = p.b(script);
    if code != 0 {
        m.ram.set_b(t + 47, code);
        m.ram.set_b(t + TICK, p.b(script + 1));
        m.ram.set_l(t + SCRIPT, script + 2);
        return;
    }
    m.ram.set_w(global(126), 0);
    m.ram.set_w(t + 46, 237);
    m.ram
        .set_l(t + HANDLER, if first { 0x9965c } else { 0x995ce });
    word(m, 4, m.ram.w(t + Y));
    words(m, p, t, 0);
    word(m, 4, 255u16.wrapping_sub(m.ram.w(t + Y)));
    words(m, p, t, 1);
}
/// Routines 0x996a2/0x99780/0x9985e: allocate the two result-word halves.
fn words(m: &mut Machine, p: &Program, t: u32, kind: usize) {
    let (code, colour, names, handler) = match kind {
        0 => (76, 4, [0x996f8, 0x99762], 0x99948),
        1 => (78, 5, [0x997d6, 0x99840], 0x99966),
        _ => (108, 6, [0x998b4, 0x9991e], 0x99966),
    };
    for (i, name) in names.into_iter().enumerate() {
        let fields = [
            (46, code + i as u16),
            (50, colour),
            (Y, m.residue.d[4] as u16),
            (X, (-216i16) as u16),
            (40, if i == 0 { (-6i16) as u16 } else { 26 }),
            (42, 16),
            (52, 1),
            (44, 2),
        ];
        if create(m, p, t, handler, Some(name), &fields).is_none() {
            return;
        }
    }
    m.ram.set_w(COUNTS, 0x0f0f);
}
/// Routine 0x99948: wave the result lettering with the ROM offset table.
pub fn word_wave(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.w(t + CURSOR);
    word(m, 1, old >> 2);
    m.ram.set_b(t + 43, p.b(0x9993c + u32::from(old >> 2)));
    let next = old.wrapping_add(1);
    m.ram.set_w(t + CURSOR, if next == 48 { 0 } else { next });
}
/// Routine 0x99968: animate the first player portrait for win/loss/draw.
pub fn first_face(m: &mut Machine, p: &Program, t: u32) {
    face(m, p, t, false);
}
/// Routine 0x999ec: animate the second player portrait for win/loss/draw.
pub fn second_face(m: &mut Machine, p: &Program, t: u32) {
    face(m, p, t, true);
}
fn face(m: &mut Machine, p: &Program, t: u32, second: bool) {
    follow_scroll(m, p, t);
    if !tick(m, t) {
        return;
    }
    let cursor = m.ram.w(t + CURSOR);
    let next = cursor.wrapping_add(2);
    word(m, 1, next);
    let winner = m.ram.w(WINNER);
    let own = if second { 0x2000 } else { 0x1000 };
    let other = if second { 0x1000 } else { 0x2000 };
    let (mask, table, index) = if winner == own {
        (6, 0x999dc, cursor)
    } else if winner == other {
        (6, 0x999e4, cursor & 6)
    } else {
        (14, 0x999dc, cursor & 14)
    };
    word(m, 1, next & mask);
    m.ram.set_w(t + CURSOR, next & mask);
    m.ram.set_b(t + 47, p.b(table + u32::from(index)));
    m.ram.set_b(t + TICK, p.b(table + u32::from(index) + 1));
}
/// Routine 0x99a60: follow the scene's scrolling offset.
pub fn follow_scroll(m: &mut Machine, _: &Program, t: u32) {
    m.ram.set_w(t + 42, m.ram.w(SCROLL));
}
/// Routines 0x995ce/0x9965c/0x9968e/0x99966: stationary result objects.
pub fn parked(_: &mut Machine, _: &Program, _: u32) {}
