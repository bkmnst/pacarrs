//! Loader for MAME reference captures (`tools/mame/capture.lua`).
//!
//! A capture directory holds the raw YGV608 tables, a `video-state.txt`
//! manifest of MAME device fields, optionally `shared-ram.bin`, and MAME's
//! own screenshot `mame-reference.png`.  Captures are derived from the ROMs
//! and are never committed to the repository.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::ygv608::{PlaneMode, Priority, Ygv608State};

pub const FORMAT: &str = "reversenamco-ygv608-capture-v1";

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("cannot read {path}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{0}")]
    Format(String),
}

/// One captured frame.
#[derive(Debug, Clone)]
pub struct Capture {
    pub frame: u64,
    pub maincpu_pc: u32,
    pub video: Ygv608State,
    /// 68000 view of `0x400000..0x410000`, if captured.
    pub shared_ram: Option<Vec<u8>>,
    pub directory: PathBuf,
}

fn read(path: &Path) -> Result<Vec<u8>, CaptureError> {
    std::fs::read(path).map_err(|source| CaptureError::Io {
        path: path.to_owned(),
        source,
    })
}

fn read_exact<const N: usize>(dir: &Path, name: &str) -> Result<[u8; N], CaptureError> {
    let data = read(&dir.join(name))?;
    data.try_into().map_err(|d: Vec<u8>| {
        CaptureError::Format(format!("{name}: expected {N} bytes, found {}", d.len()))
    })
}

fn parse_manifest(text: &str) -> Result<BTreeMap<String, i64>, CaptureError> {
    let mut values = BTreeMap::new();
    let mut format_ok = false;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| CaptureError::Format(format!("bad manifest line {line:?}")))?;
        if key == "format" {
            format_ok = value == FORMAT;
            continue;
        }
        let parsed = if let Some(hex) = value.strip_prefix("0x") {
            i64::from_str_radix(hex, 16)
        } else {
            value.parse()
        }
        .map_err(|_| CaptureError::Format(format!("bad value for {key}: {value:?}")))?;
        values.insert(key.to_owned(), parsed);
    }
    if !format_ok {
        return Err(CaptureError::Format(format!(
            "manifest is not in format {FORMAT}"
        )));
    }
    Ok(values)
}

impl Capture {
    pub fn load(dir: &Path) -> Result<Capture, CaptureError> {
        let manifest_path = dir.join("video-state.txt");
        let text = String::from_utf8(read(&manifest_path)?)
            .map_err(|_| CaptureError::Format("manifest is not UTF-8".into()))?;
        let values = parse_manifest(&text)?;
        let get = |key: &str| -> Result<i64, CaptureError> {
            values
                .get(key)
                .copied()
                .ok_or_else(|| CaptureError::Format(format!("manifest lacks {key}")))
        };
        let byte = |key: &str| -> Result<u8, CaptureError> {
            u8::try_from(get(key)?).map_err(|_| CaptureError::Format(format!("{key} out of range")))
        };
        let flag = |key: &str| -> Result<bool, CaptureError> { Ok(get(key)? != 0) };

        let mut video = Ygv608State {
            pattern_names: read_exact(dir, "pattern-name-table.bin")?,
            sprite_attributes: read_exact(dir, "sprite-attribute-table.bin")?,
            mode: PlaneMode::from_bits(byte("m_md")?),
            page_size_32x64: flag("m_page_size")?,
            pattern_size: byte("m_pattern_size")?,
            h_div_size: byte("m_h_div_size")?,
            v_div_size: byte("m_v_div_size")?,
            display_enable: flag("m_dspe")?,
            pattern_flip: flag("m_flip")?,
            roz_enable: flag("m_zron")?,
            sprite_disable: flag("m_sprite_disable")?,
            sprite_aux_selects_flip: flag("m_sprite_aux_mode")?,
            sprite_aux: byte("m_sprite_aux_reg")?,
            mosaic_a: byte("m_mosaic_aplane")?,
            mosaic_b: byte("m_mosaic_bplane")?,
            sprite_bank: byte("m_sprite_bank")?,
            plane_a_transparent: flag("m_planeA_trans_enable")?,
            plane_b_transparent: flag("m_planeB_trans_enable")?,
            priority: Priority::from_bits(byte("m_priority_mode")?),
            plane_a_colour_fetch: byte("m_planeA_color_fetch")?,
            plane_b_colour_fetch: byte("m_planeB_color_fetch")?,
            sprite_colour_fetch: byte("m_sprite_color_fetch")?,
            border_colour: byte("m_border_color")?,
            gfx_bank: byte("m_namcond1_gfxbank")?,
            width: get("screen_width")? as usize,
            height: get("screen_height")? as usize,
            ..Default::default()
        };
        let scroll: [u8; 512] = read_exact(dir, "scroll-data-table.bin")?;
        video.scroll[0].copy_from_slice(&scroll[..256]);
        video.scroll[1].copy_from_slice(&scroll[256..]);
        let palette: [u8; 768] = read_exact(dir, "colour-palette.bin")?;
        for (entry, rgb) in video.palette.iter_mut().zip(palette.chunks_exact(3)) {
            entry.copy_from_slice(rgb);
        }
        // MAME's m_base_addr[2][8], flattened in the manifest.
        for (plane, bases) in video.base_addr.iter_mut().enumerate() {
            for (index, base) in bases.iter_mut().enumerate() {
                *base = byte(&format!("m_base_addr[{}]", plane * 8 + index))?;
            }
        }
        if video.width == 0 || video.height == 0 || video.width > 1024 || video.height > 1024 {
            return Err(CaptureError::Format(format!(
                "implausible screen {}x{}",
                video.width, video.height
            )));
        }

        // MAME caches several derived fields; they must agree with ours.
        let (page_x, page_y) = video.page_dims();
        let derived = [
            ("m_bits16", i64::from(video.mode.uses_16bit_names())),
            ("m_page_x", page_x as i64),
            ("m_page_y", page_y as i64),
            ("m_pny_shift", i64::from(video.pny_shift())),
            ("m_base_y_shift", i64::from(video.base_y_shift())),
            ("m_na8_mask", i64::from(video.na8_mask())),
            ("m_col_shift", i64::from(video.col_shift())),
        ];
        for (key, ours) in derived {
            let theirs = get(key)?;
            if theirs != ours {
                return Err(CaptureError::Format(format!(
                    "{key}: MAME has {theirs}, derived {ours}"
                )));
            }
        }

        let ram_path = dir.join("shared-ram.bin");
        let shared_ram = if ram_path.exists() {
            let ram = read(&ram_path)?;
            if ram.len() != 0x10000 {
                return Err(CaptureError::Format("shared-ram.bin must be 64 KiB".into()));
            }
            Some(ram)
        } else {
            None
        };

        Ok(Capture {
            frame: get("frame")? as u64,
            maincpu_pc: get("maincpu_pc")? as u32,
            video,
            shared_ram,
            directory: dir.to_owned(),
        })
    }

    pub fn reference_png(&self) -> PathBuf {
        self.directory.join("mame-reference.png")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_parsing() {
        let values =
            parse_manifest(&format!("format={FORMAT}\nframe=12\nmaincpu_pc=0x2502\n")).unwrap();
        assert_eq!(values["frame"], 12);
        assert_eq!(values["maincpu_pc"], 0x2502);
        assert!(parse_manifest("frame=1\n").is_err());
        assert!(parse_manifest(&format!("format={FORMAT}\nbroken\n")).is_err());
    }
}
