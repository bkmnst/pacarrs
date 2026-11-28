//! Coins, credits and starting a game (the coin task `0x14172`, spawned
//! by `0x1410c`; helpers `0x143a0`, `0x143cc`, `0x14592`, `0x14664`).
//!
//! The sub CPU counts coins per slot into [`COIN_TOTALS`]; this task turns
//! new coins into credits according to the operator settings (globals
//! `+226..+246`, loaded by the shell), plays the coin chime, and turns a
//! Start press into "player started" flags ([`STARTED`]) when the credits
//! allow.  Names of the settings are inferred from how this task uses them.

use ncv2_audio::shared;

use super::{Machine, global};
use crate::ram::Ram;
use crate::sound::{self, SoundChannels};

/// Coin totals per slot, written by the sub CPU.
pub const COIN_TOTALS: u32 = 0x40_0018;
/// Coin meters (words) driven by the coin task.
pub const COIN_METERS: u32 = 0x40_0020;
/// Bit 4: service coin (adds a service credit).
pub const SUB_STATUS: u32 = 0x40_0003;
/// Per-player credit counts mirrored for the sub CPU.
pub const CREDIT_MIRROR: u32 = 0x40_5456;

/// Sound reset mailbox (`0x14664`): the sub CPU clears the request.
pub const SOUND_RESET: u32 = crate::ram::BASE + shared::RESET as u32;
pub const SOUND_RESET_REQUEST: u16 = shared::RESET_REQUEST;
pub const SOUND_MUTED: u32 = crate::ram::BASE + shared::GAIN_MASK as u32;

pub mod vars {
    use super::global;
    /// Coin chime selection: reset the sound first / plain chime.
    pub const CHIME_RESET: u32 = global(182);
    pub const CHIME_PLAIN: u32 = global(184);
    /// Selected game (0 Pac-Man, 1 Rally-X, 2 Dig Dug — inferred from the
    /// game-select dispatcher) and its mode.
    pub const GAME: u32 = global(190);
    pub const ARRANGEMENT: u32 = global(192);
    pub const GAME_VARIANT: u32 = global(196);
    /// Non-zero: a two-player start is pending (P2 Start counts for both).
    pub const START_MODE: u32 = global(200);
    /// Credits shown per player (bytes, capped at 9).
    pub const CREDITS_SHOWN: [u32; 2] = [global(202), global(204)];
    pub const SERVICE_CREDITS: u32 = global(206);
    pub const CREDITS: u32 = global(208);
    pub const COINS_TOTAL: u32 = global(210);
    /// Non-zero: Start presses are accepted.
    pub const START_ENABLED: u32 = global(212);
    pub const START_BLOCKED: u32 = global(214);
    /// Per player: started this game.
    pub const STARTED: u32 = global(218);
    /// Per player: next start is a continue.
    pub const CONTINUING: u32 = global(222);
    pub const CREDITS_PER_START: u32 = global(226);
    /// Non-zero: a continue costs half (rounded up).
    pub const HALF_PRICE_CONTINUE: u32 = global(228);
    /// Credits per coin, per slot.
    pub const COIN_MULTIPLIER: u32 = global(230);
    /// Every this many coins, add [`BONUS_CREDITS`] (0: never).
    pub const COINS_PER_BONUS: u32 = global(234);
    pub const BONUS_CREDITS: u32 = global(236);
    pub const FREE_PLAY: u32 = global(238);
    /// 0: one credit pool; 1: credits per player.
    pub const CREDIT_MODE: u32 = global(244);
    /// 0: one coin meter; 1: one per slot.
    pub const METER_MODE: u32 = global(246);
    /// Sound muted (read by the sound reset).
    pub const SOUND_OFF: u32 = global(242);
}

use vars::*;

/// Task fields.
mod fields {
    pub const STATE: u32 = 32;
    pub const LAST_TOTALS: u32 = 46;
    pub const POOL: u32 = 40;
    pub const PLAYER_CREDITS: u32 = 42;
    pub const BONUS_COUNT: u32 = 50;
    pub const PLAYER_BONUS_COUNT: u32 = 52;
    pub const INPUTS: u32 = 56;
    pub const START_REQUEST: u32 = 60;
    /// Tentative copies, committed by `0x143a0` when a start succeeds.
    pub const SERVICE_COPY: u32 = 64;
    pub const COPY: u32 = 66;
}

use fields::*;

