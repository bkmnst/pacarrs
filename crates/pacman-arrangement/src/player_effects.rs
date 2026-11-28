//! Player effects (inferred), shared routines used by 0x90b4e.
use crate::{program::Program, task};
use ncv2_core::system::Machine;
/// Remaining effect duration in frames (task word).
const DURATION: u32 = 90;
/// Active effect selector (task word).
const EFFECT: u32 = 92;
/// Routine 0x95f10: periodically spawn a trail (inferred), then age the effect.
/// Returns the speed left in D0: at least 376 on successful returning paths.
pub fn trail(m: &mut Machine, p: &Program, t: u32, speed: u16) -> u16 {
    if (speed as i16) < 376 {
        let interval = (10i16 - (m.ram.w(t + DURATION) / 60) as i16).max(3) as u16;
        if m.ram.w(0x406e66) % interval == 0 {
            let Some(c) = task::spawn(m, p, t, 3, 612934, 0x95fb8) else {
                m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x8426a });
                return speed;
            };
            let r = &mut m.ram;
            for f in [32, 36, 60, 62, 50] {
                r.set_w(c + f, r.w(t + f));
            }
            for (f, v) in [
                (74, 0),
                (46, 93),
                (42, 8),
                (40, 8),
                (52, 8),
                (48, 244),
                (44, 1),
                (58, 311),
            ] {
                r.set_w(c + f, v);
            }
        }
    }
    let remaining = m.ram.w(t + DURATION).wrapping_sub(1);
    m.ram.set_w(t + DURATION, remaining);
    if remaining as i16 <= 0 {
        m.ram.set_w(t + EFFECT, 0);
    }
    if (speed as i16) < 376 { 376 } else { speed }
}

/// Routine 0x95b08: spawn four offset effect objects (inferred).
/// D1/D2 supply signed word offsets; D3 supplies the byte at task +78.
pub fn burst(m: &mut Machine, t: u32, y: u16, x: u16, variant: u8) {
    let colour = m.ram.w(t + 50);
    for i in 0..4 {
        let Some(c) = ncv2_core::system::tasks::spawn(&mut m.ram, t, 3) else {
            continue;
        };
        let r = &mut m.ram;
        r.set_l(c + 28, 613412);
        r.set_l(c + 120, 613478 + i * 31);
        r.set_w(c + 32, r.w(t + 32).wrapping_add(y));
        r.set_w(c + 36, r.w(t + 36).wrapping_sub(x));
        r.set_w(c + 50, colour ^ (i as u16 & 1));
        r.set_b(c + 78, variant);
        if i == 0 {
            for (f, v) in [
                (44, 1),
                (46, 21),
                (52, 8),
                (40, 8),
                (42, 8),
                (80, y),
                (82, x),
            ] {
                r.set_w(c + f, v);
            }
        }
    }
}

/// Routine 0x936f0: mark an item and spawn its tile effect (inferred).
/// D0 is a one-based item index; D2 is the tile offset from A2.
/// Returns false with a halted CPU on overflow: RTS consumes saved D0.
pub fn tile_effect(
    m: &mut Machine,
    p: &Program,
    t: u32,
    item: u16,
    offset: u16,
    base: u32,
) -> bool {
    let entry =
        0x407a4cu32.wrapping_add_signed(i32::from(item.wrapping_sub(1).wrapping_mul(6) as i16));
    if m.ram.b(entry + 4) & 128 != 0 {
        return true;
    }
    m.ram.set_b(entry + 4, m.ram.b(entry + 4) | 128);
    let parent = m.ram.l(0x406e6c);
    let Some(c) = task::spawn(m, p, parent, 3, 604152, 0x937dc) else {
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x8426a });
        return false;
    };
    m.ram
        .set_l(c + 54, base.wrapping_add_signed(i32::from(offset as i16)));
    let y = offset & 31;
    crate::vdp::set(m, 0, (y ^ 31) as u8);
    m.ram.set_b(c + 60, (y ^ 31) as u8);
    m.ram.set_w(c + 32, y << 3);
    let x = (offset & 0xffe0) >> 2;
    m.ram.set_w(c + 36, x.wrapping_neg().wrapping_sub(3));
    crate::vdp::set(m, 1, (x >> 3) as u8);
    m.ram.set_b(c + 61, (x >> 3) as u8);
    m.ram.set_w(c + 52, 1);
    let config = m.ram.l(0x406b62);
    m.ram.set_b(
        c + 51,
        if config < 0x400000 {
            p.b(config + 18)
        } else {
            m.ram.b(config + 18)
        },
    );
    let tile = m.vdp.read(0);
    m.ram.set_b(c + 47, tile);
    m.ram.set_w(c + 48, m.ram.w(t + 48).wrapping_sub(1));
    for (f, v) in [(44, 0), (40, 4), (42, 4), (74, 2)] {
        m.ram.set_w(c + f, v);
    }
    true
}
