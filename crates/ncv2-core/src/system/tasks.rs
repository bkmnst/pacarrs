//! Cooperative tasks (routines `0x32ce`, `0x3350`, `0x33f4`, `0x344c`,
//! `0x34a2`, `0x265e`).
//!
//! 128 blocks of 128 bytes at [`BLOCKS`].  Block 0 is the root task.  Active
//! tasks form a doubly linked list in run order; spawning links the child
//! right after its parent (so it runs later in the same frame).  Free
//! blocks form a FIFO: spawn takes the head, kill appends at the tail and
//! leaves the killed block's `next` link intact, so the scheduler walking
//! past a task that killed itself continues with its old successor.
//!
//! Block layout:
//!
//! | offset | size | meaning |
//! |-------:|-----:|---------|
//! | 0      | word | block index (set once at init) |
//! | 2      | word | kind: 0 free, 1 plain task, 3 object (drawn as a sprite) |
//! | 4      | long | previous block |
//! | 8      | long | next block |
//! | 12     | long | parent |
//! | 16     | word | number of live children |
//! | 20     | 8 B  | name (blank-filled; unused by the code examined) |
//! | 28     | long | handler (original routine address) |
//! | 32..128|      | task locals (object fields: see `system::sprites`) |

use super::{Machine, Tasks, global, store_l};
use crate::ram::Ram;

pub const BLOCKS: u32 = 0x40_0d00;
pub const BLOCK_SIZE: u32 = 128;
pub const BLOCK_COUNT: u32 = 128;
/// Spawning fails once this many tasks are live.
pub const MAX_LIVE: u16 = 127;

pub mod fields {
    pub const INDEX: u32 = 0;
    pub const KIND: u32 = 2;
    pub const PREV: u32 = 4;
    pub const NEXT: u32 = 8;
    pub const PARENT: u32 = 12;
    pub const CHILDREN: u32 = 16;
    pub const NAME: u32 = 20;
    pub const HANDLER: u32 = 28;
    pub const LOCALS: u32 = 32;
}

pub mod kind {
    pub const FREE: u16 = 0;
    pub const TASK: u16 = 1;
    pub const GAME_ROOT: u16 = 2;
    pub const OBJECT: u16 = 3;
}

pub mod vars {
    use super::super::global;
    /// Non-zero: hooks and the frame counter at `+10` are suspended.
    pub const PAUSED: u32 = global(830);
    /// Non-zero: task handlers run with interrupts enabled.
    pub const INTERRUPTIBLE: u32 = global(836);
    pub const ROOT: u32 = global(840);
    pub const FREE_HEAD: u32 = global(844);
    pub const FREE_TAIL: u32 = global(848);
    pub const UNKNOWN_852: u32 = global(852);
    pub const LIVE: u32 = global(856);
    /// Minus the number of live objects (decremented per object spawned).
    pub const OBJECT_BALANCE: u32 = global(858);
    /// Objects collected by the last scheduler pass, listed at
    /// [`OBJECT_LIST`].
    pub const OBJECT_COUNT: u32 = global(860);
    pub const OBJECT_LIST: u32 = 0x40_4d00;
    /// Counters incremented once per scheduler pass (the second one only
    /// while not paused).
    pub const PASSES: u32 = global(8);
    pub const UNPAUSED_PASSES: u32 = global(10);
}

use fields::*;
use vars::*;

/// Original root task handler (`0x26c0`), installed by [`init`].
pub const ROOT_HANDLER: u32 = 0x26c0;

/// Routine `0x32ce`: link all blocks into the free list and make block 0
/// the root task (handler [`ROOT_HANDLER`], set by `0x26b6`).
pub fn init(ram: &mut Ram) {
    for i in 0..BLOCK_COUNT {
        let block = BLOCKS + i * BLOCK_SIZE;
        ram.set_w(block + INDEX, i as u16);
        ram.set_w(block + KIND, kind::FREE);
        ram.set_l(block + NEXT, block + BLOCK_SIZE);
        ram.set_l(block + PREV, block.wrapping_sub(BLOCK_SIZE));
    }
    let last = BLOCKS + (BLOCK_COUNT - 1) * BLOCK_SIZE;
    ram.set_l(last + NEXT, 0);
    ram.set_l(FREE_TAIL, last);
    ram.set_l(UNKNOWN_852, 0);
    ram.set_w(OBJECT_BALANCE, 0);
    ram.set_w(OBJECT_COUNT, 0);
    ram.set_w(LIVE, 1);
    let root = BLOCKS;
    ram.set_l(ROOT, root);
    ram.set_l(FREE_HEAD, ram.l(root + NEXT));
    ram.set_l(root + PARENT, 0);
    ram.set_w(root + CHILDREN, 0);
    ram.set_w(root + KIND, kind::TASK);
    ram.set_l(root + NEXT, 0);
    ram.set_l(root + HANDLER, ROOT_HANDLER);
}

