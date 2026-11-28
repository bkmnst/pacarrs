//! Streaming little-endian PCM capture before host resampling.
use anyhow::{Result, ensure};
use std::{
    fs::File,
    io::{BufWriter, Seek, SeekFrom, Write},
    path::Path,
};

pub struct Writer {
    file: BufWriter<File>,
    bytes: u64,
}
impl Writer {
    pub fn create(path: &Path) -> Result<Self> {
        let mut file = BufWriter::new(File::create(path)?);
        file.write_all(&[0; 44])?;
        Ok(Self { file, bytes: 0 })
    }
    pub fn write(&mut self, frames: &[[i16; 2]]) -> Result<()> {
        for frame in frames {
            for sample in frame {
                self.file.write_all(&sample.to_le_bytes())?;
            }
        }
        self.bytes += frames.len() as u64 * 4;
        Ok(())
    }
    pub fn finish(mut self) -> Result<()> {
        ensure!(
            self.bytes <= u64::from(u32::MAX - 36),
            "WAV exceeds RIFF size limit"
        );
        let size = self.bytes as u32;
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(b"RIFF")?;
        self.file.write_all(&(36 + size).to_le_bytes())?;
        self.file.write_all(b"WAVEfmt ")?;
        self.file.write_all(&16u32.to_le_bytes())?;
        self.file.write_all(&1u16.to_le_bytes())?;
        self.file.write_all(&2u16.to_le_bytes())?;
        self.file.write_all(&85_333u32.to_le_bytes())?;
        self.file.write_all(&(85_333u32 * 4).to_le_bytes())?;
        self.file.write_all(&4u16.to_le_bytes())?;
        self.file.write_all(&16u16.to_le_bytes())?;
        self.file.write_all(b"data")?;
        self.file.write_all(&size.to_le_bytes())?;
        self.file.flush()?;
        Ok(())
    }
}
