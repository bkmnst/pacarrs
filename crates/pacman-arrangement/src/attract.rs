//! Attract initialization and game-start video transitions (0x858b6..0x85a8e).
//! Video words live in the system globals; task +32 saves the handler and
//! +40 holds the transition delay.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, global};

/// Saved handler while waiting for the video transition.
const RETURN: u32 = 32;
/// Frame delay for the video transition.
const DELAY: u32 = 40;

pub const HANDLERS: &[Native] = &[
    Native::new(0x858b6, init),
    Native::new(0x85914, palettes),
    Native::new(0x85a6c, clear),
    Native::new(0x85a8e, start),
];

/// Routine 0x858b6: initialize the attract video geometry and wait two ticks.
pub fn init(m: &mut Machine, _: &Program, t: u32) {
    for (offset, value) in [
        (106, 0),
        (118, 0),
        (124, 1),
        (126, 0),
        (68, 288),
        (70, 223),
        (128, 1),
        (130, 0),
        (134, 4),
        (136, 4),
        (68, 497),
        (70, 235),
    ] {
        m.ram.set_w(global(offset), value);
    }
    m.ram.set_l(t + RETURN, m.ram.l(t + 28));
    m.ram.set_l(t + 28, 0x85914);
    m.ram.set_w(t + DELAY, 2);
}

/// Routine 0x85914: configure graphics banks and load the attract palettes.
pub fn palettes(m: &mut Machine, p: &Program, t: u32) {
    if !expired(m, t) {
        return;
    }
    for (offset, value) in [(60, 16), (62, 16), (64, 16), (66, 12)] {
        m.ram.set_w(global(offset), value);
    }
    for (offset, value) in [(48, 0x80000), (52, 0xd8000), (56, 0xf4000)] {
        m.ram.set_l(global(offset), value);
    }
    for i in 0..16 {
        m.ram.set_w(global(74 + 2 * i), if i < 8 { 4 } else { 2 });
    }
    for (index, mask, mode) in [
        (352, 15, 0x80000),
        (368, 3840, 0x80004),
        (448, 0xf0f0, 0xc0008),
    ] {
        crate::round_video::palettes(m, p, index, mask, mode);
    }
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | 0xf0f0;
    m.residue.d[2] = 0xc0008;
    for base in [0x409000, 0x406800, 0x406b66] {
        for bank in 0..4 {
            m.ram.set_w(base + bank * 48, 0);
            m.ram.set_b(base + bank * 48 + 2, 0);
        }
    }
    m.ram.set_l(t + RETURN, m.ram.l(t + 28));
    m.ram.set_l(t + 28, 0x85a6c);
    m.ram.set_w(t + DELAY, 2);
}
/// Shared countdown tails at 0x85914 and 0x85a6c; zero restores the saved handler.
fn expired(m: &mut Machine, t: u32) -> bool {
    let left = m.ram.w(t + DELAY).wrapping_sub(1);
    m.ram.set_w(t + DELAY, left);
    if left != 0 {
        return false;
    }
    m.ram.set_l(t + 28, m.ram.l(t + RETURN));
    true
}
/// Routine 0x85a6c: clear both name planes after the video delay.
pub fn clear(m: &mut Machine, _: &Program, t: u32) {
    if !expired(m, t) {
        return;
    }
    crate::vdp::fill_name_plane(m, crate::vdp::Plane::A, 255);
    crate::vdp::fill_name_plane(m, crate::vdp::Plane::B, 255);
    m.ram.set_l(t + 28, 0x85a8e);
}
/// Routine 0x85a8e and inline continuations through 0x86962: build the title.
pub fn start(m: &mut Machine, p: &Program, t: u32) {
    start_with_names(m, p, t, false);
}

