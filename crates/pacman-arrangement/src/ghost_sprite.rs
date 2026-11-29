//! Ghost sprite selection and interaction tails (inferred), 0x8ba1a onward.
use crate::program::Program;
use ncv2_core::system::Machine;
/// Task field +12; parent (inferred).
const PARENT: u32 = 12;
/// Task field +20; ghost kind (inferred).
const GHOST_KIND: u32 = 20;
/// Task field +24; turn target (inferred).
const TURN_TARGET: u32 = 24;
/// Task field +25; turn minimum (inferred).
const TURN_MINIMUM: u32 = 25;
/// Task field +28; handler (inferred).
const HANDLER: u32 = 28;
/// Task field +32; y (inferred).
const Y: u32 = 32;
/// Task field +34; y fraction (inferred).
const Y_FRACTION: u32 = 34;
/// Task field +36; x (inferred).
const X: u32 = 36;
/// Task field +38; x fraction (inferred).
const X_FRACTION: u32 = 38;
/// Task field +40; y offset (inferred).
const Y_OFFSET: u32 = 40;
/// Task field +42; x offset (inferred).
const X_OFFSET: u32 = 42;
/// Task field +44; attributes (inferred).
const ATTRIBUTES: u32 = 44;
/// Task field +46; sprite (inferred).
const SPRITE: u32 = 46;
/// Task field +47; code (inferred).
const CODE: u32 = 47;
/// Task field +48; priority (inferred).
const PRIORITY: u32 = 48;
/// Task field +49; depth (inferred).
const DEPTH: u32 = 49;
/// Task field +50; colour (inferred).
const COLOUR: u32 = 50;
/// Task field +51; colour byte (inferred).
const COLOUR_BYTE: u32 = 51;
/// Task field +54; state (inferred).
const STATE: u32 = 54;
/// Task field +55; hit count (inferred).
const HIT_COUNT: u32 = 55;
/// Task field +56; motion (inferred).
const MOTION: u32 = 56;
/// Task field +58; speed (inferred).
const SPEED: u32 = 58;
/// Task field +60; vector y (inferred).
const VECTOR_Y: u32 = 60;
/// Task field +64; direction (inferred).
const DIRECTION: u32 = 64;
/// Task field +65; previous direction (inferred).
const PREVIOUS_DIRECTION: u32 = 65;
/// Task field +70; field 70 (inferred).
const FIELD_70: u32 = 70;
/// Task field +78; delay (inferred).
const DELAY: u32 = 78;
/// Task field +79; bob frame (inferred).
const BOB_FRAME: u32 = 79;
/// Task field +80; target y (inferred).
const TARGET_Y: u32 = 80;
/// Task field +82; target x (inferred).
const TARGET_X: u32 = 82;
/// Task field +87; extra selector (inferred).
const EXTRA_SELECTOR: u32 = 87;
/// Task field +89; boosted (inferred).
const BOOSTED: u32 = 89;
/// Task field +90; frame (inferred).
const FRAME: u32 = 90;
/// Task field +91; frame delay (inferred).
const FRAME_DELAY: u32 = 91;
/// Task field +95; desired state (inferred).
const DESIRED_STATE: u32 = 95;
/// Task field +96; boost timer (inferred).
const BOOST_TIMER: u32 = 96;
/// Task field +99; search mode (inferred).
const SEARCH_MODE: u32 = 99;
/// Task field +100; reverse (inferred).
const REVERSE: u32 = 100;
/// Task field +101; turn (inferred).
const TURN: u32 = 101;
/// Task field +103; hit (inferred).
const HIT: u32 = 103;
/// Task field +104; distance y (inferred).
const DISTANCE_Y: u32 = 104;
/// Task field +106; distance x (inferred).
const DISTANCE_X: u32 = 106;
/// Task field +108; cache (inferred).
const CACHE: u32 = 108;
/// Task field +112; continuation (inferred).
const CONTINUATION: u32 = 112;
/// Task field +116; next ghost (inferred).
const NEXT_GHOST: u32 = 116;
/// Task field +120; stream (inferred).
const STREAM: u32 = 120;
/// Task field +122; wait (inferred).
const WAIT: u32 = 122;
/// Task field +124; saved handler (inferred).
const SAVED_HANDLER: u32 = 124;
/// Task field +124 on a mirror: source ghost task pointer.
const MIRROR_SOURCE: u32 = 124;
/// Shared RAM at 0x4008c3; meaning unassigned.
const UNKNOWN_4008C3: u32 = 0x4008c3;
/// Shared RAM at 0x400cb2; meaning unassigned.
const UNKNOWN_400CB2: u32 = 0x400cb2;
/// Shared RAM at 0x406b62; meaning unassigned.
const UNKNOWN_406B62: u32 = 0x406b62;
/// Shared RAM at 0x406e67; meaning unassigned.
const UNKNOWN_406E67: u32 = 0x406e67;
/// Shared RAM at 0x406e78; meaning unassigned.
const UNKNOWN_406E78: u32 = 0x406e78;
/// Shared RAM at 0x406e7c; meaning unassigned.
const UNKNOWN_406E7C: u32 = 0x406e7c;
/// Shared RAM at 0x406e80; meaning unassigned.
const UNKNOWN_406E80: u32 = 0x406e80;
/// Shared RAM at 0x406e84; meaning unassigned.
const UNKNOWN_406E84: u32 = 0x406e84;
/// Shared RAM at 0x406e88; meaning unassigned.
const UNKNOWN_406E88: u32 = 0x406e88;
/// Shared RAM at 0x406e8c; meaning unassigned.
const UNKNOWN_406E8C: u32 = 0x406e8c;
/// Shared RAM at 0x406ea0; meaning unassigned.
const UNKNOWN_406EA0: u32 = 0x406ea0;
/// Shared RAM at 0x406ee2; meaning unassigned.
const UNKNOWN_406EE2: u32 = 0x406ee2;
/// Shared RAM at 0x406eec; meaning unassigned.
const UNKNOWN_406EEC: u32 = 0x406eec;
/// Shared RAM at 0x406eee; meaning unassigned.
const UNKNOWN_406EEE: u32 = 0x406eee;
/// Shared RAM at 0x406ef6; meaning unassigned.
const UNKNOWN_406EF6: u32 = 0x406ef6;
/// Shared RAM at 0x406f36; meaning unassigned.
const UNKNOWN_406F36: u32 = 0x406f36;
/// Shared RAM at 0x406f38; meaning unassigned.
const UNKNOWN_406F38: u32 = 0x406f38;
/// Shared RAM at 0x406f3c; meaning unassigned.
const UNKNOWN_406F3C: u32 = 0x406f3c;
/// Shared RAM at 0x406f44; meaning unassigned.
const UNKNOWN_406F44: u32 = 0x406f44;
/// Shared RAM at 0x406f48; meaning unassigned.
const UNKNOWN_406F48: u32 = 0x406f48;
/// Shared RAM at 0x406f4a; meaning unassigned.
const UNKNOWN_406F4A: u32 = 0x406f4a;
/// Shared RAM at 0x406f74; meaning unassigned.
const UNKNOWN_406F74: u32 = 0x406f74;
/// Shared RAM at 0x406f76; meaning unassigned.
const UNKNOWN_406F76: u32 = 0x406f76;
/// Shared RAM at 0x406f90; meaning unassigned.
const UNKNOWN_406F90: u32 = 0x406f90;
/// Shared RAM at 0x406f92; meaning unassigned.
const UNKNOWN_406F92: u32 = 0x406f92;
/// Freeze-item countdown at 0x406f94.
const FREEZE_TIMER: u32 = 0x406f94;
/// Shared RAM at 0x406fde; meaning unassigned.
const UNKNOWN_406FDE: u32 = 0x406fde;
/// Shared RAM at 0x406fe0; meaning unassigned.
const UNKNOWN_406FE0: u32 = 0x406fe0;
/// Shared RAM at 0x4074d2; meaning unassigned.
const UNKNOWN_4074D2: u32 = 0x4074d2;
/// Shared RAM at 0x407a48; meaning unassigned.
const UNKNOWN_407A48: u32 = 0x407a48;
/// Shared RAM at 0x40803a; meaning unassigned.
const UNKNOWN_40803A: u32 = 0x40803a;
/// Shared RAM at 0x40803e; meaning unassigned.
const UNKNOWN_40803E: u32 = 0x40803e;
/// Shared RAM at 0x408052; meaning unassigned.
const UNKNOWN_408052: u32 = 0x408052;
/// Shared RAM at 0x4080a2; meaning unassigned.
const UNKNOWN_4080A2: u32 = 0x4080a2;
/// Shared RAM at 0x4080a6; meaning unassigned.
const UNKNOWN_4080A6: u32 = 0x4080a6;
/// Shared RAM at 0x4080b2; meaning unassigned.
const UNKNOWN_4080B2: u32 = 0x4080b2;
/// Routine 0x8ba1a: update depth and select the ghost's sprite family.
pub fn update(m: &mut Machine, p: &Program, t: u32) {
    m.ram
        .set_b(t + DEPTH, (m.ram.w(t + X) & 511).wrapping_sub(220) as u8);
    display(m, p, t);
}

