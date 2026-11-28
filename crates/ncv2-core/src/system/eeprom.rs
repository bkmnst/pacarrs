//! Word transfers to the AT28C16 and the service setup fill routines
//! (`0x196e0`, `0x19700`, `0x198d4`, `0x198dc`). The main CPU sees
//! consecutive EEPROM bytes at even bus addresses.

use super::{Machine, frame};

/// Number of logical bytes in the settings and bookkeeping fill region.
const SETTINGS_REGION: usize = 0x400;

pub(super) fn read_word(eeprom: &[u8; 0x800], offset: usize) -> u16 {
    u16::from_be_bytes([eeprom[offset], eeprom[offset + 1]])
}

/// Routine `0x19700`: write one EEPROM byte if it differs, kicking the
/// watchdog while the write completes.
pub fn write_byte(machine: &mut Machine, offset: usize, value: u8) {
    if machine.eeprom[offset] != value {
        machine.eeprom[offset] = value;
        machine.ram.set_b(frame::WATCHDOG, 0);
    }
}

/// Routine `0x196e0`: write a word at a logical byte offset, high byte first.
pub fn write_word(machine: &mut Machine, offset: usize, value: u16) {
    let [high, low] = value.to_be_bytes();
    write_byte(machine, offset, high);
    write_byte(machine, offset + 1, low);
}

/// Routine `0x198d4`: fill the first 1024 logical bytes with `0xff`.
/// The original calls the fill routine and then falls through into it again.
pub fn erase_settings_region(machine: &mut Machine) {
    fill_settings_region(machine, u16::MAX);
    fill_settings_region(machine, u16::MAX);
}

/// Routine `0x198dc`: fill the first 512 words with the supplied word.
pub fn fill_settings_region(machine: &mut Machine, value: u16) {
    for offset in (0..SETTINGS_REGION).step_by(2) {
        write_word(machine, offset, value);
    }
}