/// Optional host presentation policy for routine 0x85a8e.
pub(crate) fn start_with_names(m: &mut Machine, p: &Program, t: u32, fix_names: bool) {
    m.ram.set_w(0x407010, 0x1948);
    m.ram.set_w(crate::root::vars::PHASE, 0xfffe);
    m.ram.set_w(global(132), 0);
    crate::vdp::fill_name_plane(m, crate::vdp::Plane::B, 255);
    if m.ram.w(global(182)) != 0 {
        crate::intermission::transition(m, t);
        return;
    }
    for i in 0..6 {
        text(m, p, 0x87c79 + 3 * i, (3 + i) as u8, 25);
    }
    // 0x85c0a..0x86030: three lettering groups, with two moving copies.
    for (side, position, speed) in [(0, (-84i16) as u16, 896u16), (1, 297, (-896i16) as u16)] {
        for group in 0..3u16 {
            let target = 108 + 64 * group;
            for copy in 0..2u16 {
                if let Some(c) = ncv2_core::system::tasks::spawn(&mut m.ram, t, 3) {
                    m.ram.set_l(c + 28, 0x87b32);
                    for (offset, value) in [
                        (32, position.wrapping_add(64 * group)),
                        (36, (-15i16) as u16),
                        (46, 88 + group),
                        (50, 2),
                        (44, 3),
                        (66, target),
                        (60, speed),
                        (52, if copy == 0 { 65535 } else { 0 }),
                    ] {
                        m.ram.set_w(c + offset, value);
                    }
                    if side == copy {
                        m.ram.set_w(c + 48, 8);
                    }
                }
            }
            if side == 0
                && let Some(c) = ncv2_core::system::tasks::spawn(&mut m.ram, t, 3)
            {
                m.ram.set_l(c + 28, 0x87b72);
                for (offset, value) in [
                    (32, target),
                    (36, (-15i16) as u16),
                    (46, 92 + group),
                    (44, 3),
                    (50, 2),
                    (48, 16),
                    (52, 1),
                ] {
                    m.ram.set_w(c + offset, value);
                }
            }
        }
    }
    for (source, x, y) in [
        (0x87486, 32, 89),
        (0x8749c, 33, 88),
        (0x874b0, 35, 83),
        (0x87bf8, 9, 86),
        (0x87c09, 10, 86),
        (0x87c1a, 11, 86),
        (0x87c2b, 12, 86),
    ] {
        text(m, p, source, x, y);
    }
    for x in [9, 10, 11, 12, 14, 16, 18, 20, 22, 32, 33, 35] {
        text(m, p, 0x87c3c, x, 26);
    }
    for (source, x) in [
        (0x86440, 14),
        (0x8648a, 16),
        (0x864d4, 18),
        (0x8651e, 20),
        (0x86568, 22),
    ] {
        if fix_names && matches!(source, 0x86440 | 0x8651e) {
            crate::vdp::set(m, 1, x);
            crate::vdp::set(m, 0, 89);
            let other = if source == 0x86440 { 0x8651e } else { 0x86440 };
            // Both labels have the same width; preserve nicknames and swap
            // only the quoted proper name from the loaded ROM.
            let bytes: Vec<_> = (source..)
                .map(|a| p.b(a))
                .take_while(|&b| b != crate::vdp::END)
                .collect();
            let name: Vec<_> = (other..)
                .map(|a| p.b(a))
                .take_while(|&b| b != crate::vdp::END)
                .collect();
            let prefix = bytes
                .iter()
                .position(|&b| b == 0x25)
                .expect("quoted ROM name");
            let start = name
                .iter()
                .position(|&b| b == 0x25)
                .expect("quoted ROM name");
            crate::vdp::write_tiles_up(m, bytes[..prefix].iter().chain(&name[start..]).copied());
        } else {
            text(m, p, source, x, 89);
        }
    }
    for (i, (colour, code, variant, frame, name)) in [
        (6, 100, 1, 8, 0x865ee),
        (7, 100, 1, 8, 0x86672),
        (12, 100, 1, 8, 0x866fc),
        (13, 100, 1, 9, 0x86780),
        (15, 180, 65535, 8, 0x86804),
    ]
    .into_iter()
    .enumerate()
    {
        let Some(c) = crate::task::spawn(m, p, t, 3, 0x87976, name) else {
            return;
        };
        for (offset, value) in [
            (46, code),
            (50, colour),
            (44, 1),
            (40, 8),
            (42, 65528),
            (52, 1),
            (58, 640),
            (32, 65528),
            (66, 48),
            (36, (-117i16 - 16 * i as i16) as u16),
            (120, variant),
        ] {
            m.ram.set_w(c + offset, value);
        }
        if i == 2 {
            m.ram.set_w(c + 74, 1);
        }
        m.ram.set_b(c + 79, frame);
    }
    for (handler, name, value) in [(0x87a12, 0x8685c, 9), (0x87a98, 0x868aa, 7)] {
        let Some(c) = crate::task::spawn(m, p, t, 2, handler, name) else {
            return;
        };
        m.ram.set_w(c + 120, value);
        m.ram.set_b(c + 78, 1);
        m.ram.set_b(c + 79, 2);
        if value == 9 {
            m.ram.set_w(c + 122, 3);
            m.ram.set_w(c + 74, 0);
        }
    }
    for (at, index, value) in [(0x406b22, 525, 1064720), (0x406b2a, 573, 2637608)] {
        m.ram.set_w(at, 12);
        m.ram.set_w(at + 2, index);
        m.ram.set_l(at + 4, value);
    }
    m.ram.set_w(global(44), 1);
    for i in 0..16 {
        m.ram.set_b(0x406b00 + i, 128);
    }
    m.ram.set_w(global(212), 1);
    m.ram.set_w(0x406fdc, 240);
    m.ram.set_w(global(200), 0);
    m.ram.set_l(t + 28, 0x86978);
    for offset in [120, 122, 124, 76] {
        m.ram.set_w(t + offset, 0);
    }
    m.ram.set_w(t + 74, 56);
    m.residue.d[6] = (m.residue.d[6] & 0xffff0000) | 425;
    m.residue.d[7] = (m.residue.d[7] & 0xffff0000) | 236;
    crate::intermission::display(m, p, t);
}
/// Inline 0x841ce callers: write upward ROM text, preserving caller registers.
fn text(m: &mut Machine, p: &Program, source: u32, x: u8, y: u8) {
    crate::vdp::set(m, 1, x);
    crate::vdp::set(m, 0, y);
    crate::vdp::write_tiles_up(
        m,
        (source..)
            .map(|a| p.b(a))
            .take_while(|&b| b != crate::vdp::END),
    );
}