/// Routine 0x8ba2a: select a sprite family without changing depth.
pub fn display(m: &mut Machine, p: &Program, t: u32) {
    let kind = m.ram.w(t + GHOST_KIND);
    let state = m.ram.b(t + STATE);
    let family = p.l(0x8ba38 + u32::from(kind & 60));
    // The direct entry bypasses family selection while a turn is in flight.
    // That path never reads A4 (the usual sprite-table pointer).
    if family == 0x8bb38 && m.ram.b(t + TURN) != 0 && state != 2 {
        animate(m, p, t, None);
        return;
    }
    let table = match family {
        0x8ba78 => 0x8e62a,
        0x8ba80 => {
            m.ram.set_b(UNKNOWN_406F4A, state);
            let no_players = m
                .ram
                .l(UNKNOWN_406E78)
                .wrapping_add(m.ram.l(UNKNOWN_406E7C))
                == 0;
            let offset = if no_players && (state == 0 || state == 3) {
                m.ram.set_b(t + STATE, 4);
                7
            } else {
                6
            };
            m.ram.set_b(
                t + COLOUR_BYTE,
                read_byte(m, p, m.ram.l(UNKNOWN_406B62) + offset),
            );
            0x8e64a
        }
        0x8bac8 => {
            if state == 2 {
                0x8e62a
            } else {
                0x8e672
            }
        }
        0x8badc => {
            if state == 2 {
                0x8e62a
            } else {
                0x8e692
            }
        }
        0x8baf0 => {
            if state == 2 {
                0x8e62a
            } else {
                0x8e6b2
            }
        }
        0x8bb04 => {
            if state == 2 {
                0x8e62a
            } else {
                0x8e6d2
            }
        }
        other => panic!(
            "unsupported ghost family {other:x} (kind={kind}, state={state}, turn={})",
            m.ram.b(t + TURN)
        ),
    };
    animate(m, p, t, Some(table));
}
/// Routines 0x8ba8c/0x8be78: read a configuration byte from ROM or RAM.
pub(crate) fn read_byte(m: &Machine, p: &Program, a: u32) -> u8 {
    if a < 0x100000 { p.b(a) } else { m.ram.b(a) }
}
/// Routine 0x8bb38: rotate or walk within the selected sprite family.
fn animate(m: &mut Machine, p: &Program, t: u32, table: Option<u32>) {
    let r = &mut m.ram;
    let turning = r.b(t + TURN);
    // 0x8bb38 writes only the byte; EXT.W at 0x8bc7a is frame-gated.
    m.residue.d[3] = (m.residue.d[3] & 0xffffff00) | u32::from(turning);
    if turning != 0 && r.b(t + STATE) != 2 {
        if r.b(UNKNOWN_406E67) & 1 != 0 {
            m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(turning as i8 as i16 as u16);
            let code = r.w(t + SPRITE);
            let bank = code & 240;
            let mut frame = (code ^ bank).wrapping_add(turning as i8 as i16 as u16);
            if frame as i16 > 11 {
                frame = 0;
            } else if (frame as i16) < i16::from(r.b(t + TURN_MINIMUM)) {
                frame = 11;
            }
            if frame as u8 == r.b(t + TURN_TARGET) {
                for f in [100, 101, 102] {
                    r.set_b(t + f, 0);
                }
            }
            r.set_w(t + SPRITE, frame | bank);
            m.residue.d[4] = (m.residue.d[4] & 0xffff0000) | u32::from(r.b(t + TURN_TARGET));
            m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(frame | bank);
        }
    } else {
        if turning != 0 {
            r.set_b(t + TURN, 0);
        }
        let direction = r.b(t + DIRECTION);
        let previous = r.b(t + PREVIOUS_DIRECTION);
        if r.w(t + MOTION) != 0 || direction == previous {
            if r.w(t + MOTION) != 0 {
                r.set_b(t + PREVIOUS_DIRECTION, direction);
            } else {
                bob(r, t, p, &mut m.residue.d[5]);
            }
            let mut state = r.b(t + STATE);
            if r.w(UNKNOWN_406FDE) as i16 > 0 && state != 2 {
                state = 1;
                m.residue.d[1] = 0;
            }
            m.residue.d[5] = (m.residue.d[5] & 0xffffff00) | u32::from(state);
            let table = table.expect("walking ghost requires a sprite table");
            let offset = p.w(table + u32::from(state) * 8 + u32::from(direction) * 2);
            let frames = table.wrapping_add_signed(i32::from(offset as i16));
            let old = r.b(t + FRAME_DELAY);
            r.set_b(t + FRAME_DELAY, old.wrapping_sub(1));
            if old as i8 <= 1 {
                r.set_b(
                    t + FRAME_DELAY,
                    if state == 0 {
                        p.b(0x8bc41 + u32::from(r.w(t + GHOST_KIND)))
                    } else if state == 1 {
                        3
                    } else {
                        8
                    },
                );
                let frame = r.b(t + FRAME).wrapping_add(1);
                r.set_b(t + FRAME, frame);
                let mut index = frame & 3;
                if r.w(t + GHOST_KIND) == 0 && state == 0 {
                    index = 0;
                    m.residue.d[1] = 0;
                }
                if r.b(t + STATE) == 2 {
                    index = 0;
                }
                m.residue.d[5] =
                    (m.residue.d[5] & 0xffffff00) | if r.b(t + STATE) == 2 { 0 } else { 255 };
                r.set_b(t + CODE, p.b(frames + u32::from(index)));
                m.residue.d[5] =
                    (m.residue.d[5] & 0xffffff00) | if r.b(t + STATE) != 2 { 255 } else { 0 };
                m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(index);
            } else {
                m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | (u32::from(state) * 8);
            }
        } else {
            let mut frames = p.l(0x8bcc6 + u32::from(direction) * 16 + u32::from(previous) * 4);
            let mut kind = r.w(t + GHOST_KIND);
            let state = r.b(t + STATE);
            let mut residue = u16::from(previous) * 4;
            if kind as i16 <= 16 {
                residue = (residue & 0xff00) | u16::from(state);
                if state != 0 {
                    residue = state as i8 as i16 as u16;
                    m.residue.d[7] = 64 * u32::from(residue);
                    frames = frames.wrapping_add(u32::from(state) * 64);
                }
                if kind as i16 >= 16 {
                    frames = frames.wrapping_add(p.l(0x8bd06 + u32::from(kind)));
                }
            } else if state == 1 {
                frames += 832;
            } else {
                if state == 2 {
                    kind = kind.wrapping_sub(32);
                    frames = frames.wrapping_add(128);
                    residue = 2;
                    m.residue.d[7] = 128;
                }
                if kind as i16 >= 16 {
                    frames = frames.wrapping_add(p.l(0x8bd06 + u32::from(kind)));
                }
            }
            m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(residue);
            let mut distance = if r.w(t + TARGET_Y) != 1024 {
                let d = r.w(t + Y).wrapping_sub(r.w(t + TARGET_Y));
                if d as i16 >= 0 { !d } else { d }
            } else {
                let d = r.w(t + X).wrapping_sub(r.w(t + TARGET_X));
                if d as i16 >= 0 { d.wrapping_neg() } else { d }
            };
            distance &= 7;
            if distance == 0 {
                r.set_b(t + FRAME_DELAY, 4);
                r.set_b(t + FRAME, 0);
            }
            r.set_b(t + CODE, p.b(frames + u32::from(distance)));
            bob(r, t, p, &mut m.residue.d[5]);
        }
    }
    interactions(m, p, t);
}
/// Routines 0x8bb6c/0x8bdc0: vertical sprite offset animation.
fn bob(r: &mut ncv2_core::Ram, t: u32, p: &Program, d5: &mut u32) {
    let state = r.b(t + STATE);
    *d5 = (*d5 & 0xffffff00) | u32::from(state);
    if state == 0 || state >= 3 {
        let frame = r.b(t + BOB_FRAME).wrapping_add(1);
        r.set_b(t + BOB_FRAME, frame);
        let index = if state == 0 {
            frame & 30
        } else {
            (frame & 60) >> 1
        };
        *d5 = u32::from(index);
        r.set_w(
            t + X_OFFSET,
            p.w(0x8bb18 + u32::from(index))
                .wrapping_add(if r.w(t + ATTRIBUTES) == 2 { 16 } else { 0 }),
        );
    }
}
/// Routine 0x8be1c: apply shared ghost interactions.
pub(crate) fn interactions(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(UNKNOWN_406EE2) == 20 {
        return;
    }
    if m.ram.w(t + GHOST_KIND) == 16 {
        m.ram.set_b(t + STATE, m.ram.b(UNKNOWN_406F4A));
    }
    if m.ram.w(FREEZE_TIMER) as i16 > 0 {
        special(m, p, t);
    }
    if m.ram.b(t + EXTRA_SELECTOR) != 0 {
        let index = m.ram.b(t + EXTRA_SELECTOR) as i8 as i16;
        m.ram.set_w(t + SPRITE, (m.ram.w(t + SPRITE) & 15) + 176);
        if m.ram
            .l(0x406fccu32.wrapping_add_signed(i32::from(index) - 4))
            == 0
        {
            vanish(m, p, t);
            return;
        }
    }
    contacts(m, p, t);
}

