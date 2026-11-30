//! Player entry and life display (0x900d4, 0x90314, 0x9042e, 0x95e5a).
//! Task +46 selects the player; +78 holds the life count (inferred).
use crate::{Native, program::Program, task, vdp};
use ncv2_core::system::{Machine, global, tasks};
pub const HANDLERS: &[Native] = &[
    Native::new(0x9042e, spawn_player),
    Native::new(0x90314, erase),
    Native::new(0x900d4, start),
    Native::new(0x95e5a, stop_join_sound),
];

/// Routine 0x95e5a: stop the join sound when its signed word countdown expires.
/// The second player's entry creates this child with task +74 = 114.
pub fn stop_join_sound(m: &mut Machine, p: &Program, t: u32) {
    const COUNTDOWN: u32 = 74;
    let old = m.ram.w(t + COUNTDOWN);
    m.ram.set_w(t + COUNTDOWN, old.wrapping_sub(1));
    // SUBQ/BLE tests signed subtraction including overflow at -32768.
    if old as i16 > 1 {
        return;
    }
    let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
        p.b(0x1481e + i as u32)
    }));
    ncv2_core::sound::stop(&mut m.ram, &channels, 396);
    tasks::kill(&mut m.ram, t).unwrap();
}

/// Routine 0x877c2: clear and redraw the reserve-life tiles.
pub fn lives(m: &mut Machine, _: &Program, t: u32) {
    if m.ram.w(global(182)) != 0 {
        return;
    }
    let second = m.ram.b(t + PLAYER) & 1 != 0;
    for row in [36, 37] {
        vdp::set(m, 0, if second { 130 } else { 152 });
        vdp::set(m, 1, row);
        for _ in 0..6 {
            m.vdp.write(vdp::PORT_NAME, 255);
        }
    }
    let count = m.ram.w(t + LIVES).wrapping_sub(1) as i16;
    if count <= 0 {
        return;
    }
    let count = count.min(5);
    vdp::set(m, 0, if second { 2 } else { 29 });
    vdp::set(m, 1, 36);
    let base = if second { 247 } else { 241 };
    m.vdp.write(vdp::PORT_NAME, base);
    adjust(m, 1);
    m.vdp.write(vdp::PORT_NAME, base + 1);
    for i in 0..count {
        adjust(m, 255);
        m.vdp.write(vdp::PORT_SELECT, 0);
        adjust(m, if second { 1 } else { 255 });
        m.vdp
            .write(vdp::PORT_NAME, base + if i == count - 1 { 4 } else { 2 });
        m.vdp.write(vdp::PORT_SELECT, 1);
        adjust(m, 1);
        m.vdp
            .write(vdp::PORT_NAME, base + if i == count - 1 { 5 } else { 3 });
    }
}
/// Routine 0x877c2 port read/modify/write sequence.
fn adjust(m: &mut Machine, delta: u8) {
    let v = m.vdp.read(vdp::PORT_DATA).wrapping_add(delta);
    m.vdp.write(vdp::PORT_DATA, v);
}
/// Routine 0x84312: eight packed hexadecimal digits, least significant first.
pub fn diagnostic(m: &mut Machine, mut value: u32) {
    m.vdp.write(vdp::PORT_SELECT, 0);
    let pos = m.vdp.read(vdp::PORT_DATA).wrapping_sub(7) | 128;
    vdp::set(m, 0, pos);
    for _ in 0..8 {
        m.vdp.write(vdp::PORT_NAME, (value & 15) as u8);
        value >>= 4;
    }
}
/// Routine 0x9042e, including dispatch targets 0x904a4 and 0x904d4.
pub fn spawn_player(m: &mut Machine, p: &Program, t: u32) {
    lives(m, p, t);
    let player = u32::from(m.ram.b(t + PLAYER));
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | player;
    let index = u32::from(
        m.ram
            .b(PLAYING)
            .wrapping_mul(2)
            .wrapping_add(m.ram.b(PLAYING_SECOND)),
    ) * 4;
    m.residue.d[2] = index;
    if index >= 13 {
        vdp::set(m, 0, 29);
        vdp::set(m, 1, 10);
        diagnostic(m, index);
        return;
    }
    if index == 0 {
        return;
    }
    let source = m.ram.l(POSITIONS) + if index == 12 { 4 + 4 * player } else { 0 };
    let y = if source < 0x100000 {
        p.w(source)
    } else {
        m.ram.w(source)
    };
    let x = if source < 0x100000 {
        p.w(source + 2)
    } else {
        m.ram.w(source + 2)
    };
    m.ram.set_w(SCRATCH_Y, y);
    m.ram.set_w(SCRATCH_X, x);
    let Some(child) = task::spawn(m, p, t, 3, 0x9533c, 0x90610) else {
        return;
    };
    let colour = m.ram.l(COLOURS) + player;
    let colour = if colour < 0x100000 {
        p.b(colour)
    } else {
        m.ram.b(colour)
    };
    let r = &mut m.ram;
    r.set_w(child + 56, 65535);
    r.set_l(t + 72, child);
    r.set_b(child + 54, player as u8);
    r.set_w(child + 32, y);
    r.set_w(child + 36, x.wrapping_neg());
    r.set_w(child + 44, 1);
    r.set_b(child + 51, colour);
    for field in [40, 42, 52] {
        r.set_w(child + field, 8);
    }
    r.set_w(child + 48, 16);
    r.set_b(child + 55, 1);
    if r.b(UNKNOWN_406EEA) != 0 {
        r.set_w(child + 96, 180);
    }
    r.set_w(child + 58, r.w(SPEED));
    r.set_w(child + 80, 1024);
    r.set_w(child + 82, 1024);
    let code = if player == 0 { 60 } else { 52 };
    r.set_w(child + 46, code);
    r.set_w(child + 64, if player == 0 { 257 } else { 771 });
    r.set_w(child + 60, if player == 0 { 65535 } else { 1 });
    r.set_w(child + 62, 0);
    r.set_l(0x406e78 + 4 * player, child);
    r.set_l(0x406e80 + 4 * player, 0);
    r.set_w(child + 100, code);
    r.set_w(child + 106, 8);
    r.set_w(child + 108, 8);
    r.set_w(child + 110, 0);
    r.set_l(child + 112, 0x90b4e);
    r.set_w(child + 126, 0);
    r.set_l(t + HANDLER, 0x906a0);
    m.residue.d[3] = (m.residue.d[3] & 0xffffff00) | (player * 2);
}

