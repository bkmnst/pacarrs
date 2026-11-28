//! Shared program revision validation for the ND-1 system and Arrangement.

use ncv2_rom::RomSet;

/// Check that the bytes of a whole original routine are exactly those of
/// the analysed `ncv2` program (CRC-32 over `start..end`).
pub(crate) fn check_routine(
    roms: &RomSet,
    start: u32,
    end: u32,
    crc32: u32,
    what: &'static str,
) -> Result<(), DataError> {
    let bytes = roms.maincpu.get(start as usize..end as usize);
    if bytes.map(crc32fast::hash) == Some(crc32) {
        Ok(())
    } else {
        Err(DataError::UnsupportedRevision {
            set: roms.spec.name,
            address: start,
            what,
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DataError {
    #[error(
        "program revision {set} differs from the analysed ncv2 code at {address:#07x} ({what})"
    )]
    UnsupportedRevision {
        set: &'static str,
        address: u32,
        what: &'static str,
    },
}