/// Routine 0x8bec2: collect nearby tile effects, then check player contacts.
pub(crate) fn contacts(m: &mut Machine, p: &Program, t: u32) {
    let offset = ((m.ram.w(t + X).wrapping_neg().wrapping_add(4) & 0xfff8) << 2)
        .wrapping_add(m.ram.w(t + Y) >> 3)
        .wrapping_add(32);
    for delta in [0, 1, 65535] {
        let at = offset.wrapping_add(delta);
        let item = m
            .ram
            .b(UNKNOWN_4074D2.wrapping_add_signed(i32::from(at as i16)));
        if item != 0
            && !crate::player_effects::tile_effect(m, p, t, u16::from(item), at, UNKNOWN_4074D2)
        {
            return;
        }
    }
    if m.ram.w(UNKNOWN_406EE2) == 8 {
        m.ram.set_l(t + SAVED_HANDLER, m.ram.l(t + HANDLER));
        m.ram.set_l(t + HANDLER, 0x89832);
    }
    if m.ram.w(UNKNOWN_407A48) as i16 <= 0 {
        return;
    }
    for slot in [
        UNKNOWN_406E78,
        UNKNOWN_406E7C,
        UNKNOWN_406E80,
        UNKNOWN_406E84,
    ] {
        if m.ram.b(t + STATE) == 2 {
            break;
        }
        let player = m.ram.l(slot);
        if player != 0 {
            collide(m, p, t, player);
        }
    }
}

