//! The YGV608 *port interface* as seen by the 68000, transcribed from MAME
//! 0.276 `ygv608.cpp` (`port_map`, `regs_map` and the P#/R# handlers).
//! Only the CPU-visible memories and pointers are modelled; rendering is
//! `ncv2-graphics`' job.

use crate::{PlaneMode, Priority, Ygv608State};

/// CPU-visible state of the VDP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VdpPorts {
    pub name_table: [u8; 4096],
    pub sprites: [u8; 256],
    pub scroll: [[u8; 256]; 2],
    pub palette: [[u8; 3]; 256],
    /// Raw register file (R#0..R#63) as last written.
    pub regs: [u8; 64],
    register_address: u8,
    register_autoinc_read: bool,
    register_autoinc_write: bool,
    md: u8,
    page_size: bool,
    xtile: u8,
    ytile: u8,
    xtile_autoinc: bool,
    ytile_autoinc: bool,
    plane_select: bool,
    p0_state: u8,
    name_base_read: usize,
    name_base_write: usize,
    sprite_address: u8,
    saar: bool,
    saaw: bool,
    scroll_address: u8,
    scar: bool,
    scaw: bool,
    scroll_plane: usize,
    palette_address: u8,
    colour_state_read: usize,
    colour_state_write: usize,
    cpar: bool,
    cpaw: bool,
    pub status: u8,
    pub system_control: u8,
}

impl VdpPorts {
    /// Complete portable port snapshot, including internal cursors, for dev replay.
    pub fn snapshot(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&self.name_table);
        bytes.extend_from_slice(&self.sprites);
        for row in self.scroll {
            bytes.extend_from_slice(&row);
        }
        for row in self.palette {
            bytes.extend_from_slice(&row);
        }
        bytes.extend_from_slice(&self.regs);
        bytes.push(self.register_address);
        bytes.push(self.register_autoinc_read as u8);
        bytes.push(self.register_autoinc_write as u8);
        bytes.push(self.md);
        bytes.push(self.page_size as u8);
        bytes.push(self.xtile);
        bytes.push(self.ytile);
        bytes.push(self.xtile_autoinc as u8);
        bytes.push(self.ytile_autoinc as u8);
        bytes.push(self.plane_select as u8);
        bytes.push(self.p0_state);
        bytes.extend_from_slice(&(self.name_base_read as u64).to_le_bytes());
        bytes.extend_from_slice(&(self.name_base_write as u64).to_le_bytes());
        bytes.push(self.sprite_address);
        bytes.push(self.saar as u8);
        bytes.push(self.saaw as u8);
        bytes.push(self.scroll_address);
        bytes.push(self.scar as u8);
        bytes.push(self.scaw as u8);
        bytes.extend_from_slice(&(self.scroll_plane as u64).to_le_bytes());
        bytes.push(self.palette_address);
        bytes.extend_from_slice(&(self.colour_state_read as u64).to_le_bytes());
        bytes.extend_from_slice(&(self.colour_state_write as u64).to_le_bytes());
        bytes.push(self.cpar as u8);
        bytes.push(self.cpaw as u8);
        bytes.push(self.status);
        bytes.push(self.system_control);
        bytes
    }

    /// Restore a snapshot produced by snapshot().
    pub fn from_snapshot(bytes: &[u8]) -> Option<Self> {
        let mut result = Self::default();
        if bytes.len() != result.snapshot().len() {
            return None;
        }
        let mut iter = bytes.iter().copied();
        let mut next = || iter.next();
        for value in &mut result.name_table {
            *value = next()?;
        }
        for value in &mut result.sprites {
            *value = next()?;
        }
        for row in &mut result.scroll {
            for value in row {
                *value = next()?;
            }
        }
        for row in &mut result.palette {
            for value in row {
                *value = next()?;
            }
        }
        for value in &mut result.regs {
            *value = next()?;
        }
        result.register_address = next()?;
        result.register_autoinc_read = next()? != 0;
        result.register_autoinc_write = next()? != 0;
        result.md = next()?;
        result.page_size = next()? != 0;
        result.xtile = next()?;
        result.ytile = next()?;
        result.xtile_autoinc = next()? != 0;
        result.ytile_autoinc = next()? != 0;
        result.plane_select = next()? != 0;
        result.p0_state = next()?;
        result.name_base_read = usize::try_from(u64::from_le_bytes(std::array::from_fn(|_| {
            next().unwrap_or(0)
        })))
        .ok()?;
        result.name_base_write = usize::try_from(u64::from_le_bytes(std::array::from_fn(|_| {
            next().unwrap_or(0)
        })))
        .ok()?;
        result.sprite_address = next()?;
        result.saar = next()? != 0;
        result.saaw = next()? != 0;
        result.scroll_address = next()?;
        result.scar = next()? != 0;
        result.scaw = next()? != 0;
        result.scroll_plane = usize::try_from(u64::from_le_bytes(std::array::from_fn(|_| {
            next().unwrap_or(0)
        })))
        .ok()?;
        result.palette_address = next()?;
        result.colour_state_read = usize::try_from(u64::from_le_bytes(std::array::from_fn(|_| {
            next().unwrap_or(0)
        })))
        .ok()?;
        result.colour_state_write =
            usize::try_from(u64::from_le_bytes(std::array::from_fn(|_| {
                next().unwrap_or(0)
            })))
            .ok()?;
        result.cpar = next()? != 0;
        result.cpaw = next()? != 0;
        result.status = next()?;
        result.system_control = next()?;
        Some(result)
    }
}

