//! Known ROM sets for Namco Classic Collection Vol. 2.
//!
//! All sizes, CRC-32 and SHA-1 values, and region placements are transcribed
//! from MAME 0.276 `src/mame/namco/namcond1.cpp` (`ROM_START( ncv2 )` and
//! `ROM_START( ncv2j )`).  Files are identified by SHA-1, so archives whose
//! member names differ from MAME's (for example `ncs1cg1.10e` instead of
//! `ncs1cg1.10f`) are still recognised.

/// A CPU- or device-visible memory region assembled from ROM files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Region {
    /// 68000 program space `0x000000..0x100000`, big-endian words.
    MainCpu,
    /// H8/3002 program space `0x000000..0x080000` (sound, I/O, protection
    /// handshake), big-endian.
    Mcu,
    /// YGV608 pattern (character generator) ROM as seen by the VDP.
    Graphics,
    /// C352 sample ROM.
    Samples,
}

impl Region {
    pub const ALL: [Region; 4] = [
        Region::MainCpu,
        Region::Mcu,
        Region::Graphics,
        Region::Samples,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Region::MainCpu => "maincpu",
            Region::Mcu => "mcu",
            Region::Graphics => "ygv608",
            Region::Samples => "c352",
        }
    }
}

/// Description of one physical ROM chip image.
#[derive(Debug, Clone, Copy)]
pub struct RomFileSpec {
    /// File name used by MAME.
    pub name: &'static str,
    /// Other names seen in the wild for the same dump.
    pub alt_names: &'static [&'static str],
    pub size: usize,
    pub crc32: u32,
    pub sha1: &'static str,
    pub region: Region,
    /// Every offset the image is copied to.  More than one entry corresponds
    /// to MAME's `ROM_RELOAD` (address-line mirroring on the board).
    pub placements: &'static [usize],
}

/// A complete ROM set (one MAME driver entry).
#[derive(Debug)]
pub struct RomSetSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub files: &'static [RomFileSpec],
    /// Size of each region, in [`Region::ALL`] order.
    pub region_sizes: [usize; 4],
}

impl RomSetSpec {
    pub fn region_size(&self, region: Region) -> usize {
        let index = Region::ALL
            .iter()
            .position(|&r| r == region)
            .expect("known region");
        self.region_sizes[index]
    }
}

const KIB: usize = 1024;
const MIB: usize = 1024 * KIB;

const SUB: RomFileSpec = RomFileSpec {
    name: "ncs1sub.1d",
    alt_names: &[],
    size: 512 * KIB,
    crc32: 0x365c_adbf,
    sha1: "7263220e1630239e3e88b828c00389d02628bd7d",
    region: Region::Mcu,
    placements: &[0],
};

const CG0: RomFileSpec = RomFileSpec {
    name: "ncs1cg0.10e",
    alt_names: &[],
    size: 2 * MIB,
    crc32: 0xfdd2_4dbe,
    sha1: "4dceaae3d853075f58a7408be879afc91d80292e",
    region: Region::Graphics,
    placements: &[0x000000, 0x200000],
};

const CG1: RomFileSpec = RomFileSpec {
    name: "ncs1cg1.10f",
    alt_names: &["ncs1cg1.10e"],
    size: 2 * MIB,
    crc32: 0x007b_19de,
    sha1: "d3c093543511ec1dd2f8be6db45f33820123cabc",
    region: Region::Graphics,
    placements: &[0x400000, 0x600000],
};

const VOICE: RomFileSpec = RomFileSpec {
    name: "ncs1voic.7c",
    alt_names: &[],
    size: 2 * MIB,
    crc32: 0xed05_fd88,
    sha1: "ad88632c89a9946708fc6b4c9247e1bae9b2944b",
    region: Region::Samples,
    placements: &[0],
};

/// Namco Classic Collection Vol.2 (World, version 1.10 per MAME).
pub static NCV2: RomSetSpec = RomSetSpec {
    name: "ncv2",
    description: "Namco Classic Collection Vol.2",
    files: &[
        RomFileSpec {
            name: "ncs2main0.14e",
            alt_names: &[],
            size: 512 * KIB,
            crc32: 0xfb8a_4123,
            sha1: "47acdfe9b5441d0e3649aaa9780e676f760c4e42",
            region: Region::MainCpu,
            placements: &[0x00000],
        },
        RomFileSpec {
            name: "ncs2main1.13e",
            alt_names: &[],
            size: 512 * KIB,
            crc32: 0x7a5e_f23b,
            sha1: "0408742424a6abad512b5baff63409fe44353e10",
            region: Region::MainCpu,
            placements: &[0x80000],
        },
        SUB,
        CG0,
        CG1,
        VOICE,
    ],
    region_sizes: [MIB, 512 * KIB, 8 * MIB, 2 * MIB],
};

/// Namco Classic Collection Vol.2 (Japan).
///
/// MAME declares a 16 MiB `c352` region for this set but loads the same
/// 2 MiB voice ROM; only the loaded 2 MiB are kept here (see
/// `docs/research.md`, "Open questions").
pub static NCV2J: RomSetSpec = RomSetSpec {
    name: "ncv2j",
    description: "Namco Classic Collection Vol.2 (Japan)",
    files: &[
        RomFileSpec {
            name: "ncs1main0.14e",
            alt_names: &[],
            size: 512 * KIB,
            crc32: 0x9999_1192,
            sha1: "e0b0e15ae23560b77119b3d3e4b2d2bb9d8b36c9",
            region: Region::MainCpu,
            placements: &[0x00000],
        },
        RomFileSpec {
            name: "ncs1main1.13e",
            alt_names: &[],
            size: 512 * KIB,
            crc32: 0xaf4b_a4f6,
            sha1: "ff5adfdd462cfd3f17fbe2401dfc88ff8c71b6f8",
            region: Region::MainCpu,
            placements: &[0x80000],
        },
        SUB,
        CG0,
        CG1,
        VOICE,
    ],
    region_sizes: [MIB, 512 * KIB, 8 * MIB, 2 * MIB],
};

/// All supported sets, in order of preference.
pub static KNOWN_SETS: [&RomSetSpec; 2] = [&NCV2, &NCV2J];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placements_fit_regions_and_do_not_overlap() {
        for set in KNOWN_SETS {
            for region in Region::ALL {
                let size = set.region_size(region);
                let mut covered = vec![false; size];
                for file in set.files.iter().filter(|f| f.region == region) {
                    for &offset in file.placements {
                        assert!(
                            offset + file.size <= size,
                            "{} overflows {}",
                            file.name,
                            region.name()
                        );
                        for flag in &mut covered[offset..offset + file.size] {
                            assert!(!*flag, "{} overlaps in {}", file.name, region.name());
                            *flag = true;
                        }
                    }
                }
                assert!(
                    covered.iter().all(|&c| c),
                    "{} has gaps in {}",
                    set.name,
                    region.name()
                );
            }
        }
    }

    #[test]
    fn hashes_are_well_formed() {
        for set in KNOWN_SETS {
            for file in set.files {
                assert_eq!(file.sha1.len(), 40);
                assert!(
                    file.sha1
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                );
            }
        }
    }
}