/// Routine 0x8e476: select the special-mode sprite geometry.
pub fn special(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    if r.b(t + STATE) == 2 {
        return;
    }
    if r.w(t + GHOST_KIND) as i16 <= 16 && r.w(t + ATTRIBUTES) == 1 {
        r.set_w(t + X_OFFSET, r.w(t + X_OFFSET).wrapping_add(16));
        r.set_w(t + Y_OFFSET, 16);
    }
    if r.w(t + ATTRIBUTES) != 0 {
        r.set_w(t + SPRITE, 108);
        r.set_w(t + ATTRIBUTES, 2);
        let a = r.l(UNKNOWN_406B62) + 6;
        r.set_b(t + COLOUR_BYTE, if a < 0x100000 { p.b(a) } else { r.b(a) });
    } else {
        r.set_w(t + Y_OFFSET, 4);
        r.set_w(t + X_OFFSET, 8);
        r.set_w(t + COLOUR, 0);
    }
}
/// Routine 0x89850: leave the maze and remove the task after passing X=-326.
pub fn depart(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_l(t + HANDLER, 0x89858);
    m.ram.set_l(
        t + X,
        m.ram
            .l(t + X)
            .wrapping_sub(u32::from(m.ram.w(t + SPEED)) << 8),
    );
    m.ram.set_w(t + SPEED, m.ram.w(t + SPEED).wrapping_add(32));
    if m.ram.w(t + X) as i16 <= -326 {
        remove(m, p, t);
    }
}
/// Routine 0x89874: remove a task and its descendants.
fn remove(m: &mut Machine, p: &Program, t: u32) {
    ncv2_core::system::tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    ncv2_core::system::tasks::kill(&mut m.ram, t).unwrap();
}
/// Routine 0x146b4: issue the caller's gated sound request.
pub fn sound(m: &mut Machine, p: &Program, code: u16, bit: u8) {
    if m.ram.b(UNKNOWN_4008C3) & (1 << bit) != 0 {
        return;
    }
    let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
        p.b(0x1481e + i as u32)
    }));
    ncv2_core::sound::request(&mut m.ram, &channels, code | 0x4000);
}
/// Routine 0x8e4ce: construct the vanishing sprite (inferred).
fn vanish(m: &mut Machine, p: &Program, t: u32) {
    let parent = m.ram.l(t + PARENT);
    let Some(c) = crate::task::spawn(m, p, parent, 3, 0x8e568, 0x8e54e) else {
        return;
    };
    for f in [32, 36, 48] {
        m.ram.set_w(c + f, m.ram.w(t + f));
    }
    let colour = read_byte(m, p, m.ram.l(UNKNOWN_406B62) + 5);
    m.ram.set_b(c + COLOUR_BYTE, colour);
    for (f, v) in [
        (44, 2),
        (52, 65535),
        (40, 16),
        (42, 16),
        (46, 240),
        (120, 245),
    ] {
        m.ram.set_w(c + f, v);
    }
    m.ram.set_b(c + DELAY, 4);
    vanish_step(m, p, t);
}
/// Routine 0x8c7a0: change to the expanding disappearance sprite.
fn vanish_step(m: &mut Machine, p: &Program, t: u32) {
    for (f, v) in [(46, 80), (50, 0), (44, 0), (40, 4)] {
        m.ram.set_w(t + f, v);
    }
    m.ram.set_l(t + HANDLER, 0x8c7be);
    if m.ram.w(UNKNOWN_406EE2) == 8 {
        return;
    }
    if m.ram.w(UNKNOWN_406EE2) == 12 {
        depart(m, p, t);
        return;
    }
    m.ram
        .set_w(t + X_OFFSET, m.ram.w(t + X_OFFSET).wrapping_add(2));
    let delta = m.ram.w(UNKNOWN_400CB2);
    let y = m.ram.w(t + Y);
    m.ram.set_w(
        t + Y,
        if (delta as i16) < 0 {
            y.wrapping_sub(delta & 3)
        } else {
            y.wrapping_add(delta & 3)
        },
    );
    if m.ram.w(t + X).wrapping_add(m.ram.w(t + X_OFFSET)) as i16 > -8 {
        m.ram.set_l(UNKNOWN_406EA0, 0);
        unlink(m, t);
        remove(m, p, t);
    }
}
/// Routine 0x8c81c: unlink the current object from the ghost chain.
pub(crate) fn unlink(m: &mut Machine, t: u32) {
    let next = m.ram.l(t + NEXT_GHOST);
    let mut prev = m.ram.l(UNKNOWN_406E88);
    if prev == t {
        m.ram.set_l(UNKNOWN_406E88, next);
        if next == 0 {
            m.ram.set_l(UNKNOWN_406E8C, 0);
        }
        return;
    }
    loop {
        let n = m.ram.l(prev + NEXT_GHOST);
        if n == 0 {
            return;
        }
        if n == t {
            break;
        }
        prev = n;
    }
    m.ram.set_l(prev + NEXT_GHOST, next);
    if next == 0 {
        m.ram.set_l(UNKNOWN_406E8C, prev);
    }
}
/// Routine 0x8bf2c: test player and ghost collision rectangles.
fn collide(m: &mut Machine, p: &Program, t: u32, player: u32) {
    let r = &mut m.ram;
    if r.w(player + X_OFFSET) as i16 > 17 {
        return;
    }
    m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(r.b(player + FIELD_70));
    let radius = if r.b(t + STATE) == 1 || r.w(t + GHOST_KIND) == 16 {
        7
    } else if r.b(player + BOOSTED) != 0 {
        9
    } else {
        4
    };
    let mut dy = r.w(t + Y).wrapping_sub(r.w(player + Y));
    let ry = if radius == 4 && r.w(t + MOTION) == 20 {
        dy = dy.wrapping_sub(r.w(t + VECTOR_Y).wrapping_mul(2));
        6
    } else {
        radius
    };
    if dy.wrapping_add(ry) >= ry * 2 {
        return;
    }
    let mut dx = r
        .w(t + X)
        .wrapping_add(r.w(t + X_OFFSET))
        .wrapping_sub(r.w(player + X))
        .wrapping_sub(r.w(player + X_OFFSET));
    if r.w(t + ATTRIBUTES) == 2 {
        dx = dx.wrapping_sub(16);
    }
    if r.b(t + DIRECTION) & 1 == 0 {
        dx = dx.wrapping_add(1);
    }
    if dx.wrapping_add(radius) >= radius * 2 {
        return;
    }
    if r.b(t + STATE) == 1
        || (r.w(t + GHOST_KIND) == 16 && r.b(t + STATE) != 2)
        || r.w(FREEZE_TIMER) != 0
    {
        eaten(m, p, t, player);
        return;
    }
    if r.w(player + BOOST_TIMER) != 0 {
        if r.b(player + BOOSTED) != 0 {
            hit_boost(m, p, t, player);
        }
        return;
    }
    if r.w(player + MOTION) == 16 {
        return;
    }
    let count = r.b(player + HIT_COUNT).wrapping_sub(1);
    r.set_b(player + HIT_COUNT, count);
    if count != 0 {
        return;
    }
    if r.w(t + GHOST_KIND) == 32 {
        if r.w(t + MOTION) == 20 {
            r.set_w(t + MOTION, 0);
        }
        r.set_w(t + Y_OFFSET, 16);
    }
    if r.b(player + BOOSTED) != 0 {
        r.set_b(player + HIT_COUNT, 1);
        hit_boost(m, p, t, player);
        return;
    }
    let code = if r.w(UNKNOWN_406EEC) == 257 {
        let selector = if r.b(player + STATE) == 0 {
            255
        } else {
            r.b(player + STATE)
        };
        m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(selector);
        0x100
            | u16::from(113u8.wrapping_add(if r.b(player + STATE) == 0 {
                255
            } else {
                r.b(player + STATE)
            }))
    } else {
        369
    };
    sound(m, p, code, 1);
    let r = &mut m.ram;
    if r.w(UNKNOWN_408052) != 0 {
        r.set_b(player + HIT_COUNT, r.b(player + HIT_COUNT).wrapping_add(1));
        return;
    }
    if r.l(player + HANDLER) == 0x909b4 {
        return;
    }
    r.set_l(player + CONTINUATION, r.l(player + HANDLER));
    r.set_l(player + HANDLER, 0x93a26);
    r.set_w(t + PRIORITY, r.w(player + PRIORITY).wrapping_sub(1));
    // 0x8c0c4..0x8c10e: a mirror pauses its source, retaining its own
    // handler and copied animation state. +124 is its source task pointer.
    let paused = if r.w(t + GHOST_KIND) == 48 {
        r.l(t + MIRROR_SOURCE)
    } else {
        t
    };
    r.set_l(paused + HANDLER, 0x8c114);
    r.set_w(paused + WAIT, 40);
    reset_distance(r, paused);
}
/// Routine 0x891e8: reset cached path distances.
fn reset_distance(r: &mut ncv2_core::Ram, t: u32) {
    r.set_w(t + DISTANCE_Y, 0);
    r.set_w(t + DISTANCE_X, 32767);
    r.set_l(t + CACHE, 0);
    r.set_w(t + CONTINUATION, 0);
}
/// Routine 0x8c86e: react to a boosted player (inferred).
fn hit_boost(m: &mut Machine, p: &Program, t: u32, player: u32) {
    let old = m.ram.l(t + HANDLER);
    if old != 0x8ca06 {
        let mut parent = m.ram.l(player + PARENT);
        if m.ram.b(player + HIT_COUNT) as i8 >= 112 {
            parent = m.ram.l(parent + PARENT);
        }
        crate::player_movement::award_score(m, p, parent, 16);
        sound(m, p, 372, 1);
        let r = &mut m.ram;
        r.set_w(t + Y_FRACTION, old as u16);
        r.set_w(t + X_FRACTION, (old >> 16) as u16);
        r.set_l(t + HANDLER, 0x8ca06);
        r.set_b(t + MOTION, 255);
        r.set_b(
            t + STREAM,
            if r.w(UNKNOWN_406EEE) as i16 >= 0 {
                1
            } else {
                255
            },
        );
        r.set_b(t + BOB_FRAME, 0);
        let Some(c) = crate::task::spawn(m, p, t, 3, 0x8c9c6, 0x8c97c) else {
            return;
        };
        let r = &mut m.ram;
        for f in [32, 36] {
            r.set_w(c + f, r.w(t + f));
        }
        for (f, v) in [(40, 8), (42, 24), (52, 1), (46, 139), (120, 139), (44, 1)] {
            r.set_w(c + f, v);
        }
        r.set_b(c + DELAY, 3);
        r.set_b(c + BOB_FRAME, 0);
        let colour = read_byte(m, p, m.ram.l(UNKNOWN_406B62)) ^ (m.ram.w(UNKNOWN_406EEE) & 1) as u8;
        m.ram.set_b(c + COLOUR_BYTE, colour);
        m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(colour);
    }
    if old != 0x8ca06 && m.ram.w(t + GHOST_KIND) as i16 >= 32 {
        let sprite = m.ram.w(t + SPRITE);
        let frame = sprite & 31;
        let mut bank = sprite ^ frame;
        if frame as i16 > 11 {
            bank |= 4;
            m.ram.set_w(t + SPRITE, bank);
            m.ram.set_w(t + Y_OFFSET, 16);
        }
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(bank);
    }
    m.ram.set_b(t + DELAY, 1);
    m.ram.set_b(t + HIT, 1);
}
/// Routine 0x8c148: award a caught ghost and select its returning state.
fn eaten(m: &mut Machine, p: &Program, t: u32, player: u32) {
    m.ram.set_w(UNKNOWN_406FDE, 30);
    let special = m.ram.w(FREEZE_TIMER) != 0;
    let combined = m.ram.w(t + GHOST_KIND) as i16 >= 32;
    let mut code = if special {
        305
    } else if combined {
        311
    } else {
        308
    };
    if !special && m.ram.w(UNKNOWN_406EEC) == 257 {
        code = (code & 0xff00)
            | u16::from((code as u8).wrapping_add(if m.ram.b(player + STATE) == 0 {
                255
            } else {
                m.ram.b(player + STATE)
            }));
    }
    sound(m, p, code, 2);
    let r = &mut m.ram;
    if r.w(t + ATTRIBUTES) == 2 {
        r.set_w(t + X_OFFSET, r.w(t + X_OFFSET).wrapping_sub(16));
    }
    r.set_b(t + CODE, p.b(0x8c144 + u32::from(r.b(t + DIRECTION) & 3)));
    for (f, v) in [(44, 0), (40, 4), (50, 0), (58, 496)] {
        r.set_w(t + f, v);
    }
    r.set_b(t + STATE, 2);
    if r.w(t + MOTION) as i16 > 8 {
        r.set_w(t + MOTION, 0);
    }
    reset_distance(r, t);
    let dy = r.w(UNKNOWN_406F74).wrapping_sub(r.w(t + Y)) as i16 as i32;
    let dx = r.w(UNKNOWN_406F76).wrapping_sub(r.w(t + X)) as i16 as i32;
    let squared = dx.wrapping_mul(dx) as u32;
    m.residue.d[1] = squared;
    r.set_w(
        t + DISTANCE_X,
        ((dy.wrapping_mul(dy) as u32).wrapping_add(squared) as u16) >> 6,
    );
    r.set_b(t + REVERSE, 0);
    r.set_b(t + SEARCH_MODE, 3);
    r.set_w(UNKNOWN_406FE0, r.w(UNKNOWN_406FE0).wrapping_add(1));
    let mut parent = r.l(player + PARENT);
    if r.b(player + HIT_COUNT) as i8 >= 112 {
        parent = r.l(parent + PARENT);
    }
    r.set_w(parent + TARGET_Y, r.w(parent + TARGET_Y).wrapping_add(1));
    let streak = r.w(UNKNOWN_406FE0) as i16;
    let index = (streak.min(6) as u16).wrapping_mul(4);
    // The score lookup replaces D5.w; the cap uses MOVEQ and clears D5's high word.
    let high = if streak > 6 {
        0
    } else {
        m.residue.d[5] & 0xffff0000
    };
    m.residue.d[5] = high | u32::from(index);
    let points = if special {
        r.set_w(UNKNOWN_406FE0, r.w(UNKNOWN_406FE0).wrapping_sub(1));
        4096
    } else {
        u32::from(p.w(0x8c58e + u32::from(index)))
    };
    crate::player_movement::award_score(m, p, parent, points);
    if combined {
        m.ram.set_w(
            parent + TARGET_Y,
            m.ram.w(parent + TARGET_Y).wrapping_add(1),
        );
        crate::player_movement::award_score(m, p, parent, points);
    }
    let r = &mut m.ram;
    let remaining = r.w(UNKNOWN_406F3C).wrapping_sub(1);
    r.set_w(UNKNOWN_406F3C, remaining);
    if remaining as i16 <= 0 {
        let at = if r.w(UNKNOWN_406F36) != 0 {
            UNKNOWN_406F38
        } else {
            UNKNOWN_406F36
        };
        let kind = r.w(t + GHOST_KIND);
        r.set_w(
            at,
            if combined {
                kind
            } else {
                kind.wrapping_add(32)
            },
        );
    }
    if r.b(player + BOOSTED) == 0 {
        let count = r.w(UNKNOWN_406FE0).wrapping_add(u16::from(combined));
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(count);
        if (count as i16) >= (r.w(UNKNOWN_406F44) as i16) || r.w(UNKNOWN_406F90) as i16 <= 30 {
            r.set_w(player + SPEED, 128);
        } else {
            r.set_w(player + SPEED, 1);
        }
    }
    if special {
        r.set_l(UNKNOWN_40803A, r.l(player + Y));
        r.set_l(UNKNOWN_40803E, r.l(player + X));
        let parent = r.l(t + PARENT);
        let frame = p.b(0xa6aa6 + u32::from((4096u16.rotate_left(5)) & 30));
        for (offset, code, name) in [
            (65535, frame, 0xa695a),
            (5, 109, 0xa69dc),
            (9, 109, 0xa6a5e),
        ] {
            if !score_sprite(m, p, parent, code, offset, name) {
                return;
            }
        }
        if m.ram.w(t + GHOST_KIND) == 16 {
            vanish_step(m, p, t);
        } else {
            m.ram.set_l(t + SAVED_HANDLER, m.ram.l(t + HANDLER));
            m.ram.set_l(t + HANDLER, 0x8c63c);
            m.ram.set_b(t + STATE, 2);
            m.ram.set_w(t + ATTRIBUTES, 0);
            update(m, p, t);
        }
        return;
    }
    r.set_l(UNKNOWN_4080B2, player);
    r.set_w(UNKNOWN_40803A, r.w(t + Y));
    let y = if combined {
        (r.w(UNKNOWN_40803A) as i16).clamp(32, 228) as u16
    } else {
        r.w(UNKNOWN_40803A)
    };
    r.set_w(UNKNOWN_40803A, y);
    let Some(first) = score_sprite_at(m, p, t, p.b(0x8c591 + u32::from(index)), 8, 0x8c3be, y)
    else {
        return;
    };
    m.ram.set_l(UNKNOWN_4080A2, first);
    let Some(second) = score_sprite_at(m, p, t, p.b(0x8c590 + u32::from(index)), 0, 0x8c444, y)
    else {
        return;
    };
    m.ram.set_l(UNKNOWN_4080A6, second);
    if combined {
        for glyph in [first, second] {
            m.ram
                .set_w(glyph + Y_OFFSET, m.ram.w(glyph + Y_OFFSET).wrapping_sub(12));
        }
        for (code, offset, name) in [(94, 3, 0x8c4e6), (95, 10, 0x8c566)] {
            if score_sprite_at(m, p, t, code, offset, name, y).is_none() {
                return;
            }
        }
        m.ram
            .set_w(UNKNOWN_406FE0, m.ram.w(UNKNOWN_406FE0).wrapping_add(1));
    }
    if m.ram.w(t + GHOST_KIND) == 16 {
        fifth_caught(m, p, t);
    } else {
        update(m, p, t);
    }
}
/// Routine 0xa68ee: spawn one of the three fixed 1000-point glyphs.
pub(crate) fn score_sprite(
    m: &mut Machine,
    p: &Program,
    parent: u32,
    code: u8,
    offset: u16,
    name: u32,
) -> bool {
    let y = m.ram.w(UNKNOWN_40803A);
    score_sprite_at(m, p, parent, code, offset, name, y).is_some()
}
/// Routines 0x8c34c/0xa68ee: common score glyph initializer.
fn score_sprite_at(
    m: &mut Machine,
    p: &Program,
    parent: u32,
    code: u8,
    offset: u16,
    name: u32,
    y: u16,
) -> Option<u32> {
    let c = crate::task::spawn(m, p, parent, 3, 0x8cac8, name)?;
    let r = &mut m.ram;
    r.set_b(c + CODE, code);
    r.set_w(c + Y, y);
    r.set_w(
        c + X,
        r.w(if name >= 0xa0000 {
            UNKNOWN_40803E
        } else {
            parent + X
        }),
    );
    for (f, v) in [
        (40, offset),
        (42, 4),
        (52, 1),
        (74, 60),
        (76, 4),
        (120, 65535),
        (124, 1),
    ] {
        r.set_w(c + f, v);
    }
    r.set_b(c + DELAY, 40);
    Some(c)
}
/// Routine 0x8c6a6: the fifth ghost makes the remaining ghosts vulnerable.
fn fifth_caught(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_w(UNKNOWN_406F48, 65535);
    let player = r.l(UNKNOWN_4080B2);
    r.set_w(player + BOOST_TIMER, 1);
    let mut count = 1u16;
    let mut code = 349;
    let mut ghost = r.l(UNKNOWN_406E88);
    while ghost != 0 {
        let kind = r.w(ghost + GHOST_KIND);
        if kind != 16 && r.b(ghost + STATE) != 1 && r.b(ghost + STATE) != 2 {
            count = count.wrapping_add(1);
            r.set_b(ghost + DESIRED_STATE, 1);
            if r.b(ghost + HIT_COUNT) != 255 {
                r.set_b(ghost + REVERSE, 1);
                reset_distance(r, ghost);
            }
            if kind as i16 >= 32 {
                count = count.wrapping_add(1);
                code = 351;
            }
        }
        ghost = r.l(ghost + NEXT_GHOST);
    }
    r.set_w(UNKNOWN_406F44, count);
    m.residue.d[5] = u32::from(count);
    if r.w(UNKNOWN_406F90) == 0 {
        r.set_w(UNKNOWN_406EF6, code);
        r.set_w(UNKNOWN_406FE0, 1);
        r.set_w(UNKNOWN_406F90, r.w(UNKNOWN_406F92));
        sound(m, p, code, 0);
    }
    let colour = read_byte(m, p, m.ram.l(UNKNOWN_406B62) + 6) as i8 as i32;
    let base = 0x406b00u32.wrapping_add_signed(colour);
    m.ram.set_b(base, 255);
    m.ram.set_b(base + 16, 128);
    vanish_step(m, p, t);
}

