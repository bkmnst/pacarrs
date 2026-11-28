//! Versioned dev-only mismatch snapshots; contains no ROM data.
use anyhow::{Result, ensure};
use ncv2_core::system::Machine;
use ncv2_oracle::Registers;
use std::io::{Read, Write};
use std::path::Path;

pub struct Dump {
    pub machine: Machine,
    pub registers: Registers,
    pub handler: u32,
    pub task: u32,
    pub frame: u64,
    pub hook: bool,
}

impl Dump {
    pub fn write(&self, path: &Path) -> Result<()> {
        let mut f = std::fs::File::create(path)?;
        f.write_all(b"NCV2DMP1")?;
        f.write_all(&self.frame.to_le_bytes())?;
        for value in [
            self.handler,
            self.task,
            u32::from(self.hook),
            u32::from(self.machine.gfx_bank),
        ]
        .into_iter()
        .chain(self.machine.residue.d)
        .chain(self.machine.residue.a)
        .chain(self.registers.d)
        .chain(self.registers.a)
        .chain([self.registers.sp, u32::from(self.registers.sr)])
        {
            f.write_all(&value.to_le_bytes())?;
        }
        f.write_all(self.machine.ram.image())?;
        f.write_all(&self.machine.eeprom[..])?;
        f.write_all(&self.machine.vdp.snapshot())?;
        Ok(())
    }

    pub fn read(path: &Path) -> Result<Self> {
        let mut bytes = &std::fs::read(path)?[..];
        let mut magic = [0; 8];
        bytes.read_exact(&mut magic)?;
        ensure!(&magic == b"NCV2DMP1", "unsupported dump format");
        let mut frame = [0; 8];
        bytes.read_exact(&mut frame)?;
        let mut word = || -> Result<u32> {
            let mut value = [0; 4];
            bytes.read_exact(&mut value)?;
            Ok(u32::from_le_bytes(value))
        };
        let handler = word()?;
        let task = word()?;
        let hook = word()? != 0;
        let mut machine = Machine {
            gfx_bank: word()? as u8,
            ..Machine::default()
        };
        for v in machine
            .residue
            .d
            .iter_mut()
            .chain(machine.residue.a.iter_mut())
        {
            *v = word()?;
        }
        let mut registers = Registers::default();
        for v in registers.d.iter_mut().chain(registers.a.iter_mut()) {
            *v = word()?;
        }
        registers.sp = word()?;
        registers.sr = word()? as u16;
        bytes.read_exact(machine.ram.image_mut())?;
        bytes.read_exact(&mut machine.eeprom[..])?;
        machine.vdp = ncv2_graphics::VdpPorts::from_snapshot(bytes)
            .ok_or_else(|| anyhow::anyhow!("invalid VDP snapshot"))?;
        Ok(Self {
            machine,
            registers,
            handler,
            task,
            frame: u64::from_le_bytes(frame),
            hook,
        })
    }
}
