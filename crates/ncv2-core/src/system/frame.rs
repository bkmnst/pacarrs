//! One video frame of the main CPU: the VBlank interrupt (`0x2408`) and one
//! pass of the main loop (`0x24e4..0x255e`).
//!
//! The original main loop waits for the VBlank counter, runs the input and
//! sound mailboxes and every task, then hands the frame to the sub CPU
//! through the handshake word [`HANDSHAKE`] and waits for it to answer
//! before reading the input words.  [`SubCpu`] stands in for the sub CPU's
//! side of that exchange.

use super::{Machine, Tasks, global, stats, tasks, video};
use crate::sound;

/// Main CPU writes `0xffff` when a frame is done; the sub CPU clears it.
pub const HANDSHAKE: u32 = 0x40_0000;
/// Bit 0: the sub CPU asks the main loop to skip the frame (reset path).
pub const SUB_STATUS: u32 = 0x40_0003;
/// Input words written by the sub CPU, copied to [`INPUTS`] each frame.
pub const SUB_INPUTS: u32 = 0x40_0004;
pub const INPUTS: u32 = global(36);
/// Watchdog byte, cleared every frame.
pub const WATCHDOG: u32 = 0x40_000c;
/// Frames counted by the main loop while waiting more than one VBlank for
/// the sub CPU.
pub const SLOW_FRAMES: u32 = global(0);
pub const VBLANKS: u32 = global(2);
pub const VBLANK_TOTAL: u32 = global(4);
/// Set by the VBlank handler, cleared by the main loop: VBlank work is done
/// only once per main-loop pass.
pub const VBLANK_DONE: u32 = global(6);
/// Raster interrupt hook (IRQ2); when unset VBlank resets R#14..R#16.
pub const RASTER_HOOK: u32 = global(32);
/// VBlank hooks run when not paused.
pub const HOOKS: [u32; 5] = [global(12), global(16), global(20), global(24), global(28)];
/// Gates of `0x17b78` (service and test paths, not reconstructed).
pub const IRQ_ENABLED: u32 = 0x40_07aa;
pub const SERVICE_ACTIVE: u32 = 0x40_07ac;

/// The sub CPU's side of the per-frame exchange.
pub trait SubCpu {
    /// Advance the independent timer/chip timeline to the next video boundary.
    /// Input-only oracle exchanges need no sound state attached to RAM.
    fn advance_time(&mut self, machine: &mut Machine) {
        machine.advance_sound_frame(pixel_clocks(machine));
    }

    /// The main CPU finished a frame and set [`HANDSHAKE`]: write the input
    /// words at [`SUB_INPUTS`] and clear the handshake.
    fn exchange(&mut self, machine: &mut Machine);
}

/// Why a frame could not be run natively.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// `0x17b78` would take a path that is not reconstructed (interrupts
    /// disabled by the shell, service mode or the test switch).
    UnsupportedVblankPath {
        enabled: u16,
        service: u16,
        status: u8,
    },
}

/// Routine `0x2408`: the VBlank interrupt.
pub fn vblank(machine: &mut Machine, game: &mut dyn Tasks) -> Result<(), FrameError> {
    let ram = &machine.ram;
    let status = ram.b(SUB_STATUS);
    if ram.w(IRQ_ENABLED) == 0 || ram.w(SERVICE_ACTIVE) != 0 || status & 0b110 != 0 {
        return Err(FrameError::UnsupportedVblankPath {
            enabled: ram.w(IRQ_ENABLED),
            service: ram.w(SERVICE_ACTIVE),
            status,
        });
    }
    let ram = &mut machine.ram;
    ram.set_w(VBLANKS, ram.w(VBLANKS).wrapping_add(1));
    ram.set_w(VBLANK_TOTAL, ram.w(VBLANK_TOTAL).wrapping_add(1));
    if ram.w(VBLANK_DONE) == 0 {
        if ram.l(RASTER_HOOK) == 0 {
            // R#14..R#16 (raster interrupt position).
            machine.vdp.write(5, 0xce);
            for value in [3, 0, 0] {
                machine.vdp.write(4, value);
            }
        }
        video::vblank_upload(machine);
        if machine.ram.w(tasks::vars::PAUSED) == 0 {
            for hook in HOOKS {
                let address = machine.ram.l(hook);
                if address != 0 {
                    game.hook(machine, address);
                }
            }
        }
    }
    stats::vblank(machine);
    machine.ram.set_w(VBLANK_DONE, 1);
    // Acknowledge the VDP's VBlank interrupt (system control port).
    machine.vdp.write(6, 8);
    Ok(())
}

/// One pass of the main loop after the VBlank wait (`0x2502..0x24fc`).
pub fn main_pass(machine: &mut Machine, game: &mut dyn Tasks, sub: &mut dyn SubCpu) {
    if machine.halt.is_some() {
        machine.ram.set_w(VBLANK_DONE, 0);
        return;
    }
    let ram = &mut machine.ram;
    if ram.b(SUB_STATUS) & 1 != 0 {
        // 0x24ee: skip the frame.
        ram.set_b(WATCHDOG, 0);
        ram.set_w(HANDSHAKE, 0xffff);
        return;
    }
    stats::reset_queue(ram);
    sound::flush(ram);
    tasks::run_all(machine, game);
    if machine.halt.is_some() {
        machine.ram.set_w(VBLANK_DONE, 0);
        return;
    }
    machine.ram.set_w(VBLANKS, 0);
    sub.exchange(machine);
    let ram = &mut machine.ram;
    let inputs = [ram.w(SUB_INPUTS), ram.w(SUB_INPUTS + 2)];
    ram.set_w(INPUTS, inputs[0]);
    ram.set_w(INPUTS + 2, inputs[1]);
    // 0x24e4.
    ram.set_w(VBLANKS, 0);
    ram.set_w(VBLANK_DONE, 0);
    ram.set_b(WATCHDOG, 0);
    ram.set_w(HANDSHAKE, 0xffff);
}

/// A whole frame: VBlank, then one main-loop pass.
pub fn run(
    machine: &mut Machine,
    game: &mut dyn Tasks,
    sub: &mut dyn SubCpu,
) -> Result<(), FrameError> {
    sub.advance_time(machine);
    vblank(machine, game)?;
    main_pass(machine, game, sub);
    Ok(())
}

/// YGV608 R39..R46: MAME 0.276 screen_configure's period calculation.
/// Before CRTC programming use the board's raw 402-by-261 screen.
pub fn pixel_clocks(machine: &Machine) -> u64 {
    let r = &machine.vdp.regs;
    let horizontal = (u64::from(r[40] & 0xc0) << 3) | (u64::from(r[42]) << 1);
    let vertical = (u64::from(r[45] & 0x80) << 1) | u64::from(r[46]);
    if horizontal == 0 || vertical == 0 {
        return 402 * 261;
    }
    let hsync = u64::from(r[39] >> 5) * 16;
    let vsync = u64::from(r[43] >> 5);
    (vertical + vsync) * ((horizontal + 12).saturating_sub(hsync) / 2)
}