/// Chime codes (`0x14638`): by `ARRANGEMENT * 3 + GAME`.
const CHIMES: [u16; 6] = [0x0110, 0x001b, 0x0209, 0x0120, 0x0049, 0x0298];
/// Chime codes for game 1, original mode (`0x14644`): by variant and slot.
const GAME1_CHIMES: [u16; 4] = [0x001b, 0x002b, 0x001c, 0x0029];
const RESET_CHIME: u16 = 266;

fn add_w(ram: &mut Ram, address: u32, value: u16) {
    ram.set_w(address, ram.w(address).wrapping_add(value));
}

fn cap(ram: &mut Ram, address: u32, limit: u16) {
    if ram.w(address) >= limit {
        ram.set_w(address, limit);
    }
}

/// Routine `0x14664`: reset the sound program and wait for the sub CPU to
/// acknowledge at reset completion.
pub fn reset_sound(ram: &mut Ram) {
    reset_sound_with_wait(ram, |ram| ram.set_w(SOUND_RESET, 0));
}

pub fn reset_machine_sound(machine: &mut Machine) {
    reset_sound_with_wait(&mut machine.ram, |ram| {
        super::board_sound::wait_live_or_synchronous(
            &mut machine.sound,
            &mut machine.realtime_sound,
            ram,
        );
    });
}

fn reset_sound_with_wait(ram: &mut Ram, wait: impl FnOnce(&mut Ram)) {
    for i in 0..16 {
        ram.set_l(sound::COMMAND_SLOTS + 4 * i, 0);
    }
    sound::reset_mailbox_with_wait(ram, ram.w(SOUND_OFF), wait);
}

/// Routine `0x1410c`: initialize the new coin task and the credit display.
pub(super) fn init_coin_task(ram: &mut Ram, task: u32) {
    ram.set_l(
        task + super::tasks::fields::HANDLER,
        super::handlers::COIN_TASK,
    );
    ram.set_w(SERVICE_CREDITS, 0);
    ram.set_l(COIN_METERS, 0);
    ram.set_l(task + LAST_TOTALS, ram.l(COIN_TOTALS));
    let free_play = ram.w(FREE_PLAY) != 0;
    let shown = if free_play {
        u16::MAX
    } else {
        ram.w(CREDITS_PER_START)
    };
    for address in CREDITS_SHOWN {
        ram.set_w(address, shown);
    }
    if free_play {
        ram.set_w(task + STATE, 1);
        ram.set_w(task + POOL, u16::MAX);
    }
}

/// Routine `0x14592`: the coin chime (`slot`: 1 for a service coin).
fn chime(ram: &mut Ram, channels: &SoundChannels, slot: u16, wait: &mut impl FnMut(&mut Ram)) {
    let code = if ram.w(CHIME_RESET) != 0 {
        reset_sound_with_wait(ram, wait);
        RESET_CHIME
    } else if ram.w(CHIME_PLAIN) != 0 {
        RESET_CHIME
    } else if ram.w(GAME) == 1 && ram.w(ARRANGEMENT) == 0 {
        GAME1_CHIMES[usize::from(ram.w(GAME_VARIANT) * 2 + slot)]
    } else {
        let arrangement = if ram.w(ARRANGEMENT) != 0 { 3 } else { 0 };
        CHIMES[usize::from(arrangement + ram.w(GAME))]
    };
    sound::request(ram, channels, code | 0x4000);
}

/// The coin task (`0x14172`).
///
/// # Panics
/// On a task state, credit mode or meter mode outside the original's jump
/// tables.
pub fn coin_task(machine: &mut Machine, channels: &SoundChannels, task: u32) {
    let ram = &mut machine.ram;
    if ram.w(task + STATE) == 0 {
        // 0x141d8/0x14208: the first accepted slot ends the coin loop.
        if let Some(coins) = [2, 0].into_iter().find_map(|slot| {
            let coins = ram
                .w(COIN_TOTALS + slot)
                .wrapping_sub(ram.w(task + LAST_TOTALS + slot));
            (coins != 0 && coins < 10).then_some(coins)
        }) {
            let bonus = ram.w(COINS_PER_BONUS);
            let value = if bonus == 0 {
                ram.w(METER_MODE).wrapping_mul(4)
            } else {
                // 0x14278/0x1429a, then the threshold load on award.
                let counter = if ram.w(CREDIT_MODE) == 0 {
                    BONUS_COUNT
                } else {
                    PLAYER_BONUS_COUNT
                };
                ram.w(task + counter)
                    .wrapping_add(coins.wrapping_mul(ram.w(COIN_MULTIPLIER)))
                    .min(bonus)
            };
            machine.residue.d[3] = (machine.residue.d[3] & 0xffff0000) | u32::from(value);
        }
    }
    let d1 = &mut machine.residue.d[1];
    match ram.w(task + STATE) {
        0 => {
            let sound = &mut machine.sound;
            let realtime = &mut machine.realtime_sound;
            count_coins(ram, channels, task, d1, &mut |ram| {
                super::board_sound::wait_live_or_synchronous(sound, realtime, ram);
            });
            starts(ram, task, d1);
        }
        1 => starts(ram, task, d1),
        state => panic!("coin task state {state}"),
    }
}