impl Default for VdpPorts {
    fn default() -> Self {
        VdpPorts {
            name_table: [0; 4096],
            sprites: [0; 256],
            scroll: [[0; 256]; 2],
            palette: [[0; 3]; 256],
            regs: [0; 64],
            register_address: 0,
            register_autoinc_read: false,
            register_autoinc_write: false,
            md: 0,
            page_size: false,
            xtile: 0,
            ytile: 0,
            xtile_autoinc: false,
            ytile_autoinc: false,
            plane_select: false,
            p0_state: 0,
            name_base_read: 0,
            name_base_write: 0,
            sprite_address: 0,
            saar: false,
            saaw: false,
            scroll_address: 0,
            scar: false,
            scaw: false,
            scroll_plane: 0,
            palette_address: 0,
            colour_state_read: 0,
            colour_state_write: 0,
            cpar: false,
            cpaw: false,
            status: 0,
            system_control: 0,
        }
    }
}

impl VdpPorts {
    /// A VDP already configured with R#7 MD and R#8 PGS, as the game leaves
    /// it before the routines under test run.
    pub fn with_mode(md: u8, page_size_32x64: bool) -> VdpPorts {
        let mut vdp = VdpPorts::default();
        vdp.write_register(7, (md & 3) << 1);
        vdp.write_register(8, u8::from(page_size_32x64));
        vdp
    }

    /// Snapshot the renderer's view of the current YGV608 state.
    ///
    /// Register decoding follows MAME 0.276's YGV608 write handlers. The
    /// ND-1 graphics bank is a separate board latch. A reset CRTC with zero
    /// visible size uses the standard ND-1 dimensions until programmed.
    pub fn display_state(&self, gfx_bank: u8) -> Ygv608State {
        let r = &self.regs;
        let bit = |register: usize, mask| r[register] & mask != 0;
        let mut base_addr = [[0; 8]; 2];
        for (plane, bases) in base_addr.iter_mut().enumerate() {
            for (pair, register) in bases.chunks_exact_mut(2).zip(&r[17 + 4 * plane..]) {
                pair.copy_from_slice(&[register & 7, (register >> 4) & 7]);
            }
        }
        let width = usize::from(r[40] & 0x3f) * 8;
        let height = usize::from(r[44] & 0x3f) * 8;
        let defaults = Ygv608State::default();
        Ygv608State {
            pattern_names: self.name_table,
            sprite_attributes: self.sprites,
            scroll: self.scroll,
            palette: self.palette,
            base_addr,
            mode: PlaneMode::from_bits(r[7] >> 1),
            page_size_32x64: bit(8, 1),
            pattern_size: r[9] >> 6,
            h_div_size: (r[9] >> 3) & 7,
            v_div_size: r[9] & 7,
            display_enable: bit(7, 1),
            pattern_flip: bit(7, 0x40),
            roz_enable: bit(7, 8),
            sprite_disable: bit(10, 0x10),
            sprite_aux_selects_flip: bit(10, 0x20),
            sprite_aux: r[10] >> 6,
            mosaic_a: r[10] & 3,
            mosaic_b: (r[10] >> 2) & 3,
            sprite_bank: r[6],
            plane_a_transparent: bit(11, 1),
            plane_b_transparent: bit(11, 2),
            priority: Priority::from_bits(r[11] >> 2),
            plane_a_colour_fetch: r[12] & 7,
            plane_b_colour_fetch: (r[12] >> 3) & 7,
            sprite_colour_fetch: r[12] >> 6,
            border_colour: r[13],
            gfx_bank,
            width: if width == 0 { defaults.width } else { width },
            height: if height == 0 { defaults.height } else { height },
        }
    }

