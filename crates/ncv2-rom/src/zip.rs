//! Minimal, read-only ZIP archive reader.
//!
//! MAME ROM sets are distributed as plain ZIP archives whose members are
//! either stored or deflated.  Supporting exactly that subset keeps the
//! dependency surface small and lets every failure produce a precise message.
//! ZIP64, encryption, and multi-disk archives are rejected explicitly.

use crate::RomError;

const END_OF_CENTRAL_DIRECTORY: u32 = 0x0605_4b50;
const CENTRAL_DIRECTORY_ENTRY: u32 = 0x0201_4b50;
const LOCAL_FILE_HEADER: u32 = 0x0403_4b50;
/// Upper bound for a single member.  The largest ND-1 ROM is 4 MiB; anything
/// far beyond that is certainly not part of a supported set.
const MAX_MEMBER_SIZE: u32 = 64 * 1024 * 1024;

/// One member of a ZIP archive, with its contents already decompressed and
/// its CRC-32 verified against the central directory.
#[derive(Debug, Clone)]
pub struct ZipMember {
    pub name: String,
    pub data: Vec<u8>,
}

fn le16(data: &[u8], offset: usize) -> Result<u16, RomError> {
    data.get(offset..offset + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or_else(|| RomError::Zip(format!("truncated archive at offset {offset:#x}")))
}

fn le32(data: &[u8], offset: usize) -> Result<u32, RomError> {
    data.get(offset..offset + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| RomError::Zip(format!("truncated archive at offset {offset:#x}")))
}

fn find_end_record(data: &[u8]) -> Result<usize, RomError> {
    // The end record is 22 bytes plus an optional comment of up to 65535 bytes.
    if data.len() < 22 {
        return Err(RomError::Zip(
            "file is too small to be a ZIP archive".into(),
        ));
    }
    let earliest = data.len().saturating_sub(22 + 0xffff);
    (earliest..=data.len() - 22)
        .rev()
        .find(|&offset| le32(data, offset).ok() == Some(END_OF_CENTRAL_DIRECTORY))
        .ok_or_else(|| RomError::Zip("end-of-central-directory record not found".into()))
}

/// Parse and decompress every member of an in-memory ZIP archive.
pub fn read_zip(data: &[u8]) -> Result<Vec<ZipMember>, RomError> {
    let end = find_end_record(data)?;
    let disk = le16(data, end + 4)?;
    let cd_disk = le16(data, end + 6)?;
    let count = le16(data, end + 10)?;
    let cd_offset = le32(data, end + 16)?;
    if disk != 0 || cd_disk != 0 {
        return Err(RomError::Zip(
            "multi-disk archives are not supported".into(),
        ));
    }
    if count == 0xffff || cd_offset == 0xffff_ffff {
        return Err(RomError::Zip("ZIP64 archives are not supported".into()));
    }

    let mut cursor = cd_offset as usize;
    let mut members = Vec::with_capacity(count.into());
    for _ in 0..count {
        if le32(data, cursor)? != CENTRAL_DIRECTORY_ENTRY {
            return Err(RomError::Zip(format!(
                "bad central directory entry at {cursor:#x}"
            )));
        }
        let flags = le16(data, cursor + 8)?;
        let method = le16(data, cursor + 10)?;
        let crc = le32(data, cursor + 16)?;
        let compressed_size = le32(data, cursor + 20)?;
        let size = le32(data, cursor + 24)?;
        let name_len = usize::from(le16(data, cursor + 28)?);
        let extra_len = usize::from(le16(data, cursor + 30)?);
        let comment_len = usize::from(le16(data, cursor + 32)?);
        let local_offset = le32(data, cursor + 42)? as usize;
        let name_bytes = data
            .get(cursor + 46..cursor + 46 + name_len)
            .ok_or_else(|| RomError::Zip("member name is out of bounds".into()))?;
        let name = String::from_utf8_lossy(name_bytes).into_owned();
        cursor += 46 + name_len + extra_len + comment_len;

        if name.ends_with('/') {
            continue; // directory entry
        }
        if flags & 1 != 0 {
            return Err(RomError::Zip(format!(
                "{name}: encrypted members are not supported"
            )));
        }
        if size > MAX_MEMBER_SIZE || compressed_size > MAX_MEMBER_SIZE {
            return Err(RomError::Zip(format!(
                "{name}: member is implausibly large"
            )));
        }

        if le32(data, local_offset)? != LOCAL_FILE_HEADER {
            return Err(RomError::Zip(format!("{name}: bad local file header")));
        }
        let local_name_len = usize::from(le16(data, local_offset + 26)?);
        let local_extra_len = usize::from(le16(data, local_offset + 28)?);
        let start = local_offset + 30 + local_name_len + local_extra_len;
        let raw = data
            .get(start..start + compressed_size as usize)
            .ok_or_else(|| RomError::Zip(format!("{name}: compressed data is out of bounds")))?;

        let contents = match method {
            0 => raw.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, size as usize)
                .map_err(|e| RomError::Zip(format!("{name}: inflate failed: {e:?}")))?,
            other => {
                return Err(RomError::Zip(format!(
                    "{name}: unsupported compression method {other}"
                )));
            }
        };
        if contents.len() != size as usize {
            return Err(RomError::Zip(format!(
                "{name}: expected {size} bytes, decompressed {}",
                contents.len()
            )));
        }
        let actual_crc = crc32fast::hash(&contents);
        if actual_crc != crc {
            return Err(RomError::Zip(format!(
                "{name}: CRC mismatch (directory {crc:08x}, data {actual_crc:08x})"
            )));
        }
        members.push(ZipMember {
            name,
            data: contents,
        });
    }
    Ok(members)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Build a stored-only ZIP archive in memory (test helper).
    pub(crate) fn build_stored_zip(members: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data) in members {
            let offset = out.len() as u32;
            let crc = crc32fast::hash(data);
            let push_common = |buf: &mut Vec<u8>| {
                buf.extend_from_slice(&20u16.to_le_bytes()); // version needed
                buf.extend_from_slice(&0u16.to_le_bytes()); // flags
                buf.extend_from_slice(&0u16.to_le_bytes()); // method: stored
                buf.extend_from_slice(&0u32.to_le_bytes()); // time/date
                buf.extend_from_slice(&crc.to_le_bytes());
                buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
                buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
                buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
                buf.extend_from_slice(&0u16.to_le_bytes()); // extra length
            };
            out.extend_from_slice(&LOCAL_FILE_HEADER.to_le_bytes());
            push_common(&mut out);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);

            central.extend_from_slice(&CENTRAL_DIRECTORY_ENTRY.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes()); // version made by
            push_common(&mut central);
            central.extend_from_slice(&0u16.to_le_bytes()); // comment length
            central.extend_from_slice(&0u16.to_le_bytes()); // disk start
            central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
            central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let cd_offset = out.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&END_OF_CENTRAL_DIRECTORY.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(members.len() as u16).to_le_bytes());
        out.extend_from_slice(&(members.len() as u16).to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn reads_stored_members() {
        let zip = build_stored_zip(&[("a.bin", b"hello"), ("b.bin", &[1, 2, 3])]);
        let members = read_zip(&zip).unwrap();
        assert_eq!(members.len(), 2);
        assert_eq!(members[0].name, "a.bin");
        assert_eq!(members[0].data, b"hello");
        assert_eq!(members[1].data, [1, 2, 3]);
    }

    #[test]
    fn reads_deflated_member() {
        let payload: Vec<u8> = (0..10_000u32).map(|i| (i % 7) as u8).collect();
        let deflated = miniz_oxide::deflate::compress_to_vec(&payload, 6);
        let mut zip = build_stored_zip(&[("x.bin", &deflated)]);
        // Patch the stored entry into a deflated one: method, CRC and sizes.
        let crc = crc32fast::hash(&payload).to_le_bytes();
        let size = (payload.len() as u32).to_le_bytes();
        let local = 0;
        zip[local + 8..local + 10].copy_from_slice(&8u16.to_le_bytes());
        zip[local + 14..local + 18].copy_from_slice(&crc);
        zip[local + 22..local + 26].copy_from_slice(&size);
        let central = 30 + "x.bin".len() + deflated.len();
        zip[central + 10..central + 12].copy_from_slice(&8u16.to_le_bytes());
        zip[central + 16..central + 20].copy_from_slice(&crc);
        zip[central + 24..central + 28].copy_from_slice(&size);
        let members = read_zip(&zip).unwrap();
        assert_eq!(members[0].data, payload);
    }

    #[test]
    fn detects_crc_corruption() {
        let mut zip = build_stored_zip(&[("a.bin", b"hello")]);
        let data_offset = 30 + "a.bin".len();
        zip[data_offset] ^= 0xff;
        let error = read_zip(&zip).unwrap_err();
        assert!(error.to_string().contains("CRC mismatch"), "{error}");
    }

    #[test]
    fn rejects_garbage() {
        assert!(read_zip(b"not a zip at all, definitely not").is_err());
        assert!(read_zip(&[]).is_err());
    }
}
