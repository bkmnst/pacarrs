//! The collection's *system layer*: the code every game of the collection
//! runs on — cooperative tasks, the object → sprite pipeline, the VBlank
//! interrupt, VDP register shadows, statistics counters and the sub-CPU
//! mailbox.  Reconstructed from the shared routines in `0x2000..0x1a000` of
//! the 68000 program.
//!
//! State lives in [`Machine`]: the 64 KiB shared RAM in its original layout,
//! the YGV608 port interface and the EEPROM.  Game code is plugged in
//! through [`Tasks`], which runs a task handler identified by the address of
//! the original handler (the value the original stores in the task block).

pub mod affine;
pub mod angles;
pub mod boot;
pub mod credits;
pub mod eeprom;
pub mod frame;
pub mod handlers;
pub mod palette_fade;
pub mod sprites;
pub mod stats;
pub mod tasks;
pub mod video;

pub use crate::sound;
use ncv2_graphics::VdpPorts;
use ncv2_rom::RomSet;

use crate::program::{DataError, check_routine};
use crate::ram::Ram;

/// Original code and data this module reimplements, pinned by CRC-32 (start,
/// end exclusive).
const ROUTINES: &[(u32, u32, u32, &str)] = &[
    (0x3726, 0x376c, 0xce0b050b, "palette fades"),
    (0x36dc, 0x3726, 0x69d59b89, "palette fades"),
    (0x3652, 0x3680, 0xd6ac9b5a, "palette fades"),
    (0x3624, 0x3652, 0x1acc10f7, "palette fades"),
    (0x35ea, 0x3624, 0x025393dc, "palette fades"),
    (0x3590, 0x35b6, 0x33d1fae0, "palette fades"),
    (0x2408, 0x24e4, 0x7f44_99cf, "interrupt handlers"),
    (0x24e4, 0x255e, 0x922a_8561, "main loop"),
    (0x265e, 0x2720, 0x2c22_9509, "scheduler and root task"),
    (0x2720, 0x2b66, 0x37be_1193, "VDP shadow, upload and random"),
    (0x32ce, 0x34f2, 0xaef7_14c9, "task blocks"),
    (0x14792, 0x147d8, 0x6a6c_f9ad, "sound mailbox"),
    (0x14c1e, 0x14c2e, 0x8fc3_14a7, "statistics queue reset"),
    (0x17588, 0x175d8, 0x1f23_e260, "statistics counter table"),
    (0x17844, 0x17894, 0x23df_8cef, "statistics mode tables"),
    (0x17b78, 0x17ba0, 0xaba3_13a1, "VBlank gate"),
    (0x196e0, 0x19730, 0x501d_dd9c, "EEPROM writer"),
    (0x19934, 0x19cd2, 0x58ec_8bd7, "statistics"),
    (0x13fbe, 0x1410a, 0x9bf8_fe1e, "sprite builder"),
    (0x1410c, 0x14664, 0x2611_de4c, "coins and credits"),
    (0x14664, 0x146b4, 0x942b_b6d2, "sound reset"),
    (0x14756, 0x1477c, 0xe2d2_3656, "sound channel state"),
    (0x17a30, 0x17b54, 0x5899_c944, "service boot continuation"),
    (0x18e58, 0x18e80, 0x12a2_74b2, "service delay"),
    (0x18e80, 0x18ef0, 0x6537_212a, "service name-table fill"),
    (0x18f88, 0x18f92, 0x773c_0288, "coloured service text entry"),
    (0x18f9a, 0x18fd0, 0xdcbc_dcdb, "service text entry and loop"),
    (0x18fd0, 0x19012, 0xa81e_1631, "service text character"),
    (0x19012, 0x19018, 0xc170_e487, "service text epilogue"),
    (0x1941e, 0x19456, 0x15af_3ef2, "service sprite reset"),
    (0x19688, 0x196cc, 0x551b_097e, "service sound reset"),
    (0x196cc, 0x196d8, 0x5aa2_cb21, "service sound command"),
    (0x198be, 0x198d4, 0xd192_4e4b, "coin bonus table lookup"),
    (0x198d4, 0x198dc, 0xcc18_de38, "EEPROM erase entry"),
    (0x198dc, 0x198f0, 0x6050_4fef, "EEPROM fill"),
    (0x198f0, 0x19906, 0x2c02_c367, "statistics timer reset"),
    (0x19906, 0x19934, 0xf632_f426, "statistics mode reset"),
];

/// Check that `roms` contain the system code this module was reconstructed
/// from.
pub fn verify_rom(roms: &RomSet) -> Result<(), DataError> {
    ROUTINES
        .iter()
        .try_for_each(|&(start, end, crc, what)| check_routine(roms, start, end, crc, what))
}

/// The program keeps A6 pointing here; most system variables are
/// addressed relative to it.
pub const GLOBALS: u32 = 0x40_0800;

/// Address of the global at `GLOBALS + offset`.
pub const fn global(offset: u32) -> u32 {
    GLOBALS + offset
}

/// Why native main-CPU execution cannot continue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Halt {
    /// The original parks forever at this diagnostic instruction.
    DiagnosticLoop { address: u32 },
    /// An unbalanced return consumes saved register data at this RTS.
    CpuFault { address: u32 },
}