    fn page_dims(&self) -> (u8, u8) {
        if self.md == 1 {
            (32, 32)
        } else if self.page_size {
            (32, 64)
        } else {
            (64, 32)
        }
    }

    fn bits16(&self) -> usize {
        usize::from(self.md != 0)
    }

    fn pny_shift(&self) -> usize {
        if self.page_dims().0 == 32 { 5 } else { 6 }
    }

    fn one_plane(&self) -> bool {
        self.md & 2 != 0
    }

    fn name_index(&self, base: usize) -> usize {
        let index = base
            + (((usize::from(self.ytile) << self.pny_shift()) + usize::from(self.xtile))
                << self.bits16())
            + usize::from(self.p0_state);
        // MAME logs and redirects out-of-range accesses to entry 0.
        if index > 4095 { 0 } else { index }
    }

    fn plane_b_base(&self) -> usize {
        (usize::from(self.page_dims().1) << self.pny_shift()) << self.bits16()
    }

    fn finish_name_access(&mut self) -> bool {
        self.p0_state += if self.md == 0 { 2 } else { 1 };
        if self.p0_state == 2 {
            self.autoincrement();
            self.p0_state = 0;
            return true;
        }
        false
    }

    fn autoincrement(&mut self) {
        let (page_x, page_y) = self.page_dims();
        let (mut x, mut y) = (self.xtile, self.ytile);
        if self.ytile_autoinc {
            y = if y == page_y - 1 { 0 } else { y + 1 };
            if y == 0 {
                x = if x == page_x - 1 { 0 } else { x + 1 };
                if x == 0 {
                    self.plane_select = !self.plane_select;
                }
            }
        } else if self.xtile_autoinc {
            x = if x == page_x - 1 { 0 } else { x + 1 };
            if x == 0 {
                y = if y == page_y - 1 { 0 } else { y + 1 };
                if y == 0 {
                    self.plane_select = !self.plane_select;
                }
            }
        } else {
            return;
        }
        self.xtile = x;
        self.ytile = y;
    }

    pub fn write(&mut self, port: u8, data: u8) {
        match port {
            0 => {
                if self.p0_state == 0 && !self.one_plane() && self.plane_select {
                    self.name_base_write = self.plane_b_base();
                }
                let index = self.name_index(self.name_base_write);
                self.name_table[index] = data;
                if self.finish_name_access() {
                    self.name_base_write = 0;
                }
            }
            1 => {
                self.sprites[usize::from(self.sprite_address)] = data;
                if self.saaw {
                    self.sprite_address = self.sprite_address.wrapping_add(1);
                }
            }
            2 => {
                self.scroll[self.scroll_plane][usize::from(self.scroll_address)] = data;
                if self.scaw {
                    self.scroll_address = self.scroll_address.wrapping_add(1);
                    if self.scroll_address == 0 {
                        self.scroll_plane ^= 1;
                    }
                }
            }
            3 => {
                self.palette[usize::from(self.palette_address)][self.colour_state_write] = data;
                self.colour_state_write += 1;
                if self.colour_state_write == 3 {
                    self.colour_state_write = 0;
                    if self.cpaw {
                        self.palette_address = self.palette_address.wrapping_add(1);
                    }
                }
            }
            4 => {
                let register = self.register_address & 0x3f;
                self.write_register(register, data);
                if self.register_autoinc_write {
                    self.register_address = (self.register_address + 1) & 0x3f;
                }
            }
            5 => {
                self.register_address = data & 0x3f;
                self.register_autoinc_read = data & 0x40 != 0;
                self.register_autoinc_write = data & 0x80 != 0;
            }
            6 => self.status &= !data,
            _ => self.system_control = data,
        }
    }

