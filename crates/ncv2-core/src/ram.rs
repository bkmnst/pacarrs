//! Game state in the original shared-RAM layout.
//!
//! The 68000 program keeps all of its state in the 64 KiB RAM at
//! `0x400000`.  Native systems keep the same layout: each variable is a
//! named address constant next to the code that uses it.  This makes every
//! reconstructed routine directly comparable with MAME captures and with
//! the original code run by the test oracle, and gives save states for
//! free.  The logic operating on it is native Rust; only the data layout is
//! shared with the original.

/// 68000 address of the first RAM byte.
pub const BASE: u32 = 0x40_0000;
pub const SIZE: usize = 0x1_0000;

#[derive(Clone, PartialEq, Eq)]
pub struct Ram {
    bytes: Box<[u8]>,
}

impl std::fmt::Debug for Ram {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ram").finish_non_exhaustive()
    }
}

impl Default for Ram {
    fn default() -> Self {
        Ram {
            bytes: vec![0; SIZE].into_boxed_slice(),
        }
    }
}

impl Ram {
    /// Copy of a 64 KiB image (e.g. a capture's `shared-ram.bin`).
    ///
    /// # Panics
    /// If `image` is not exactly 64 KiB.
    pub fn from_image(image: &[u8]) -> Ram {
        assert_eq!(image.len(), SIZE, "RAM image must be 64 KiB");
        Ram {
            bytes: image.into(),
        }
    }

    pub fn image(&self) -> &[u8] {
        &self.bytes
    }

    pub fn image_mut(&mut self) -> &mut [u8] {
        &mut self.bytes
    }

    fn index(address: u32) -> usize {
        debug_assert!(
            (BASE..BASE + SIZE as u32).contains(&address),
            "{address:#x} outside RAM"
        );
        ((address - BASE) as usize) & (SIZE - 1)
    }

    pub fn b(&self, address: u32) -> u8 {
        self.bytes[Self::index(address)]
    }

    pub fn set_b(&mut self, address: u32, value: u8) {
        self.bytes[Self::index(address)] = value;
    }

    /// Big-endian word.
    pub fn w(&self, address: u32) -> u16 {
        u16::from_be_bytes([self.b(address), self.b(address + 1)])
    }

    pub fn set_w(&mut self, address: u32, value: u16) {
        let [hi, lo] = value.to_be_bytes();
        self.set_b(address, hi);
        self.set_b(address + 1, lo);
    }

    /// Big-endian long.
    pub fn l(&self, address: u32) -> u32 {
        (u32::from(self.w(address)) << 16) | u32::from(self.w(address + 2))
    }

    pub fn set_l(&mut self, address: u32, value: u32) {
        self.set_w(address, (value >> 16) as u16);
        self.set_w(address + 2, value as u16);
    }

    pub fn update_b(&mut self, address: u32, f: impl FnOnce(u8) -> u8) {
        let value = f(self.b(address));
        self.set_b(address, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_endian_accessors() {
        let mut ram = Ram::default();
        ram.set_l(0x40_0100, 0x1234_5678);
        assert_eq!(ram.w(0x40_0100), 0x1234);
        assert_eq!(ram.b(0x40_0103), 0x78);
        ram.update_b(0x40_0103, |v| v.wrapping_add(0x90));
        assert_eq!(ram.l(0x40_0100), 0x1234_5608);
        assert_eq!(ram.image()[0x100], 0x12);
    }
}