fn count_coins(
    ram: &mut Ram,
    channels: &SoundChannels,
    task: u32,
    d1: &mut u32,
    wait: &mut impl FnMut(&mut Ram),
) {
    if ram.b(SUB_STATUS) & 0x10 != 0 {
        chime(ram, channels, 1, wait);
        add_w(ram, SERVICE_CREDITS, 1);
        cap(ram, SERVICE_CREDITS, 256);
    }
    // Slots 1 then 0.  After counting coins the original reuses the slot
    // index register (`moveq #0,d0`): the loop then ends, and the coins are
    // credited through slot 0's multiplier and counters.
    let mut slot: u16 = 2;
    loop {
        let total = ram.w(COIN_TOTALS + u32::from(slot));
        let last = ram.w(task + LAST_TOTALS + u32::from(slot));
        ram.set_w(task + LAST_TOTALS + u32::from(slot), total);
        let coins = total.wrapping_sub(last);
        *d1 = (*d1 & 0xffff0000) | u32::from(coins);
        if coins != 0 && coins < 10 {
            add_w(ram, COINS_TOTAL, coins);
            match ram.w(METER_MODE) {
                0 => add_w(ram, COIN_METERS, coins),
                1 => add_w(ram, COIN_METERS + u32::from(slot), coins),
                mode => panic!("coin meter mode {mode}"),
            }
            chime(ram, channels, 0, wait);
            slot = 0;
            *d1 = u32::from(coins) * u32::from(ram.w(COIN_MULTIPLIER));
            let credits = *d1 as u16;
            add_w(ram, task + POOL, credits);
            add_w(ram, task + PLAYER_CREDITS, credits);
            let per_bonus = ram.w(COINS_PER_BONUS);
            if per_bonus != 0 {
                let (count, target) = match ram.w(CREDIT_MODE) {
                    0 => (task + BONUS_COUNT, task + POOL),
                    1 => (task + PLAYER_BONUS_COUNT, task + PLAYER_CREDITS),
                    mode => panic!("credit mode {mode}"),
                };
                add_w(ram, count, credits);
                if ram.w(count) >= per_bonus {
                    add_w(ram, target, ram.w(BONUS_CREDITS));
                    ram.set_w(count, ram.w(count).wrapping_sub(per_bonus));
                }
            }
        }
        match slot.checked_sub(2) {
            Some(next) => slot = next,
            None => break,
        }
    }
    for offset in [POOL, PLAYER_CREDITS, PLAYER_CREDITS + 2] {
        cap(ram, task + offset, 256);
    }
    ram.set_w(CREDIT_MIRROR, ram.w(task + PLAYER_CREDITS));
    ram.set_w(CREDIT_MIRROR + 2, ram.w(task + PLAYER_CREDITS + 2));
    ram.set_w(CREDITS, ram.w(task + POOL));
}

/// The fields `0x143a0` commits, in task order from [`SERVICE_COPY`].
const COMMITTED: [(u32, u32); 7] = [
    (SERVICE_COPY, 0),
    (COPY, POOL),
    (COPY + 2, PLAYER_CREDITS),
    (COPY + 4, PLAYER_CREDITS + 2),
    (COPY + 6, BONUS_COUNT),
    (COPY + 8, PLAYER_BONUS_COUNT),
    (COPY + 10, PLAYER_BONUS_COUNT + 2),
];

/// Routine `0x143a0`: commit the tentative credit counts.
fn commit(ram: &mut Ram, task: u32) {
    for (copy, field) in COMMITTED {
        let target = if field == 0 {
            SERVICE_CREDITS
        } else {
            task + field
        };
        ram.set_w(target, ram.w(task + copy));
    }
}