    pub fn read(&mut self, port: u8) -> u8 {
        match port {
            0 => {
                if self.p0_state == 0 && !self.one_plane() && self.plane_select {
                    self.name_base_read = self.plane_b_base();
                }
                let value = self.name_table[self.name_index(self.name_base_read)];
                if self.finish_name_access() {
                    self.name_base_read = 0;
                }
                value
            }
            1 => {
                let value = self.sprites[usize::from(self.sprite_address)];
                if self.saar {
                    self.sprite_address = self.sprite_address.wrapping_add(1);
                }
                value
            }
            2 => {
                let value = self.scroll[self.scroll_plane][usize::from(self.scroll_address)];
                if self.scar {
                    self.scroll_address = self.scroll_address.wrapping_add(1);
                    if self.scroll_address == 0 {
                        self.scroll_plane ^= 1;
                    }
                }
                value
            }
            3 => {
                let value = self.palette[usize::from(self.palette_address)][self.colour_state_read];
                self.colour_state_read += 1;
                if self.colour_state_read == 3 {
                    self.colour_state_read = 0;
                    if self.cpar {
                        self.palette_address = self.palette_address.wrapping_add(1);
                    }
                }
                value
            }
            4 => {
                let register = self.register_address & 0x3f;
                let value = self.read_register(register);
                if self.register_autoinc_read {
                    self.register_address = (self.register_address + 1) & 0x3f;
                }
                value
            }
            6 => self.status,
            7 => self.system_control,
            _ => 0,
        }
    }

    fn read_register(&self, register: u8) -> u8 {
        match register {
            0 => {
                (u8::from(self.ytile_autoinc) << 7)
                    | (u8::from(self.plane_select) << 6)
                    | self.ytile
            }
            1 => (u8::from(self.xtile_autoinc) << 7) | self.xtile,
            2 => {
                (u8::from(self.cpaw) << 7)
                    | (u8::from(self.cpar) << 6)
                    | ((self.scroll_plane as u8) << 4)
                    | (u8::from(self.scaw) << 3)
                    | (u8::from(self.scar) << 2)
                    | (u8::from(self.saaw) << 1)
                    | u8::from(self.saar)
            }
            3 => self.sprite_address,
            4 => self.scroll_address,
            5 => self.palette_address,
            other => self.regs[usize::from(other)],
        }
    }

    fn write_register(&mut self, register: u8, data: u8) {
        self.regs[usize::from(register)] = data;
        let (page_x, page_y) = self.page_dims();
        match register {
            0 => {
                self.ytile = data & 0x3f & (page_y - 1);
                self.ytile_autoinc = data & 0x80 != 0;
                self.plane_select = data & 0x40 != 0;
            }
            1 => {
                self.xtile = data & 0x3f & (page_x - 1);
                self.xtile_autoinc = data & 0x80 != 0;
            }
            2 => {
                self.saar = data & 0x01 != 0;
                self.saaw = data & 0x02 != 0;
                self.scar = data & 0x04 != 0;
                self.scaw = data & 0x08 != 0;
                self.scroll_plane = usize::from(data & 0x10 != 0);
                self.cpar = data & 0x40 != 0;
                self.cpaw = data & 0x80 != 0;
            }
            3 => self.sprite_address = data,
            4 => self.scroll_address = data,
            5 => self.palette_address = data,
            7 => {
                self.md = (data >> 1) & 3;
                // Changing mode resets the pattern-name byte state.
                self.p0_state = 0;
            }
            8 => self.page_size = data & 1 != 0,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sixteen_bit_name_writes_and_reads() {
        let mut vdp = VdpPorts::with_mode(2, false);
        vdp.write(5, 0xc0); // R#0, autoincrement
        vdp.write(4, 3); // y = 3
        vdp.write(4, 2); // x = 2
        vdp.write(0, 0x10);
        vdp.write(0, 0x14);
        assert_eq!(&vdp.name_table[((3 << 6) + 2) * 2..][..2], &[0x10, 0x14]);
        vdp.write(5, 0xc0);
        vdp.write(4, 3);
        vdp.write(4, 2);
        assert_eq!((vdp.read(0), vdp.read(0)), (0x10, 0x14));
    }

    #[test]
    fn x_autoincrement_wraps_rows() {
        let mut vdp = VdpPorts::with_mode(0, false);
        vdp.write(5, 0x80);
        vdp.write(4, 0); // y = 0
        vdp.write(4, 0x80 | 63); // x = 63, autoincrement X
        vdp.write(0, 1); // 8-bit names: one byte per entry
        vdp.write(0, 2);
        assert_eq!(vdp.name_table[63], 1);
        assert_eq!(vdp.name_table[64], 2); // wrapped to (x=0, y=1)
    }

    #[test]
    fn palette_autoincrement() {
        let mut vdp = VdpPorts::default();
        vdp.write(5, 2);
        vdp.write(4, 0x80); // CPAW
        vdp.write(5, 5);
        vdp.write(4, 31); // palette address
        for v in [1, 2, 3, 4, 5, 6] {
            vdp.write(3, v);
        }
        assert_eq!(vdp.palette[31], [1, 2, 3]);
        assert_eq!(vdp.palette[32], [4, 5, 6]);
    }
}