/// Routine 0x90314: erase two HUD rows before spawning the player.
pub fn erase(m: &mut Machine, p: &Program, t: u32) {
    let phase = m.ram.w(PHASE) as i16;
    if phase < -1 || phase == 8 {
        return;
    }
    let second = m.ram.b(t + PLAYER) != 0;
    rows(
        m,
        p,
        if second { 9 } else { 29 },
        if second {
            [0x903e6, 0x90424]
        } else {
            [0x90368, 0x903a6]
        },
    );
    spawn_player(m, p, t);
}
/// Routines 0x90334/0x903b2 and 0x90146/0x901c4: inline upward text rows.
fn rows(m: &mut Machine, p: &Program, pos: u8, texts: [u32; 2]) {
    for (row, text) in [2, 3].into_iter().zip(texts) {
        vdp::set(m, 1, row);
        vdp::set(m, 0, pos);
        vdp::write_tiles_up(m, (text..).map(|a| p.b(a)).take_while(|&b| b != vdp::END));
    }
}

/// Routine 0x900d4: consume the player's start request and initialize play.
pub fn start(m: &mut Machine, p: &Program, t: u32) {
    let player = u32::from(m.ram.b(t + PLAYER));
    let phase = m.ram.w(PHASE);
    if phase == 0 || phase == 8 {
        m.ram.set_b(REDRAW + player, 1);
        m.residue.d[1] = REDRAW + player;
    }
    let request = global(218) + 2 * player;
    m.ram.set_w(
        global(222) + 2 * player,
        u16::from(m.ram.w(t + PLAYS) as i16 > 0),
    );
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | player;
    if m.ram.w(global(182)) == 0 && m.ram.w(request) == 0 {
        return;
    }
    m.ram.set_w(global(222) + 2 * player, 0);
    m.ram.set_b(REDRAW + player, 0);
    m.residue.d[6] = REDRAW + player;
    rows(
        m,
        p,
        if player == 0 { 9 } else { 29 },
        if player == 0 {
            [0x901f8, 0x90236]
        } else {
            [0x9017a, 0x901b8]
        },
    );
    for field in [50, 54] {
        m.ram.set_l(t + field, 0);
    }
    for field in [80, 82, 84, 86] {
        m.ram.set_w(t + field, 0);
    }
    let table = m.ram.l(SETTINGS);
    let value = if table < 0x100000 {
        p.l(table)
    } else {
        m.ram.l(table)
    };
    m.ram.set_l(t + 64, value);
    m.ram.set_l(t + 68, table + 4);
    let plays = m.ram.w(t + PLAYS).wrapping_add(1);
    m.ram.set_w(t + PLAYS, plays);
    if m.ram.w(global(182)) == 0 {
        statistics(m, p, plays == 1, player as u16);
    }
    m.ram.set_w(global(218) + 2 * player, 0);
    m.ram.set_w(global(214) + 2 * player, 1);
    m.ram.set_b(PLAYING + player, 1);
    m.ram.set_w(
        t + LIVES,
        if m.ram.w(global(182)) != 0 {
            255
        } else {
            m.ram.w(INITIAL_LIVES)
        },
    );
    m.ram.set_l(t + HANDLER, 0x90314);
    if m.ram.w(PLAYING) == 257 && m.ram.w(ROUND) as i16 > 0 {
        if m.ram.b(global(195)) & 2 == 0 {
            let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
                p.b(0x1481e + i as u32)
            }));
            ncv2_core::sound::request(&mut m.ram, &channels, 0x418c);
        }
        if let Some(child) = ncv2_core::system::tasks::spawn(&mut m.ram, t, 2) {
            m.ram.set_l(child + 28, 0x95e5a);
            m.ram.set_w(child + 74, 114);
        }
    }
    m.ram.set_w(t + 48, 0);
    erase(m, p, t);
}
/// Routines 0x14c8e/0x14cd8 and 0x14db8: queue player and tally events.
/// Specialized to this caller's D0 = 0; its D1 is the player index.
pub(crate) fn statistics(m: &mut Machine, p: &Program, first: bool, player: u16) {
    let game = u16::from(p.b(0x14dde));
    let mut at = m.ram.l(global(1224));
    for value in [
        if first { 3 } else { 4 },
        game * 2 + player.min(1),
        7,
        u16::from(p.b(if first { 0x14dd6 } else { 0x14dda } + u32::from(game))),
        0,
    ] {
        m.ram.set_w(at, value);
        at += 2;
    }
    m.ram.set_w(at, 0);
    m.ram.set_l(global(1224), at);
}

