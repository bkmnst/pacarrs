//! Standalone launch of the Arrangement root (`0x855e4`).
//!
//! The board starts with the normal operator settings and zero shell
//! history. The scheduler runs the new game root on the first frame.

use ncv2_core::program::DataError;
use ncv2_core::system::{Machine, credits, global, tasks};
use ncv2_rom::RomSet;

use crate::{program::Program, root, task};

/// Routine `0x855e4`: boot the board and install the Arrangement root
/// directly under the system root. See
/// [`ncv2_core::system::boot::power_on`] for the EEPROM format.
pub fn boot(roms: &RomSet, saved_eeprom: Option<&[u8; 0x800]>) -> Result<Machine, DataError> {
    boot_inner(roms, saved_eeprom, false)
}

/// Live board boot; the RAM-only variant remains available for 68000 fixtures.
pub fn boot_with_sound(
    roms: &RomSet,
    saved_eeprom: Option<&[u8; 0x800]>,
) -> Result<Machine, DataError> {
    boot_inner(roms, saved_eeprom, true)
}

fn boot_inner(
    roms: &RomSet,
    saved_eeprom: Option<&[u8; 0x800]>,
    attached: bool,
) -> Result<Machine, DataError> {
    let program = Program::new(roms)?;
    let mut machine = if attached {
        ncv2_core::system::boot::power_on_with_sound(roms, saved_eeprom)?
    } else {
        ncv2_core::system::boot::power_on(roms, saved_eeprom)?
    };
    let parent = ncv2_core::system::boot::start_system_tasks(&mut machine);
    let ram = &mut machine.ram;

    // Pac-Man is game zero. The selection path leaves the auxiliary mode flags zero.
    ram.set_w(credits::vars::ARRANGEMENT, 1);

    launch(&mut machine, &program, parent);
    Ok(machine)
}

/// Routine 0x855e4: disable the display and install the Arrangement root.
pub fn launch(machine: &mut Machine, program: &Program, parent: u32) {
    machine.ram.set_w(global(44), 0);
    task::spawn(
        machine,
        program,
        parent,
        tasks::kind::GAME_ROOT,
        root::INIT,
        0x85612,
    )
    .expect("room for game root");
}

/// Standalone host policy: re-enter Arrangement after its game root retires.
/// The collection normally delegates this to its shell; standalone runs just
/// the board tasks and Arrangement. No emulated task handler is changed.
pub fn resume_attract(machine: &mut Machine, roms: &RomSet) -> Result<bool, DataError> {
    if machine.halt.is_some() {
        return Ok(false);
    }
    let parent = machine.ram.l(tasks::vars::ROOT);
    for index in 0..tasks::BLOCK_COUNT {
        let task = tasks::BLOCKS + index * tasks::BLOCK_SIZE;
        if machine.ram.w(task + tasks::fields::KIND) == tasks::kind::GAME_ROOT
            && machine.ram.l(task + tasks::fields::PARENT) == parent
        {
            return Ok(false);
        }
    }
    launch(machine, &Program::new(roms)?, parent);
    Ok(true)
}