/// Take a block off the free list and link it after `parent`.
fn link_new(ram: &mut Ram, parent: u32, kind_: u16) -> Option<u32> {
    if ram.w(LIVE) >= MAX_LIVE {
        return None;
    }
    if kind_ == kind::OBJECT {
        ram.set_w(OBJECT_BALANCE, ram.w(OBJECT_BALANCE).wrapping_add(1));
    }
    ram.set_w(LIVE, ram.w(LIVE).wrapping_add(1));
    let block = ram.l(FREE_HEAD);
    ram.set_l(FREE_HEAD, ram.l(block + NEXT));
    ram.set_l(block + PREV, parent);
    ram.set_l(block + NEXT, ram.l(parent + NEXT));
    ram.set_l(parent + NEXT, block);
    Some(block)
}

/// Routine `0x3350`: spawn a child of `parent` of the given kind, with a
/// blank name and zeroed locals.  `None` when 127 tasks are live (the
/// original returns with carry clear).  The caller sets the handler.
pub fn spawn(ram: &mut Ram, parent: u32, kind_: u16) -> Option<u32> {
    let block = link_new(ram, parent, kind_)?;
    let next = ram.l(block + NEXT);
    if next != 0 {
        ram.set_l(next + PREV, block);
    }
    finish_spawn(ram, parent, block, kind_);
    ram.set_l(block + NAME, 0x2020_2020);
    ram.set_l(block + NAME + 4, 0x2020_2020);
    for offset in (LOCALS..BLOCK_SIZE).step_by(4) {
        ram.set_l(block + offset, 0);
    }
    Some(block)
}

/// Routine `0x33f4`: like [`spawn`] but keeps the block's old name and
/// locals, and updates the successor's back link unconditionally.
pub fn spawn_keep(ram: &mut Ram, parent: u32, kind_: u16) -> Option<u32> {
    let block = link_new(ram, parent, kind_)?;
    store_l(ram, ram.l(block + NEXT).wrapping_add(PREV), block);
    finish_spawn(ram, parent, block, kind_);
    Some(block)
}

fn finish_spawn(ram: &mut Ram, parent: u32, block: u32, kind_: u16) {
    ram.set_w(block + KIND, kind_);
    ram.set_l(block + PARENT, parent);
    ram.set_w(parent + CHILDREN, ram.w(parent + CHILDREN).wrapping_add(1));
    ram.set_w(block + CHILDREN, 0);
}

/// Routine `0x344c`: unlink `task` and append it to the free list.  Its
/// `next` link is left as it was.
pub fn kill(ram: &mut Ram, task: u32) -> Result<(), Fatal> {
    if ram.w(task + CHILDREN) != 0 {
        return Err(Fatal::HasChildren { task });
    }
    unlink(ram, task);
    Ok(())
}

/// Body of `0x344c` after the children check (entry `0x3452`).
fn unlink(ram: &mut Ram, task: u32) {
    ram.set_w(LIVE, ram.w(LIVE).wrapping_sub(1));
    if ram.w(task + KIND) == kind::OBJECT {
        ram.set_w(OBJECT_BALANCE, ram.w(OBJECT_BALANCE).wrapping_sub(1));
    }
    let parent = ram.l(task + PARENT);
    store_w(ram, parent + CHILDREN, |v| v.wrapping_sub(1));
    ram.set_w(task + KIND, kind::FREE);
    let prev = ram.l(task + PREV);
    let next = ram.l(task + NEXT);
    store_l(ram, prev + NEXT, next);
    store_l(ram, next + PREV, prev);
    let tail = ram.l(FREE_TAIL);
    ram.set_l(FREE_TAIL, task);
    store_l(ram, tail + NEXT, task);
    ram.set_l(task + PREV, tail);
}

fn store_w(ram: &mut Ram, address: u32, f: impl FnOnce(u16) -> u16) {
    if (crate::ram::BASE..crate::ram::BASE + crate::ram::SIZE as u32 - 1).contains(&address) {
        ram.set_w(address, f(ram.w(address)));
    }
}

