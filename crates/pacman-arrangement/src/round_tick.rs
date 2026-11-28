//! Round controller (`0x97350`): palette animation, item timers and
//! completion. Variable meanings are inferred from their use.
use crate::{Native, palette, program::Program, round_items, task, vdp};
use ncv2_core::{
    sound,
    system::{Machine, global},
};
/// Round task's elapsed clock, sound latch and completion clock.
const CLOCK: u32 = 48;
const SOUND: u32 = 50;
const SOUND_DELAY: u32 = 56;
const END_CLOCK: u32 = 58;
pub const HANDLERS: &[Native] = &[Native::new(0x97350, tick), Native::new(0xa7034, idle)];
/// Routine 0x97350: advance one round controller tick.
pub fn tick(m: &mut Machine, p: &Program, t: u32) {
    let phase = m.ram.w(0x406ee2);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(phase);
    if phase == 8 {
        return;
    }
    let frame = m.ram.w(0x406e66);
    if frame.wrapping_add(1) & 1 == 0 {
        let source = 0x97392 + u32::from(frame & 6) * 2;
        for i in 0..3 {
            m.ram.set_b(0x40681b + i, p.b(source + i));
        }
        m.ram.set_b(0x406b00, 255);
    }
    let level = p.b(0x97348 + u32::from(frame & 7));
    palette::transform(&mut m.ram, level, 7, 0x406863, 0x409063, false);
    palette::transform(&mut m.ram, level, 5, 0x406be4, 0x40687e, false);
    m.ram.set_b(0x406b02, 255);
    let mut best = m.ram.l(0x40814a);
    for a in [0x406e70, 0x406e74] {
        let score = m.ram.l(m.ram.l(a) + 50);
        if (score as i32) > (best as i32) {
            best = score;
        }
    }
    m.ram.set_l(0x40814a, best);
    vdp::set(m, 1, 3);
    vdp::set(m, 0, 19);
    round_items::digits(m, best);
    let channels = round_items::channels(p);
    let timer = m.ram.w(0x406f90);
    if timer as i16 > 0 {
        let left = timer.wrapping_sub(1);
        m.ram.set_w(0x406f90, left);
        if left == 0 {
            let code = m.ram.w(0x406ef6);
            sound::stop(&mut m.ram, &channels, code);
            m.ram.set_w(0x406fe0, 0);
        } else if (left as i16) < (m.ram.w(0x406f92).wrapping_sub(5) as i16)
            && left > 6
            && left & 3 == 0
        {
            let code = m.ram.w(0x406ef6);
            if sound::channel_state(&m.ram, &channels, code) & 0x8000 == 0
                && m.ram.b(global(195)) & 1 == 0
            {
                sound::request(&mut m.ram, &channels, code | 0x4000);
            }
        }
        if left < 144 && left & 15 == 0 {
            let value = if left == 0 { 16 } else { left };
            for (f, c, a, b) in [(6, 0x406ec0, 0x8e9f, 0x8d1f), (7, 0x406ec2, 0x961f, 0x8d4f)] {
                let group = p.b(m.ram.l(0x406b62) + f);
                m.residue.d[3] = (m.residue.d[3] & 0xffffff00) | u32::from(group); // 0x974d8/0x9753a.
                m.ram.set_w(
                    global(72),
                    m.ram.w(global(72)) | (1u16.wrapping_shl(u32::from(group))),
                );
                let target = 0x409003 + u32::from(m.ram.w(c));
                let source = if value & 16 == 0 { a } else { b };
                for i in 0..21 {
                    m.ram.set_b(target + i, p.b(source + i));
                }
            }
        } else if left == 144 || left > 144 && left & 7 == 0 {
            let group = p.b(m.ram.l(0x406b62) + 6);
            m.residue.d[3] = (m.residue.d[3] & 0xffffff00) | u32::from(group); // 0x975b2.
            m.ram.set_w(
                global(72),
                m.ram.w(global(72)) | 1u16.wrapping_shl(u32::from(group)),
            );
            let offset = u32::from(m.ram.w(0x406ec0));
            palette::transform(
                &mut m.ram,
                p.b(0x975de + u32::from((left >> 3) & 15)),
                8,
                0x406800 + offset,
                0x409000 + offset,
                false,
            );
        }
    }
    if m.ram.w(t + SOUND) as i16 >= 0 {
        if m.ram.w(t + SOUND_DELAY) as i16 >= 0 {
            let delay = m.ram.w(t + SOUND_DELAY).wrapping_sub(1);
            m.ram.set_w(t + SOUND_DELAY, delay);
            if (delay as i16) < 0 {
                m.ram.set_b(t + SOUND, m.ram.b(t + SOUND) | 128);
                m.ram.set_b(0x406eea, 1);
                let code = m.ram.w(0x406ef2);
                if m.ram.b(global(195)) & 1 == 0 {
                    sound::request(&mut m.ram, &channels, code | 0x4000);
                }
            }
        } else if sound::channel_state(&m.ram, &channels, m.ram.w(t + SOUND)) & 0x8000 == 0 {
            m.ram.set_w(t + SOUND_DELAY, 20);
        }
    }
    if m.ram.w(0x406f90) as i16 <= 0 {
        if m.ram.w(0x406f42) as i16 > 0 {
            dec(m, 0x406f42);
        } else if m.ram.w(0x406f3c) as i16 <= 0 {
            let kind = m.ram.w(0x406f36);
            if kind != 0
                && (!(kind == 36 || kind == 48) || m.ram.w(0x406f40) == 0 && m.ram.w(0x406f94) == 0)
                && m.ram.w(0x406f34) == 0
            {
                round_items::item(m, p, t);
                m.ram.set_w(0x406f3e, m.ram.w(0x406f3e).wrapping_add(2));
                let delta = p.w(0xb1c64 + u32::from(m.ram.w(0x406f3e)));
                m.ram.set_w(0x406f3c, m.ram.w(0x406f3c).wrapping_add(delta));
                if m.ram.w(0x406f3c) as i16 > 0 {
                    m.ram.set_w(0x406f36, 0);
                    m.ram.set_w(0x406f38, 0);
                } else if m.ram.w(0x406f36) == 0 {
                    m.ram.set_w(0x406f36, (m.ram.w(0x406eee) & 12) + 32);
                    m.ram.set_w(0x406f38, 0);
                }
                m.ram.set_w(0x406f42, 180);
            }
        }
    }
    let random = m.ram.w(0x406eee).wrapping_mul(5).wrapping_add(1);
    let index = m.ram.w(t + CLOCK).wrapping_mul(2) & 8190;
    let next =
        (random & 0xff00) | u16::from((random as u8).wrapping_add(p.b(0x99a95 + u32::from(index))));
    m.ram.set_w(0x406eee, next);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(index);
    // 0xa7034 is a bare RTS.
    let mut obj = m.ram.l(0x406e88);
    let mut count = 0;
    let mut active = 0;
    let had = obj != 0;
    while obj != 0 {
        count += u16::from(m.ram.b(obj + 54) == 1);
        active += u16::from(m.ram.w(obj + 44) != 0);
        obj = m.ram.l(obj + 116);
    }
    if had {
        if (count == 0 || active == 0)
            && m.ram.w(0x406f90) as i16 > 1
            && (m.ram.w(0x406f92).wrapping_sub(54) as i16) > m.ram.w(0x406f90) as i16
        {
            m.ram.set_w(0x406f90, 1);
        }
        if active == 0 && (m.ram.w(0x406f94) as i16) > 1 && (m.ram.w(0x406f94) as i16) < 420 {
            m.ram.set_w(0x406f94, 1);
        }
    }
    m.residue.d[5] = (m.residue.d[5] & 0xffffff00) | u32::from(m.ram.b(0x406eea));
    if m.ram.b(0x406eea) == 0 {
        return;
    }
    dec(m, 0x406ff2);
    if m.ram.w(0x407a48) as i16 <= m.ram.w(0x406fe4) as i16 && m.ram.w(0x406ff2) as i16 <= 0 {
        round_items::bonus(m, p, t);
        let value = m.ram.w(0x406fe6);
        if value == m.ram.w(0x406fe4) {
            m.ram.set_w(0x406fe4, (-123i16) as u16);
        } else {
            m.ram.set_w(0x406fe4, value);
            m.ram.set_w(0x406ff2, 900);
        }
    }
    if m.ram.w(0x406fde) as i16 > 0 {
        if m.ram.w(0x406f90) as i16 <= 0 {
            m.ram.set_w(0x406fde, m.ram.w(0x406f90));
        } else {
            dec(m, 0x406fde);
        }
    }
    dec(m, 0x406fdc);
    if m.ram.w(0x406f90) as i16 <= 0 {
        m.ram.set_w(t + CLOCK, m.ram.w(t + CLOCK).saturating_add(1));
    }
    m.ram.set_w(0x406ef0, m.ram.w(0x406ef0).saturating_add(1));
    m.ram.set_b(0x406f7c, 0);
    m.ram.set_b(0x406f7d, 0);
    let eaten = m.ram.w(0x407a4a).wrapping_sub(m.ram.w(0x407a48)) as u8;
    for (flag, threshold) in [(0x406f7e, 0x406f98), (0x406f7f, 0x406f99)] {
        if m.ram.b(flag) != 0 {
            m.ram.set_b(
                flag,
                if (eaten as i8) >= (m.ram.b(threshold) as i8) {
                    0
                } else {
                    m.ram.b(flag).wrapping_sub(1)
                },
            );
            break;
        }
    }
    match m.ram.w(0x406f82) {
        4 if m.ram.w(0x406f46) != 0 => {
            dec(m, 0x406f84);
            if m.ram.w(0x406f84) == 0 {
                m.ram.set_w(0x406f82, 8);
            }
        }
        12 => {
            dec(m, 0x406f86);
            if m.ram.w(0x406f86) == 0 {
                m.ram.set_w(0x406f82, 16);
                m.ram.set_b(0x406f80, 0);
            }
        }
        _ => {}
    }
    if m.ram.w(0x406f90) as i16 <= 0 {
        let time = m.ram.w(0x406f8a);
        if (time as i16) < 0 {
            m.ram.set_b(0x406f89, 1);
        } else if (time as i16) <= m.ram.w(t + CLOCK) as i16 {
            let a = m.ram.l(0x406f8c);
            m.ram.set_w(0x406f8a, p.w(a));
            m.ram.set_l(0x406f8c, a + 2);
            dec(m, 0x406f96);
            let expired = m.ram.w(0x406f96) as i16 <= 0;
            if expired {
                m.ram.set_w(0x406f96, 0);
            }
            m.ram.set_b(0x406f89, m.ram.b(0x406f89) ^ 1);
            for i in if expired { 1..4 } else { 0..4 } {
                let ghost = m.ram.l(0x406e90 + 4 * i);
                if m.ram.b(ghost + 55) != 255 {
                    m.ram.set_b(ghost + 100, 1);
                }
            }
        }
    }
    if m.ram.w(0x407a48) != 0 {
        return;
    }
    complete(m, p, t);
}
/// Routine 0x979d6: wait for players, then spawn the completion controller.
fn complete(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(t + END_CLOCK) == 0 {
        m.ram.set_w(t + END_CLOCK, m.ram.w(t + CLOCK));
    }
    let mut obj = m.ram.l(0x406e88);
    while obj != 0 {
        m.ram.set_w(obj + 58, 0);
        m.ram.set_w(obj + 56, 0);
        obj = m.ram.l(obj + 116);
    }
    let mut busy = 0;
    for i in 0..2 {
        if m.ram.b(0x406eec + i) != 0 {
            let player = m.ram.l(0x406e78 + 4 * i);
            m.residue.d[1] = player;
            if player == 0 {
                busy += 1;
            } else {
                if m.ram.w(player + 56) != 0 {
                    busy += 1;
                } else {
                    m.ram.set_l(player + 28, 592358);
                }
                m.ram.set_b(player + 55, 127);
                m.ram.set_w(player + 96, 120);
            }
        }
    }
    if m.ram.w(0x406f94) as i16 > 1 {
        m.ram.set_w(0x406f94, 1);
        busy += 1;
    }
    if m.ram.w(0x406fc6) != 0 {
        busy += 1;
    }
    if (m.ram.w(t + CLOCK).wrapping_sub(m.ram.w(t + END_CLOCK)) as i16) < 420 && busy != 0 {
        return;
    }
    m.ram.set_w(0x406ee2, 4);
    m.ram.set_w(global(212), 0);
    let parent = m.ram.l(t + 12);
    let Some(c) = task::spawn(m, p, parent, 2, 622940, 0x97ade) else {
        return;
    };
    m.ram.set_l(t + 42, c);
    m.ram.set_l(c + 42, t);
    let channels = round_items::channels(p);
    for code in [349, 351, 345, 332, 333, 335, m.ram.w(0x406ef2)] {
        sound::stop(&mut m.ram, &channels, code);
    }
    if m.ram.b(global(195)) & 1 == 0 {
        sound::request(&mut m.ram, &channels, 391 | 0x4000);
    }
    m.ram.set_b(0x406eea, 0);
    m.ram.set_l(t + 32, m.ram.l(t + 28));
    m.ram.set_l(t + 28, 621486);
    m.ram.set_w(t + 40, 6);
}
/// Routine 0x97350 and its local blocks: wrapping timer decrement.
fn dec(m: &mut Machine, a: u32) {
    m.ram.set_w(a, m.ram.w(a).wrapping_sub(1));
}

/// Routine 0xa7034: the original is a bare RTS, also scheduled as a task.
pub fn idle(_m: &mut Machine, _p: &Program, _t: u32) {}
