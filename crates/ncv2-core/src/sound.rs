//! Sound requests from the 68000 side.
//!
//! The 68000 does not drive the C352; it leaves 16-bit sound codes in a
//! table of per-channel slots in shared RAM, which the H8/3002 sound
//! program picks up.  Routines:
//!
//! - `0x146b4` ([`request`]): store a code in its channel's slot.  The
//!   channel comes from a 1024-byte ROM table at `0x1481e` indexed by the
//!   low 10 bits of the code. Bit 14 requests an H8 start or restart.
//! - `0x146f4` ([`stop`]): clear the channel's slot and its entry in a
//!   H8 mailbox at `0x400100`.
//!
//! - `0x14756` ([`channel_state`]): read the selected channel state word.
//!
//! The native H8-side mailbox consumer lives in `ncv2-audio`.

use ncv2_audio::shared;
use ncv2_rom::RomSet;

use crate::program::{DataError, check_routine};
use crate::ram::Ram;

/// Per-channel command slots (`fp + 864`), one word per channel.
pub const COMMAND_SLOTS: u32 = 0x40_0b60;
/// H8 command mailbox cleared by [`stop`].
pub const CHANNEL_STATE: u32 = crate::ram::BASE + shared::MAILBOX as u32;
/// H8 parameter table, cleared by both the service and normal sound resets.
const SOUND_WORK: u32 = crate::ram::BASE + shared::PARAMETERS as u32;
/// Words gating [`request`]: requests are dropped while `MUTE_CONDITION`
/// (`fp + 182`) is nonzero and `MUTE_OVERRIDE` (`fp + 240`) is zero.
/// Hypothesis: attract mode with demo sounds off.
pub const MUTE_CONDITION: u32 = 0x40_08b6;
pub const MUTE_OVERRIDE: u32 = 0x40_08f0;
/// The one code that is never muted.
pub const UNMUTABLE: u16 = 0x410a;
/// Byte whose bits 0 and 1 suppress some game sounds (`fp + 195`).
pub const SUPPRESS_FLAGS: u32 = 0x40_08c3;

const CHANNEL_TABLE: u32 = 0x1481e;
const ROUTINES: [(u32, u32, u32, &str); 2] = [
    (0x146b4, 0x14722, 0x548d_9fce, "sound request and stop"),
    (
        CHANNEL_TABLE,
        CHANNEL_TABLE + 1024,
        0x48de_7bbf,
        "sound channel table",
    ),
];

/// Channel of each sound code (low 10 bits), from ROM.
#[derive(Clone)]
pub struct SoundChannels(Box<[u8; 1024]>);

impl std::fmt::Debug for SoundChannels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoundChannels").finish_non_exhaustive()
    }
}

impl SoundChannels {
    pub fn extract(roms: &RomSet) -> Result<SoundChannels, DataError> {
        ROUTINES
            .iter()
            .try_for_each(|&(start, end, crc, what)| check_routine(roms, start, end, crc, what))?;
        let start = CHANNEL_TABLE as usize;
        let table: [u8; 1024] = roms.maincpu[start..start + 1024]
            .try_into()
            .expect("1024 bytes");
        Ok(SoundChannels(Box::new(table)))
    }

    /// A table built in code (tests).
    pub fn from_table(table: [u8; 1024]) -> SoundChannels {
        SoundChannels(Box::new(table))
    }

    pub fn channel(&self, code: u16) -> u8 {
        self.0[usize::from(code & 1023)]
    }

    fn slot(&self, base: u32, code: u16) -> u32 {
        base + 2 * u32::from(self.channel(code))
    }
}

/// Routine `0x146b4`.
pub fn request(ram: &mut Ram, channels: &SoundChannels, code: u16) {
    if code != UNMUTABLE && ram.w(MUTE_CONDITION) != 0 && ram.w(MUTE_OVERRIDE) == 0 {
        return;
    }
    ram.set_w(channels.slot(COMMAND_SLOTS, code), code);
}

/// Routine `0x146f4`.
pub fn stop(ram: &mut Ram, channels: &SoundChannels, code: u16) {
    ram.set_w(channels.slot(COMMAND_SLOTS, code), 0);
    ram.set_w(channels.slot(CHANNEL_STATE, code), 0);
}

