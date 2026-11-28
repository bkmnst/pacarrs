//! Save and restore the board's logical AT28C16 image.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};

pub type Eeprom = [u8; 0x800];

pub fn read_eeprom(path: &Path) -> Result<Option<Eeprom>> {
    match fs::read(path) {
        Ok(data) => match data.try_into() {
            Ok(image) => Ok(Some(image)),
            Err(data) => bail!(
                "{} is {} bytes; expected a 2048-byte EEPROM image",
                path.display(),
                data.len()
            ),
        },
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("reading {}", path.display())),
    }
}

pub fn save_eeprom(path: &Path, image: &Eeprom) -> Result<()> {
    let write = || -> std::io::Result<()> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        let mut name = path.as_os_str().to_owned();
        name.push(format!(".{}.tmp", std::process::id()));
        let temp = std::path::PathBuf::from(name);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        let result = file.write_all(image).and_then(|()| file.sync_all());
        drop(file);
        let result = result.and_then(|()| fs::rename(&temp, path));
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    };
    write().with_context(|| format!("saving EEPROM to {}", path.display()))
}