/// Main-CPU view of the board.
/// A halted CPU runs no more tasks. Frame presentation and VBlank uploads
/// continue so the diagnostic remains visible; reset requires a new Machine.
#[derive(Debug, Clone)]
pub struct Machine {
    pub ram: Ram,
    /// Copy-on-write snapshots share audio until a timer or reset changes it.
    pub sound: Option<std::sync::Arc<board_sound::BoardSound>>,
    /// Present only when the live SDL device exclusively owns H8/C352.
    pub realtime_sound: Option<ncv2_audio::realtime::RealtimeControl>,
    pub vdp: VdpPorts,
    /// AT28C16 contents (even bytes of `0xa00000..0xa01000`).
    pub eeprom: Box<[u8; 0x800]>,
    /// YGV608 graphics bank, written to CUSKEY `0xc3ff0c` (bits 0-1).
    pub gfx_bank: u8,
    /// Registers left behind by the last task handler (see [`Residue`]).
    pub residue: Residue,
    /// Fatal original control flow; never a successful handler return.
    pub halt: Option<Halt>,
}

/// Registers left behind by the last task handler.
///
/// The scheduler (`0x265e`) saves only D0 and A0 around a handler, so every
/// other register reaches the next handler.  A few original handlers read
/// such a register before writing it (for example the ghost handler
/// `0x898cc` stores an unassigned D1).  Native handlers keep here the
/// values those readers depend on; [`PartialTasks::inherited`] says which
/// bits a reader uses, and only those bits are meaningful.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Residue {
    pub d: [u32; 8],
    /// A0-A6 (the stack pointer is balanced by every handler).
    pub a: [u32; 7],
}

impl Residue {
    /// No registers (as a mask: the handler reads nothing inherited).
    pub const NONE: Residue = Residue {
        d: [0; 8],
        a: [0; 7],
    };

    /// Bits of `self` and `other` that differ within `mask`, per register
    /// (`D0..D7`, then `A0..A6`).
    pub fn differing(&self, other: &Residue, mask: &Residue) -> Vec<(String, u32)> {
        let d = (0..8).map(|i| (format!("d{i}"), (self.d[i] ^ other.d[i]) & mask.d[i]));
        let a = (0..7).map(|i| (format!("a{i}"), (self.a[i] ^ other.a[i]) & mask.a[i]));
        d.chain(a).filter(|&(_, bits)| bits != 0).collect()
    }
}

impl Default for Machine {
    fn default() -> Self {
        Machine {
            ram: Ram::default(),
            sound: None,
            realtime_sound: None,
            vdp: VdpPorts::default(),
            eeprom: Box::new([0; 0x800]),
            gfx_bank: 0,
            residue: Residue::default(),
            halt: None,
        }
    }
}

/// Game code: task handlers and VBlank hooks, identified by the address of
/// the original routine (stored in RAM, so the identifiers are part of the
/// shared state).
pub trait Tasks {
    /// Run one step of the task at `task` whose handler field holds
    /// `handler`.  The handler may spawn, kill or re-point tasks.
    fn run(&mut self, machine: &mut Machine, handler: u32, task: u32);

    /// Run the VBlank hook at `hook` (globals `+12..+28`).
    fn hook(&mut self, machine: &mut Machine, hook: u32);
}

/// Game code that may not (yet) implement every handler: `false` means
/// "not handled", leaving the machine untouched.  A shipped game wraps it
/// with [`Complete`]; development harnesses run unhandled handlers on the
/// test oracle instead.
pub trait PartialTasks {
    /// Union of register bits read by any handler, including oracle readers.
    fn read_anywhere(&self) -> Residue {
        Residue::NONE
    }

    fn try_run(&mut self, machine: &mut Machine, handler: u32, task: u32) -> bool;
    fn try_hook(&mut self, machine: &mut Machine, hook: u32) -> bool;

    /// The bits of inherited registers ([`Machine::residue`]) the native
    /// `handler` reads.  Development harnesses check that the native
    /// residue matches the original's registers on these bits before the
    /// call.
    fn inherited(&self, handler: u32) -> Residue {
        let _ = handler;
        Residue::default()
    }
}

/// [`Tasks`] from [`PartialTasks`]; an unhandled handler is a bug in the
/// port and panics with its original address.
#[derive(Debug)]
pub struct Complete<G>(pub G);

impl<G: PartialTasks> Tasks for Complete<G> {
    fn run(&mut self, machine: &mut Machine, handler: u32, task: u32) {
        assert!(
            self.0.try_run(machine, handler, task),
            "task handler {handler:#x} (task {task:#x}) is not reconstructed"
        );
    }

    fn hook(&mut self, machine: &mut Machine, hook: u32) {
        assert!(
            self.0.try_hook(machine, hook),
            "VBlank hook {hook:#x} is not reconstructed"
        );
    }
}

/// Store a long word through a pointer the original program follows
/// blindly: writes outside RAM (e.g. through a null link) hit ROM on the
/// real board and are dropped.
pub(crate) fn store_l(ram: &mut Ram, address: u32, value: u32) {
    if (crate::ram::BASE..crate::ram::BASE + crate::ram::SIZE as u32 - 3).contains(&address) {
        ram.set_l(address, value);
    }
}

pub mod board_sound;