/// Task continuation.
const HANDLER: u32 = 28;

/// Player selector byte in the parent task.
const PLAYER: u32 = 46;

/// Number of starts (inferred).
const PLAYS: u32 = 76;

/// Reserve life count (inferred).
const LIVES: u32 = 78;

/// Game phase word.
const PHASE: u32 = 0x406ee2;

/// Two player-active bytes.
const PLAYING: u32 = 0x406eec;

/// Second player-active byte.
const PLAYING_SECOND: u32 = 0x406eed;

/// Pointer to initial coordinate words.
const POSITIONS: u32 = 0x406ea4;

/// Pointer to player colour bytes.
const COLOURS: u32 = 0x406b62;

/// Per-player credit redraw flags.
const REDRAW: u32 = 0x406f7a;

/// Pointer to starting player settings.
const SETTINGS: u32 = 0x406ede;

/// Shared spawn Y scratch word.
const SCRATCH_Y: u32 = 0x408082;

/// Shared spawn X scratch word.
const SCRATCH_X: u32 = 0x408084;

/// Round number (inferred).
const ROUND: u32 = 0x406ee4;

/// Configured life count (inferred).
const INITIAL_LIVES: u32 = 0x406ee8;

/// Nonzero enables the initial pulse timer.
const UNKNOWN_406EEA: u32 = 0x406eea;

/// Initial speed word (inferred).
const SPEED: u32 = 0x406f4c;
