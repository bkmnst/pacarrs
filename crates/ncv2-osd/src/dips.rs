use ncv2_rom::RomSet;

/// Invalid/truncated program option data or an invalid settings write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DipError {
    InvalidRom,
    InvalidWrite,
}

/// Operator option decoded from the service descriptor, without copied ROM text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DipOption {
    pub name: &'static str,
    pub offset: usize,
    pub choices: Vec<String>,
}

/// Pac-Man Arrangement options. Descriptor destinations are logical EEPROM
/// byte offsets relative to service RAM 0x400600. Values are big-endian words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DipOptions(pub(crate) Vec<DipOption>);

impl DipOptions {
    /// Cabinet free-play descriptor and Pac-Man Arrangement difficulty/lives/bonus
    /// descriptors, used by service setup 0x18cb0 and boot 0x200a.
    pub fn pacman_arrangement(roms: &RomSet) -> Result<Self, DipError> {
        let p = &roms.maincpu;
        let long = |a: usize| -> Result<usize, DipError> {
            Ok(u32::from_be_bytes(
                p.get(a..a + 4)
                    .ok_or(DipError::InvalidRom)?
                    .try_into()
                    .map_err(|_| DipError::InvalidRom)?,
            ) as usize)
        };
        let mut options = Vec::new();
        for (name, descriptor) in [
            ("FREE PLAY", 0x164b8),
            ("LIVES", 0x15348),
            ("DIFFICULTY", 0x15340),
            ("BONUS LIFE", 0x15350),
        ] {
            let definition = long(descriptor)?;
            let offset = long(descriptor + 4)?
                .checked_sub(0x400600)
                .ok_or(DipError::InvalidRom)?;
            let count = usize::from(*p.get(definition).ok_or(DipError::InvalidRom)?);
            if offset >= 148 || offset % 2 != 0 || count == 0 || count > 32 {
                return Err(DipError::InvalidRom);
            }
            let mut at = definition.checked_add(6).ok_or(DipError::InvalidRom)?;
            let mut choices = Vec::new();
            for _ in 0..count {
                let mut label = String::new();
                loop {
                    let b = *p.get(at).ok_or(DipError::InvalidRom)?;
                    at += 1;
                    match b {
                        0xff => break,
                        0xfe => {
                            if !label.ends_with(' ') {
                                label.push(' ');
                            }
                        }
                        32..=126 => label.push(char::from(b)),
                        _ => return Err(DipError::InvalidRom),
                    }
                    if label.len() > 512 {
                        return Err(DipError::InvalidRom);
                    }
                }
                choices.push(label.split_whitespace().collect::<Vec<_>>().join(" "));
            }
            options.push(DipOption {
                name,
                offset,
                choices,
            });
        }
        Ok(Self(options))
    }

    pub fn options(&self) -> &[DipOption] {
        &self.0
    }
}

/// Host applies this to its EEPROM image and restarts to expand settings into
/// runtime globals. Persistence is the host's responsibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EepromChange {
    pub offset: usize,
    pub value: u16,
}
impl EepromChange {
    pub fn apply(self, image: &mut [u8; 0x800]) -> Result<(), DipError> {
        if ![0x2a, 0x4c, 0x4e, 0x50].contains(&self.offset)
            || self.value
                >= match self.offset {
                    0x2a => 2,
                    0x4e => 5,
                    _ => 3,
                }
        {
            return Err(DipError::InvalidWrite);
        }
        image[self.offset..self.offset + 2].copy_from_slice(&self.value.to_be_bytes());
        // 0x19730: wrapping sum of 74 settings words, stored at 0x94.
        let sum = image[..148].chunks_exact(2).fold(0u16, |sum, b| {
            sum.wrapping_add(u16::from_be_bytes([b[0], b[1]]))
        });
        image[148..150].copy_from_slice(&sum.to_be_bytes());
        Ok(())
    }
}