/// Routine `0x14756`: read the RAM state word for the channel selected
/// by the low ten bits of the sound code. Arrangement checks bit 15 at
/// `0x8a7b2` (channel busy, inferred).
pub fn channel_state(ram: &Ram, channels: &SoundChannels, code: u16) -> u16 {
    ram.w(channels.slot(CHANNEL_STATE, code))
}

/// Routine `0x19688`: reset the service sound tables and wait for the
/// sub CPU. Returns the mute word in D0.
pub fn reset_service_sound(ram: &mut Ram) -> u16 {
    const SERVICE_SOUND_SETTING: u32 = 0x40_0630;
    reset_mailbox(ram, ram.w(SERVICE_SOUND_SETTING))
}

/// Routine `0x196cc`: write the command to channel zero with bit 14 set.
/// Returns the resulting D0 word.
pub fn service_command(ram: &mut Ram, code: u16) -> u16 {
    let command = code | 0x4000;
    ram.set_w(CHANNEL_STATE, command);
    command
}

/// Clear the shared sound tables and complete the reset mailbox exchange
/// at the firmware completion boundary when board sound is attached.
pub(crate) fn reset_mailbox(ram: &mut Ram, sound_setting: u16) -> u16 {
    reset_mailbox_with_wait(ram, sound_setting, |ram| {
        ram.set_w(crate::system::credits::SOUND_RESET, 0);
    })
}

pub(crate) fn reset_mailbox_with_wait(
    ram: &mut Ram,
    sound_setting: u16,
    wait: impl FnOnce(&mut Ram),
) -> u16 {
    use crate::system::credits::{SOUND_MUTED, SOUND_RESET, SOUND_RESET_REQUEST};

    for i in 0..16 {
        ram.set_l(CHANNEL_STATE + 4 * i, 0);
        ram.set_l(SOUND_WORK + 4 * i, 0);
    }
    let muted = if sound_setting == 0 { 0xffff } else { 0 };
    ram.set_w(SOUND_MUTED, muted);
    ram.set_w(SOUND_RESET, SOUND_RESET_REQUEST);
    wait(ram);
    service_command(ram, 0);
    muted
}

/// Routine `0x14792` (once per frame): hand the requests in the 32 slots to
/// the sub CPU's table at [`CHANNEL_STATE`] and empty the slots.  A code
/// with bit 14 set replaces the channel's entry; otherwise only its top
/// four bits are OR-ed in.
pub fn flush(ram: &mut Ram) {
    for channel in (0..u32::from(shared::SLOTS)).rev() {
        let slot = COMMAND_SLOTS + 2 * channel;
        let code = ram.w(slot);
        if code == 0 {
            continue;
        }
        let entry = CHANNEL_STATE + 2 * channel;
        if code & shared::START != 0 {
            ram.set_w(entry, code);
        } else {
            ram.set_w(entry, ram.w(entry) | (code & 0xf000));
        }
        ram.set_w(slot, 0);
    }
}

/// Routine 0x14722: write one word of the H8 parameter table.
pub fn set_parameter(ram: &mut Ram, index: u16, value: u16) {
    ram.set_w(SOUND_WORK + 2 * u32::from(index & 255), value);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn muting_and_slots() {
        let mut table = [0; 1024];
        table[282] = 3;
        let channels = SoundChannels::from_table(table);
        let mut ram = Ram::default();
        request(&mut ram, &channels, 282 | 0x4000);
        assert_eq!(ram.w(COMMAND_SLOTS + 6), 282 | 0x4000);
        stop(&mut ram, &channels, 282);
        assert_eq!(ram.w(COMMAND_SLOTS + 6), 0);
        ram.set_w(MUTE_CONDITION, 1);
        request(&mut ram, &channels, 282);
        assert_eq!(ram.w(COMMAND_SLOTS + 6), 0);
        ram.set_w(MUTE_OVERRIDE, 1);
        request(&mut ram, &channels, 282);
        assert_eq!(ram.w(COMMAND_SLOTS + 6), 282);
    }
}
