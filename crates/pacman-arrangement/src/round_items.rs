//! Round item creation (`0xb1c90`, `0xa6682`). Names are inferred;
//! global addresses and object fields follow the original stores.
use crate::{player_effects, program::Program, task};
use ncv2_core::{sound, system::Machine};
/// Routine 0xa6682: create the timed bonus object (inferred).
pub fn bonus(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(0x406ee4) == 23 {
        return;
    }
    if m.ram.b(0x4008c3) & 4 == 0 {
        sound::request(&mut m.ram, &channels(p), 314 | 0x4000);
    }
    let Some(c) = task::spawn(m, p, t, 3, 681786, 0xa6724) else {
        return;
    };
    let r = &mut m.ram;
    r.set_b(c + 47, p.b(0xa666c + u32::from(r.w(0x406fe2))));
    r.set_w(c + 32, r.w(0x406fea));
    r.set_w(c + 36, r.w(0x406fec).wrapping_neg());
    for (f, v) in [
        (50, 1),
        (44, 1),
        (40, 8),
        (42, 8),
        (52, 65535),
        (48, 253),
        (76, 0),
        (74, 600),
    ] {
        r.set_w(c + f, v);
    }
    r.set_l(c + 120, 0);
}
/// Routine 0xb1c90: select an item, create it and its four effects.
pub fn item(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(0x406ee4) == 23 {
        return;
    }
    m.ram.set_w(0x406f34, 1);
    if m.ram.w(0x406f36) == 48 {
        let index = u32::from(m.ram.w(0x406eee) & 30);
        let mut code = p.b(0xb1c44 + index);
        let mut kind = p.b(0xb1c45 + index);
        let round = m.ram.w(0x406ee4);
        if round as i16 >= 3 && (round - 2) % 4 == 0 {
            if code == 77 {
                code = 76;
                kind = 28;
            }
            if code == 156 {
                if m.ram.w(0x406f9e) as i16 <= 0 {
                    code = 79;
                    kind = 16;
                } else {
                    m.ram.set_w(0x406f9e, m.ram.w(0x406f9e).wrapping_sub(1));
                }
            }
        }
        if code == 156 {
            if m.ram.w(0x406f9e) as i16 <= 0 {
                code = 79;
                kind = 16;
            } else {
                m.ram.set_w(0x406f9e, m.ram.w(0x406f9e).wrapping_sub(1));
            }
        }
        m.ram.set_w(0x408086, u16::from(code));
        m.ram.set_w(0x406f36, u16::from(kind));
    } else {
        m.ram.set_w(0x408086, 79);
        let v = m.ram.w(0x406f36).wrapping_sub(32);
        m.ram.set_w(
            0x406f36,
            if (v as i16) < 0 {
                v.wrapping_add(32)
            } else {
                v
            },
        );
    }
    let Some(c) = task::spawn(m, p, t, 3, 728708, 0xb1e18) else {
        return;
    };
    let origin = m.ram.l(0x406ea4);
    let kind = m.ram.w(0x406f36);
    let colour = p.l(0xb1e64 + u32::from(kind));
    let config = m.ram.l(0x406b62);
    let color = p.b(config.wrapping_add_signed(i32::from(colour as i16)));
    let r = &mut m.ram;
    r.set_w(c + 32, p.w(origin));
    r.set_w(c + 36, p.w(origin + 2).wrapping_neg());
    r.set_w(c + 46, r.w(0x408086));
    for (f, v) in [
        (44, if kind == 24 { 1 } else { 2 }),
        (40, if kind == 24 { 8 } else { 16 }),
        (42, if kind == 24 { 9 } else { 17 }),
        (52, 65535),
        (74, 600),
        (124, kind),
        (48, 224),
    ] {
        r.set_w(c + f, v);
    }
    r.set_b(c + 51, color);
    r.set_l(0x4080b2, c);
    if r.b(0x4008c3) & 2 == 0 {
        sound::request(r, &channels(p), 316 | 0x4000);
    }
    player_effects::burst(m, c, 0, 0, 6);
    m.ram.set_w(0x406f36, m.ram.w(0x406f38));
    m.ram.set_w(0x406f38, 0);
}

/// Routine 0x1481e: sound channel lookup table used by the sound helpers.
pub(crate) fn channels(p: &Program) -> sound::SoundChannels {
    sound::SoundChannels::from_table(std::array::from_fn(|i| p.b(0x1481e + i as u32)))
}

/// Routine 0x9079e: draw a packed BCD longword upwards, suppressing leading zeroes.
pub fn digits(m: &mut Machine, score: u32) {
    let mut seen = 0u16;
    for i in 0..8 {
        let digit = ((score >> (28 - 4 * i)) & 15) as u16;
        m.vdp.write(
            0,
            if i < 7 && digit == 0 && seen == 0 {
                255
            } else {
                digit as u8
            },
        );
        if i < 7 {
            seen |= digit;
            let pos = m.vdp.read(4).wrapping_sub(1);
            m.vdp.write(4, pos);
        }
    }
    m.residue.d[1] = u32::from(seen);
}