/// Routine 0x8c63c: save the eaten ghost's current frame while the freeze lasts.
pub fn frozen_eyes_begin(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_b(t + SPRITE, m.ram.b(t + CODE));
    m.ram.set_l(t + HANDLER, 0x8c64a);
    frozen_eyes(m, p, t);
}
/// Routine 0x8c64a: cycle the frozen ghost, bob, then resume its saved handler.
pub fn frozen_eyes(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(crate::root::vars::FRAMES) & 1 == 0 {
        let sprite = m.ram.w(t + SPRITE);
        let mut index = ((sprite & 15) + 1) & 15;
        if index == 0 {
            index = 4;
            m.residue.d[1] = 4;
        } else {
            m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(index);
        }
        m.ram.set_b(t + CODE, ((sprite & !15) | index) as u8);
    }
    let phase = m.ram.b(t + BOB_FRAME).wrapping_add(1);
    m.ram.set_b(t + BOB_FRAME, phase);
    m.residue.d[5] = u32::from(phase & 30);
    m.ram
        .set_w(t + X_OFFSET, p.w(0x8bb18 + u32::from(phase & 30)));
    if m.ram.w(FREEZE_TIMER) == 0 {
        m.ram.set_w(t + SPRITE, u16::from(m.ram.b(t + SPRITE)));
        m.ram.set_l(t + HANDLER, m.ram.l(t + SAVED_HANDLER));
    }
}
