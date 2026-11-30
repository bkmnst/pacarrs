//! Round-start delays and sound cue (`0x9e79a..0x9e8b4`, inferred).

use crate::{Native, program::Program, task};
use ncv2_core::{
    sound,
    system::{Machine, global},
};

/// Countdown and saved handler shared by these delay states.
const TIMER: u32 = 40;
const SAVED: u32 = 32;
/// Round number.
const ROUND: u32 = 0x406ee4;

pub const HANDLERS: &[Native] = &[
    Native::new(0x9e79a, cue),
    Native::new(0x9e84a, finish),
    Native::new(0x87cd0, demo_timeout),
    Native::new(0x87d18, prompt_colour),
    Native::new(0x87d42, demo_begin),
    Native::new(0x87d80, demo_step),
];

/// Routine `0x9e79a`: restore the saved state and play a round-start cue.
pub fn cue(machine: &mut Machine, program: &Program, task: u32) {
    let r = &mut machine.ram;
    let timer = r.w(task + TIMER).wrapping_sub(1);
    r.set_w(task + TIMER, timer);
    if timer != 0 {
        return;
    }
    r.set_l(task + 28, r.l(task + SAVED));
    let code = if r.w(ROUND) == 1 { 384 } else { 385 };
    r.set_w(task + 50, code);
    if r.b(global(195)) & 1 == 0 {
        let channels = sound::SoundChannels::from_table(std::array::from_fn(|i| {
            program.b(0x1481e + i as u32)
        }));
        sound::request(r, &channels, code | 0x4000);
    }
    r.set_l(task + SAVED, r.l(task + 28));
    r.set_l(task + 28, 0x9e84a);
    r.set_w(task + TIMER, 12);
}

/// Routine `0x9e84a`: enable play and optionally spawn the demo task.
pub fn finish(machine: &mut Machine, program: &Program, current: u32) {
    let r = &mut machine.ram;
    let timer = r.w(current + TIMER).wrapping_sub(1);
    r.set_w(current + TIMER, timer);
    if timer != 0 {
        return;
    }
    r.set_l(current + 28, 0x97350);
    r.set_w(global(212), 1);
    if r.w(global(182)) != 0 {
        let parent = r.l(current + 12);
        task::spawn(machine, program, parent, 2, 0x87d42, 0x9e89c);
    }
}

/// Routine 0x87d18: cycle the attract prompt's colour every eight calls.
pub fn prompt_colour(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.b(t + 78);
    m.ram.set_b(t + 78, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    m.ram.set_b(t + 78, 8);
    let phase = m.ram.b(t + 79).wrapping_add(1);
    m.ram.set_b(t + 79, phase);
    m.ram.set_b(t + 51, p.b(0x87d3a + u32::from(phase & 7)));
}

/// Routine 0x87d42: alternate the two ROM demo-input recordings.
pub fn demo_begin(m: &mut Machine, p: &Program, t: u32) {
    for field in [74, 76] {
        m.ram.set_w(t + field, 0);
    }
    let choice = m.ram.b(global(580)).wrapping_add(1);
    m.ram.set_b(global(580), choice);
    let (first, second) = if choice & 1 == 0 {
        (0x87dee, 0x87f2e)
    } else {
        (0x8806e, 0x881ae)
    };
    m.ram.set_l(t + 120, first);
    m.ram.set_l(t + 124, second);
    m.ram.set_l(t + 28, 0x87d80);
    demo_step(m, p, t);
}

/// Routine 0x87d80: apply timed demo directions, retaining cabinet button bits.
pub fn demo_step(m: &mut Machine, p: &Program, t: u32) {
    for (timer, stream, direction, input) in [(74, 120, 78, 36), (76, 124, 79, 38)] {
        let remaining = m.ram.w(t + timer).wrapping_sub(1);
        m.ram.set_w(t + timer, remaining);
        // BPL tests N alone, including the word subtraction's wraparound.
        if (remaining as i16) < 0 {
            let at = m.ram.l(t + stream);
            let record = p.w(at);
            m.ram.set_l(t + stream, at + 2);
            let duration = record & 4095;
            m.ram.set_w(t + timer, duration);
            m.ram.set_b(t + direction, (record >> 12) as u8);
            m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(duration);
        }
        let held = (m.ram.b(global(input)) & 0xf0) | m.ram.b(t + direction);
        m.ram.set_b(global(input), held);
        m.residue.d[1] = (m.residue.d[1] & !255) | u32::from(held);
    }
}

/// Routine 0x87cd0: fade out and end the collection's timed demo session.
pub fn demo_timeout(m: &mut Machine, _: &Program, t: u32) {
    let remaining = m.ram.w(t + 74).wrapping_sub(1);
    m.ram.set_w(t + 74, remaining);
    if remaining == 0 {
        m.ram.set_w(0x406ee2, 396);
    }
    if remaining >= 43 {
        return;
    }
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(remaining);
    for group in 0..16 {
        m.ram
            .set_b(0x406b00 + group, remaining.wrapping_mul(3) as u8);
    }
}