/// Routine `0x143cc`: does player `player` (0 or 1) start now?  Sets the
/// task's start request when Start was pressed and the credits (tentative
/// copies) allow it.
fn try_start(ram: &mut Ram, task: u32, player: u32, d1: &mut u32) {
    let d0 = 2 * player;
    if ram.w(START_ENABLED) == 0
        || ram.b(task + INPUTS + 1 + d0) & 0x80 == 0
        || ram.w(START_BLOCKED + d0) != 0
        || ram.w(STARTED + d0) != 0
    {
        return;
    }
    if ram.w(task + SERVICE_COPY) != 0 {
        ram.set_w(task + SERVICE_COPY, ram.w(task + SERVICE_COPY) - 1);
    } else {
        let mut price = ram.w(CREDITS_PER_START);
        if ram.w(CONTINUING + d0) != 0 && ram.w(HALF_PRICE_CONTINUE) != 0 {
            price = price.div_ceil(2);
        }
        if ram.w(FREE_PLAY) != 0 {
            price = 0;
        }
        *d1 = (*d1 & 0xffff0000) | u32::from(ram.w(CREDIT_MODE).wrapping_mul(4));
        let (credits, bonus) = match ram.w(CREDIT_MODE) {
            0 => (task + COPY, task + COPY + 6),
            1 => (task + COPY + 2 + d0, task + COPY + 8 + d0),
            mode => panic!("credit mode {mode}"),
        };
        *d1 = (*d1 & 0xffff0000) | u32::from(ram.w(credits));
        if ram.w(credits) < price {
            return;
        }
        ram.set_w(credits, ram.w(credits) - price);
        ram.set_w(bonus, 0);
    }
    ram.set_w(task + START_REQUEST + d0, 1);
}

/// Common part (`0x142b8`): start handling and the credit display.
fn starts(ram: &mut Ram, task: u32, d1: &mut u32) {
    ram.set_w(task + INPUTS, ram.w(global(36)));
    ram.set_w(task + INPUTS + 2, ram.w(global(38)));
    ram.set_w(task + SERVICE_COPY, ram.w(SERVICE_CREDITS));
    for (i, field) in [POOL, PLAYER_CREDITS, PLAYER_CREDITS + 2, BONUS_COUNT]
        .into_iter()
        .chain([PLAYER_BONUS_COUNT, PLAYER_BONUS_COUNT + 2])
        .enumerate()
    {
        ram.set_w(task + COPY + 2 * i as u32, ram.w(task + field));
    }
    ram.set_w(task + START_REQUEST, 0);
    ram.set_w(task + START_REQUEST + 2, 0);
    let started = |ram: &mut Ram, players: &[u32]| {
        for &p in players {
            ram.set_w(STARTED + 2 * p, 1);
            ram.set_w(CONTINUING + 2 * p, 0);
        }
    };
    if ram.w(START_MODE) == 0 {
        try_start(ram, task, 1, d1);
        if ram.w(task + START_REQUEST + 2) != 0 {
            started(ram, &[1]);
        }
        try_start(ram, task, 0, d1);
        if ram.w(task + START_REQUEST) != 0 {
            started(ram, &[0]);
        }
        commit(ram, task);
    } else {
        try_start(ram, task, 1, d1);
        if ram.w(task + START_REQUEST + 2) != 0 {
            // P2 Start: also press P1 Start, and start both.
            ram.set_b(task + INPUTS + 1, ram.b(task + INPUTS + 1) | 0x80);
            try_start(ram, task, 0, d1);
            if ram.w(task + START_REQUEST) != 0 {
                started(ram, &[0, 1]);
                commit(ram, task);
                ram.set_w(START_MODE, 0);
            }
        } else {
            try_start(ram, task, 0, d1);
            if ram.w(task + START_REQUEST) != 0 {
                started(ram, &[0]);
                commit(ram, task);
                ram.set_w(START_MODE, 0);
            }
        }
    }
    if ram.w(FREE_PLAY) == 0 {
        let shown = |ram: &Ram, field: u32| ram.w(task + field).min(9) as u8;
        if ram.w(CREDIT_MODE) == 1 {
            *d1 = (*d1 & 0xffff0000) | u32::from(ram.w(task + PLAYER_CREDITS + 2).min(9));
        }
        let values = match ram.w(CREDIT_MODE) {
            0 => [shown(ram, POOL); 2],
            1 => [shown(ram, PLAYER_CREDITS), shown(ram, PLAYER_CREDITS + 2)],
            mode => panic!("credit mode {mode}"),
        };
        ram.set_b(CREDITS_SHOWN[0], values[0]);
        ram.set_b(CREDITS_SHOWN[1], values[1]);
    }
}
