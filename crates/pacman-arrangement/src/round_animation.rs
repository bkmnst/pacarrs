//! Tile animation controller (`0x96786`, `0x968e8`). Six-byte tile records
//! start at 0x407a4c. Bit meanings follow the original branches.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};
/// Animation period, divider, cycle clock, and cycle period (task words).
const PERIOD: u32 = 48;
const DIVIDER: u32 = 46;
const CLOCK: u32 = 50;
const CYCLE: u32 = 52;
/// Seven group timers followed by seven trigger bytes.
const TIMERS: u32 = 54;
const TRIGGERS: u32 = 68;
/// Animation stream pointers indexed by group.
const STREAMS: u32 = 82;
/// Record base, stride and global configuration pointer.
const RECORDS: u32 = 0x407a4c;
const CONFIG: u32 = 0x406ea8;
const RESET: u32 = 0x40809e;
pub const HANDLERS: &[Native] = &[Native::new(0x968e8, tick), Native::new(0x96786, init)];
fn byte(m: &Machine, p: &Program, a: u32) -> u8 {
    if a < 0x100000 { p.b(a) } else { m.ram.b(a) }
}
/// Routine 0x96786: initialize streams and upload initial tile codes.
pub fn init(m: &mut Machine, p: &Program, t: u32) {
    m.residue.d[3] = 3; // MOVEQ at 0x968a8, retained by tick.
    m.residue.d[4] = 1;
    m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | 224;
    let config = m.ram.l(CONFIG);
    m.ram.set_w(t + PERIOD, p.w(config));
    m.ram.set_w(t + CYCLE, p.w(config + 2));
    m.ram.set_w(t + DIVIDER, 4);
    m.ram.set_w(t + CLOCK, 0);
    // The original clears +56 twice and leaves +58 untouched.
    for f in [54, 56, 56, 60, 62, 64, 66] {
        m.ram.set_w(t + f, 0);
    }
    let mut index = 0;
    for (i, table) in [0x96ca6, 0x96cc2, 0x96ce2, 0x96ce6].into_iter().enumerate() {
        index = p.w(config + 20 + 2 * i as u32).wrapping_mul(4);
        let stream = p.l(table + u32::from(index));
        m.ram.set_l(t + STREAMS + 4 * i as u32, stream);
        if i == 1 {
            m.ram.set_b(0x406fa2, p.b(stream));
        }
    }
    m.ram.set_l(0x406eb0, p.l(0x96cfa + u32::from(index)));
    for f in [98, 102, 106] {
        m.ram.set_l(t + f, 617742);
    }
    // 0x968aa/0x968ac precede the scan even when tick exits early.
    m.residue.d[4] = 1;
    m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | 224;
    let mut source = RECORDS;
    for _ in 0..250 {
        let value = m.ram.w(source);
        source += 2;
        if value & 0x8000 == 0 {
            let stream = m.ram.l(t + STREAMS + u32::from((value & 224) >> 3));
            let pos = m.ram.l(source) & 0x1f003f00;
            source += 4;
            position(m, pos);
            m.vdp.write(0, byte(m, p, stream));
        }
    }
    m.ram.set_l(t + 28, 0x968e8);
    tick(m, p, t);
}
/// Routine 0x968e8: update seven clocks and one quarter of the tile records.
pub fn tick(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(0x406ee2) {
        8 => return,
        12 => {
            tasks::kill(&mut m.ram, t).expect("animation children");
            return;
        }
        _ => {}
    }
    let divider = m.ram.w(t + DIVIDER).wrapping_sub(1);
    let reset = divider as i16 <= 0;
    m.ram.set_w(RESET, if reset { 65535 } else { 0 });
    m.ram.set_w(
        t + DIVIDER,
        if reset { m.ram.w(t + PERIOD) } else { divider },
    );
    if divider as i16 > 3 {
        return;
    }
    if divider == 3 {
        let clock = m.ram.w(t + CLOCK).wrapping_add(1);
        m.ram.set_w(
            t + CLOCK,
            if clock == m.ram.w(t + CYCLE) {
                0
            } else {
                clock
            },
        );
        for i in 0..7 {
            let a = t + TIMERS + 2 * i;
            let left = m.ram.w(a).wrapping_sub(1);
            m.ram.set_w(a, left);
            if left as i16 <= 0 {
                m.ram.set_b(t + TRIGGERS + i, 1);
                let period = p.w(m.ram.l(CONFIG) + 4 + 2 * i);
                m.ram.set_w(a, (period >> 2) + u16::from(period & 3 != 0));
            }
        }
    }
    // 0x96a68/0x96a6e overwrite both longwords on every scan path.
    // Phase 8/12 and divider > 3 return above without touching them.
    m.residue.d[4] = 1;
    m.residue.d[5] = 224;
    let mut source = RECORDS.wrapping_add_signed(i32::from(
        p.w(0x96a3a + u32::from(divider.wrapping_mul(2))) as i16,
    ));
    let mut stream = m.ram.l(t + STREAMS);
    let mut alternate = false;
    let mut d1 = m.residue.d[1];
    for _ in 0..62 {
        let mut flags = m.ram.b(source);
        if flags & 128 == 0 {
            let kind = m.ram.b(source + 1) & 224;
            let trigger = t + TRIGGERS + u32::from(kind.rotate_left(3));
            if m.ram.b(trigger) != 0 {
                d1 = (d1 & 0xffffff00) | u32::from(m.ram.b(source + 1) & 31);
                flags = (flags | 64) & 224 | (m.ram.b(source + 1) & 31);
                m.ram.set_b(source, flags);
                if flags & 32 == 0 && m.ram.w(t + CLOCK) == 0 {
                    countdown(m, source, flags, &mut d1);
                }
            } else if flags & 64 != 0 && m.ram.w(t + CLOCK) == 0 {
                countdown(m, source, flags, &mut d1);
            }
            if flags & 32 != 0 {
                d1 = m.ram.l(source + 2) & 0x1f003f00;
                position(m, d1);
                let routine = p.l(0x96b12 + u32::from(kind));
                let selected = match routine {
                    0x96bf2 => {
                        if alternate {
                            stream = m.ram.l(t + 82);
                            alternate = false;
                        }
                        stream
                    }
                    0x96c74 => {
                        if !alternate {
                            stream = m.ram.l(t + 86);
                            alternate = true;
                        }
                        stream
                    }
                    0x96c4c => m.ram.l(t + 90),
                    0x96c24 => m.ram.l(t + 94),
                    _ => panic!("animation routine {routine:x}"),
                };
                let offset = m.ram.b(source + 3);
                let value = byte(m, p, selected + u32::from(offset));
                d1 = (d1 & 0xffffff00) | u32::from(value);
                if value == 255 {
                    m.ram.set_b(source, m.ram.b(source) & !32);
                    m.ram.set_b(source + 3, 0);
                    d1 &= 0xffffff00;
                } else {
                    m.vdp.write(0, value);
                    m.ram.set_b(source + 3, offset.wrapping_add(1));
                }
            }
        }
        source += 6;
    }
    m.residue.d[1] = d1;
    // Stream switching at 0x96bfc/0x96c7e changes only bit 16.
    m.residue.d[5] = 224 | (u32::from(alternate) << 16);
    if reset {
        for i in 0..7 {
            m.ram.set_b(t + TRIGGERS + i, 0);
        }
    }
}
/// Routine 0x96a96: countdown uses the old flag byte for the draw decision.
fn countdown(m: &mut Machine, source: u32, flags: u8, d1: &mut u32) {
    *d1 = (*d1 & 0xffff0000) | u32::from(flags & 31);
    if flags & 31 == 0 {
        m.ram.set_b(source, (m.ram.b(source) | 32) & !64);
        m.ram.set_b(source + 3, 0);
    } else {
        m.ram.set_b(source, m.ram.b(source).wrapping_sub(1));
    }
}
/// Routine 0x96ada: the low bytes of each word do not reach the 8-bit port.
fn position(m: &mut Machine, pos: u32) {
    m.vdp.write(5, 0);
    m.vdp.write(4, (pos >> 24) as u8);
    m.vdp.write(5, (pos >> 8) as u8);
    m.vdp.write(5, 1);
    m.vdp.write(4, (pos >> 8) as u8);
}
