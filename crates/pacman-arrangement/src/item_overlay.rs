//! Item tile overlays (inferred), routines 0x937f8 and 0x9398a.
//! +54 points into the item map, +60/+61 are VDP coordinates, +74 is
//! the initial delay, +58 the retirement countdown. Item records at
//! 0x407a4c are six bytes; bit 7 of their +4 byte marks the overlay.
use crate::{Native, program::Program, vdp};
use ncv2_core::system::{Machine, tasks};
/// Player pointers and linked object chain (inferred).
const PLAYERS: [u32; 2] = [0x406e78, 0x406e7c];
const CHAIN: u32 = 0x406e88;
/// Item record array.
const RECORDS: u32 = 0x407a4c;
/// Task field offsets.
const HANDLER: u32 = 28;
const Y: u32 = 32;
const X: u32 = 36;
const CODE_BYTE: u32 = 47;
const PRIORITY: u32 = 49;
const MAP_POINTER: u32 = 54;
const LIFETIME: u32 = 58;
const TILE_Y: u32 = 60;
const TILE_X: u32 = 61;
const DELAY: u32 = 74;
const NEXT_OBJECT: u32 = 116;

pub const HANDLERS: &[Native] = &[Native::new(0x937f8, update), Native::new(0x9398a, retire)];

/// Routine 0x937f8: retain overlays near objects and retire consumed items.
pub fn update(m: &mut Machine, p: &Program, t: u32) {
    m.residue.d[3] = 0; // MOVEQ at 0x93802.
    let item = m.ram.b(m.ram.l(t + MAP_POINTER));
    m.residue.d[4] = (m.residue.d[4] & 0xffff0000) | u32::from(item);
    let index = u16::from(item).wrapping_sub(1).wrapping_mul(2);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(index);
    let record = RECORDS.wrapping_add_signed(i32::from(index.wrapping_mul(3) as i16));
    if item == 0 {
        clear_record(m, record);
        m.ram.set_w(t + LIFETIME, 3);
        m.ram.set_l(t + HANDLER, 0x9398a);
        retire_at(m, p, t, record);
        return;
    }
    let old_delay = m.ram.w(t + DELAY);
    m.ram.set_w(t + DELAY, old_delay.wrapping_sub(1));
    // BPL after SUBQ uses N alone, including the -32768 overflow case.
    if (old_delay.wrapping_sub(1) as i16) < 0 {
        let mut nearby = 0u16;
        for slot in PLAYERS {
            let other = m.ram.l(slot);
            if other == 0 || !broad_collision(m, t, other, 14, 13) {
                continue;
            }
            nearby = nearby.wrapping_add(u16::from(
                m.ram.b(other + PRIORITY) >= m.ram.b(t + PRIORITY),
            ));
            m.residue.d[3] = u32::from(nearby); // 0x93856/0x93862 and 0x938ac/0x938b8.
            if tight_collision(m, t, other, false) {
                remove(m, t, record);
                return;
            }
        }
        let mut other = m.ram.l(CHAIN);
        while other != 0 {
            if broad_collision(m, t, other, 14, 13) {
                nearby = nearby.wrapping_add(1);
                m.residue.d[3] = u32::from(nearby); // 0x93904.
                if tight_collision(m, t, other, true) {
                    remove(m, t, record);
                    return;
                }
            }
            other = m.ram.l(other + NEXT_OBJECT);
        }
        if nearby == 0 {
            remove(m, t, record);
            return;
        }
    }
    m.ram.set_b(record + 4, m.ram.b(record + 4) | 128);
    vdp::set(m, 0, m.ram.b(t + TILE_Y));
    vdp::set(m, 1, m.ram.b(t + TILE_X));
    let code = m.vdp.read(0);
    m.ram.set_b(t + CODE_BYTE, code);
    m.ram
        .set_b(t + PRIORITY, (m.ram.w(t + X) & 511).wrapping_sub(220) as u8);
}

/// Routine 0x9382e and repeated blocks: unsigned carry-based overlap tests.
fn broad_collision(m: &mut Machine, t: u32, other: u32, ry: u16, rx: u16) -> bool {
    m.residue.d[4] = (m.residue.d[4] & 0xffff0000) | u32::from(m.ram.w(t + Y));
    let dy = m.ram.w(t + Y).wrapping_sub(m.ram.w(other + Y));
    if dy.wrapping_add(ry) >= ry * 2 {
        return false;
    }
    let x = m.ram.w(t + X);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(x);
    x.wrapping_sub(m.ram.w(other + X)).wrapping_add(rx) < rx * 2
}

/// Routine 0x93864 and repeated blocks: narrow removal window.
fn tight_collision(m: &mut Machine, t: u32, other: u32, centered: bool) -> bool {
    let dx = m.ram.w(t + X).wrapping_sub(m.ram.w(other + X));
    m.residue.d[1] =
        (m.residue.d[1] & 0xffff0000) | u32::from(if centered { dx.wrapping_add(2) } else { dx });
    let hit_x = if centered {
        dx.wrapping_add(2) < 4
    } else {
        dx < 4
    };
    if !hit_x {
        return false;
    }
    let dy = m
        .ram
        .w(t + Y)
        .wrapping_sub(m.ram.w(other + Y))
        .wrapping_add(2);
    m.residue.d[4] = (m.residue.d[4] & 0xffff0000) | u32::from(dy);
    dy < 4
}

/// Routine 0x9396a: clear the byte through the current A0 pointer and kill.
fn remove(m: &mut Machine, t: u32, record: u32) {
    clear_record(m, record);
    tasks::kill(&mut m.ram, t).expect("item overlay has no children");
}
/// Routine 0x93976: clear the item's overlay flag.
fn clear_record(m: &mut Machine, record: u32) {
    m.ram.set_b(record + 4, m.ram.b(record + 4) & 127);
}
/// Routine 0x9398a: shared retirement tail; A0 comes from the caller.
fn retire_at(m: &mut Machine, _p: &Program, t: u32, record: u32) {
    for slot in PLAYERS {
        let other = m.ram.l(slot);
        if other != 0 && broad_collision(m, t, other, 10, 10) && tight_collision(m, t, other, false)
        {
            remove(m, t, record);
            return;
        }
    }
    let life = m.ram.w(t + LIFETIME).wrapping_sub(1);
    m.ram.set_w(t + LIFETIME, life);
    if life == 0 {
        tasks::kill(&mut m.ram, t).expect("item overlay has no children");
    }
}

/// Routine 0x9398a: scheduled entry inherits the scheduler's A0 cursor.
pub fn retire(m: &mut Machine, p: &Program, t: u32) {
    let cursor = tasks::vars::OBJECT_LIST + 4 * u32::from(m.ram.w(tasks::vars::OBJECT_COUNT));
    retire_at(m, p, t, cursor);
}
