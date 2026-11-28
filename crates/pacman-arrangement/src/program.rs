//! The user's 68000 program image, read as data (tables, strings, task
//! names) at the addresses the original code uses.  Nothing from it is
//! embedded in this crate; [`Program::new`] checks that the image is the
//! revision the reconstruction was made from.

use std::sync::Arc;

use ncv2_core::program::DataError;
use ncv2_rom::RomSet;

/// Regions this crate reimplements or reads, pinned by CRC-32 (start, end
/// exclusive).
const REGIONS: [(u32, u32, u32, &str); 3] = [
    (0x84000, 0xc8000, 0xf96c_b06b, "Pac-Man Arrangement"),
    (0x41000, 0x41640, 0x589f51d1, "Pac-Man name entry"),
    (0x3d000, 0x41000, 0x67c2_193c, "instructions screen"),
];

#[derive(Debug, Clone)]
pub struct Program(Arc<[u8]>);

impl Program {
    pub fn new(roms: &RomSet) -> Result<Program, DataError> {
        for (start, end, crc, what) in REGIONS {
            let bytes = roms.maincpu.get(start as usize..end as usize);
            if bytes.map(crc32fast::hash) != Some(crc) {
                return Err(DataError::UnsupportedRevision {
                    set: roms.spec.name,
                    address: start,
                    what,
                });
            }
        }
        Ok(Program(roms.maincpu.clone().into()))
    }

    pub fn b(&self, address: u32) -> u8 {
        self.0[address as usize]
    }

    pub fn w(&self, address: u32) -> u16 {
        u16::from_be_bytes([self.b(address), self.b(address + 1)])
    }

    pub fn l(&self, address: u32) -> u32 {
        (u32::from(self.w(address)) << 16) | u32::from(self.w(address + 2))
    }

    pub fn bytes(&self, address: u32, len: usize) -> &[u8] {
        &self.0[address as usize..address as usize + len]
    }
}