/// Long word as the original reads it through an arbitrary link: RAM, or
/// the program ROM (`program`) for addresses below 1 MiB.  A long read at an
/// odd address is a 68000 address error.
fn follow(ram: &Ram, program: &[u8], address: u32) -> Result<u32, Fatal> {
    let address = address & 0xff_ffff;
    if address & 1 != 0 {
        return Err(Fatal::AddressError { address });
    }
    if (crate::ram::BASE..crate::ram::BASE + crate::ram::SIZE as u32 - 3).contains(&address) {
        return Ok(ram.l(address));
    }
    let a = address as usize;
    Ok(match program.get(a..a + 4) {
        Some(b) => u32::from_be_bytes([b[0], b[1], b[2], b[3]]),
        None => 0,
    })
}

/// A condition that sends the original to its fatal-error handler
/// (`0x2000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fatal {
    /// A task with live children was killed (`0x344c`).
    HasChildren { task: u32 },
    /// A long word was read at an odd address (exception vector 3).
    AddressError { address: u32 },
}

/// Routine `0x34a2`: kill every descendant of `task` (not `task` itself).
///
/// The original counts the run of blocks after `task` (in list order) that
/// descend from it, then kills that many blocks following `task`, without
/// checking their children.  When the run reaches the end of the list the
/// count walk follows the null link into ROM (the vector table), hence
/// `program`, the 68000 program image; with the original program that walk
/// ends in an address error, which is reported as [`Fatal`].
pub fn kill_descendants(ram: &mut Ram, program: &[u8], task: u32) -> Result<(), Fatal> {
    if ram.w(task + CHILDREN) == 0 {
        return Ok(());
    }
    let root = ram.l(ROOT);
    let mut count: u16 = 0;
    let mut cursor = task;
    let read = |ram: &Ram, address: u32| follow(ram, program, address);
    'walk: loop {
        cursor = read(ram, cursor + NEXT)?;
        if read(ram, cursor + PARENT)? == task {
            count = count.wrapping_add(1);
            continue;
        }
        let mut ancestor = cursor;
        loop {
            if read(ram, ancestor + PARENT)? == root {
                break 'walk;
            }
            ancestor = read(ram, ancestor + PARENT)?;
            if read(ram, ancestor + PARENT)? == task {
                count = count.wrapping_add(1);
                continue 'walk;
            }
        }
    }
    // `subq #1,d6` then `dbf d6`: `count` iterations (65536 if zero).
    let mut remaining = count.wrapping_sub(1);
    let mut victim = task;
    loop {
        // A killed block keeps its `next` link.
        victim = ram.l(victim + NEXT);
        unlink(ram, victim);
        if remaining == 0 {
            return Ok(());
        }
        remaining -= 1;
    }
}

/// Routine `0x265e`: run every task once, in list order, collecting the
/// objects into [`OBJECT_LIST`].
pub fn run_all(machine: &mut Machine, game: &mut dyn Tasks) {
    if machine.halt.is_some() {
        return;
    }
    machine.ram.set_w(OBJECT_COUNT, 0);
    let mut task = machine.ram.l(ROOT);
    loop {
        let handler = machine.ram.l(task + HANDLER);
        game.run(machine, handler, task);
        if machine.halt.is_some() {
            return;
        }
        let ram = &mut machine.ram;
        if ram.w(task + KIND) == kind::OBJECT {
            let count = ram.w(OBJECT_COUNT);
            ram.set_l(OBJECT_LIST + 4 * u32::from(count), task);
            ram.set_w(OBJECT_COUNT, count.wrapping_add(1));
        }
        task = ram.l(task + NEXT);
        if task == 0 {
            break;
        }
    }
    let ram = &mut machine.ram;
    ram.set_w(PASSES, ram.w(PASSES).wrapping_add(1));
    if ram.w(PAUSED) == 0 {
        ram.set_w(UNPAUSED_PASSES, ram.w(UNPAUSED_PASSES).wrapping_add(1));
    }
}

/// Routine `0x2b52`: the system random generator, `x = 5x + 1` (16 bit).
pub fn random(ram: &mut Ram) -> u16 {
    let address = global(1202);
    let value = ram.w(address).wrapping_mul(5).wrapping_add(1);
    ram.set_w(address, value);
    value
}
