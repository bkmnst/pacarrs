//! ROM loading and validation for Namco Classic Collection Vol. 2.
//!
//! The user supplies either a MAME-style ZIP archive (`ncv2.zip`), a
//! directory containing one, or a directory of loose ROM files.  Every
//! candidate file is hashed and matched against the known sets in
//! [`spec::KNOWN_SETS`] by SHA-1; names are only used to explain mismatches.
//! Nothing from the ROMs is ever embedded in the program.
//!
//! The assembled regions are byte-for-byte equivalent to MAME's memory
//! regions for the same driver (see [`spec`]).

pub mod spec;
pub mod zip;

use std::fmt;
use std::path::{Path, PathBuf};

pub use spec::{KNOWN_SETS, Region, RomFileSpec, RomSetSpec};

/// Loose files larger than this are ignored when scanning a directory.
const MAX_LOOSE_FILE: u64 = 16 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum RomError {
    #[error("cannot read {path}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("ZIP archive error: {0}")]
    Zip(String),
    #[error("no ROM files found at {0}")]
    NothingFound(PathBuf),
    #[error("ROM set is incomplete or corrupt:\n{0}")]
    Invalid(Box<ValidationReport>),
}

/// A file offered for matching, with its hashes.
#[derive(Debug, Clone)]
pub struct Candidate {
    /// Where it came from, e.g. `ncv2.zip:ncs1sub.1d` or a file path.
    pub origin: String,
    /// The bare file name used for name-based diagnostics.
    pub name: String,
    pub crc32: u32,
    pub sha1: String,
    pub data: Vec<u8>,
}

impl Candidate {
    pub fn new(origin: String, name: String, data: Vec<u8>) -> Self {
        let crc32 = crc32fast::hash(&data);
        let sha1 = sha1_smol::Sha1::from(&data).digest().to_string();
        Candidate {
            origin,
            name,
            crc32,
            sha1,
            data,
        }
    }
}

/// Outcome for one expected ROM file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileStatus {
    /// Found with the correct SHA-1 (and therefore size and CRC).
    Ok { origin: String },
    /// A file with the expected name exists but its contents differ.
    BadDump {
        origin: String,
        size: usize,
        crc32: u32,
        sha1: String,
    },
    /// No file with the right contents or name was found.
    Missing,
}

/// Validation result for one ROM set.
#[derive(Debug, Clone)]
pub struct ValidationReport {
    pub set: &'static RomSetSpec,
    pub files: Vec<(&'static RomFileSpec, FileStatus)>,
    /// Candidates that did not match any file of this set.
    pub unused: Vec<String>,
}

impl ValidationReport {
    pub fn is_complete(&self) -> bool {
        self.files
            .iter()
            .all(|(_, status)| matches!(status, FileStatus::Ok { .. }))
    }

    fn ok_count(&self) -> usize {
        self.files
            .iter()
            .filter(|(_, s)| matches!(s, FileStatus::Ok { .. }))
            .count()
    }
}

impl fmt::Display for ValidationReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "set {} ({})", self.set.name, self.set.description)?;
        for (spec, status) in &self.files {
            match status {
                FileStatus::Ok { origin } => writeln!(
                    f,
                    "  OK       {:<14} {:>8} bytes  crc {:08x}  from {origin}",
                    spec.name, spec.size, spec.crc32
                )?,
                FileStatus::BadDump {
                    origin,
                    size,
                    crc32,
                    sha1,
                } => writeln!(
                    f,
                    "  BAD      {:<14} expected {} bytes crc {:08x} sha1 {}; \
                     {origin} has {size} bytes crc {crc32:08x} sha1 {sha1}",
                    spec.name, spec.size, spec.crc32, spec.sha1
                )?,
                FileStatus::Missing => writeln!(
                    f,
                    "  MISSING  {:<14} {:>8} bytes  crc {:08x}  sha1 {}",
                    spec.name, spec.size, spec.crc32, spec.sha1
                )?,
            }
        }
        for name in &self.unused {
            writeln!(f, "  unused   {name}")?;
        }
        Ok(())
    }
}

/// Validate a pool of candidates against one set.
pub fn validate(set: &'static RomSetSpec, candidates: &[Candidate]) -> ValidationReport {
    let mut used = vec![false; candidates.len()];
    let mut files = Vec::with_capacity(set.files.len());
    for spec in set.files {
        let names_match = |c: &Candidate| {
            c.name.eq_ignore_ascii_case(spec.name)
                || spec
                    .alt_names
                    .iter()
                    .any(|n| c.name.eq_ignore_ascii_case(n))
        };
        // Prefer a hash match whose name also matches, then any hash match.
        let by_hash = candidates
            .iter()
            .enumerate()
            .filter(|(_, c)| c.sha1 == spec.sha1 && c.data.len() == spec.size)
            .max_by_key(|(_, c)| names_match(c));
        let status = if let Some((index, candidate)) = by_hash {
            used[index] = true;
            FileStatus::Ok {
                origin: candidate.origin.clone(),
            }
        } else if let Some((index, candidate)) =
            candidates.iter().enumerate().find(|(_, c)| names_match(c))
        {
            used[index] = true;
            FileStatus::BadDump {
                origin: candidate.origin.clone(),
                size: candidate.data.len(),
                crc32: candidate.crc32,
                sha1: candidate.sha1.clone(),
            }
        } else {
            FileStatus::Missing
        };
        files.push((spec, status));
    }
    let unused = candidates
        .iter()
        .zip(&used)
        .filter(|(_, used)| !**used)
        .map(|(c, _)| c.origin.clone())
        .collect();
    ValidationReport { set, files, unused }
}

/// Validate against every known set and return the best match first.
pub fn identify(candidates: &[Candidate]) -> Vec<ValidationReport> {
    let mut reports: Vec<_> = KNOWN_SETS
        .iter()
        .map(|set| validate(set, candidates))
        .collect();
    // Stable sort keeps KNOWN_SETS order (ncv2 first) on ties.
    reports.sort_by_key(|r| std::cmp::Reverse(r.ok_count()));
    reports
}

fn read_file(path: &Path) -> Result<Vec<u8>, RomError> {
    std::fs::read(path).map_err(|source| RomError::Io {
        path: path.to_owned(),
        source,
    })
}

fn candidates_from_zip(path: &Path) -> Result<Vec<Candidate>, RomError> {
    let archive = read_file(path)?;
    let label = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let members = zip::read_zip(&archive).map_err(|e| match e {
        RomError::Zip(message) => RomError::Zip(format!("{label}: {message}")),
        other => other,
    })?;
    Ok(members
        .into_iter()
        .map(|m| {
            let name = m.name.rsplit('/').next().unwrap_or(&m.name).to_owned();
            Candidate::new(format!("{label}:{}", m.name), name, m.data)
        })
        .collect())
}

fn is_zip(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

/// Gather candidate files from a ZIP archive or a directory.
///
/// A directory is scanned non-recursively for `*.zip` archives and loose
/// files, and also its `ncv2/` and `ncv2j/` subdirectories (MAME's
/// unzipped layout).
pub fn gather_candidates(path: &Path) -> Result<Vec<Candidate>, RomError> {
    let metadata = std::fs::metadata(path).map_err(|source| RomError::Io {
        path: path.to_owned(),
        source,
    })?;
    if metadata.is_file() {
        return if is_zip(path) {
            candidates_from_zip(path)
        } else {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            Ok(vec![Candidate::new(
                path.display().to_string(),
                name,
                read_file(path)?,
            )])
        };
    }

    let mut candidates = Vec::new();
    let mut directories = vec![path.to_owned()];
    for sub in ["ncv2", "ncv2j"] {
        let dir = path.join(sub);
        if dir.is_dir() {
            directories.push(dir);
        }
    }
    for dir in directories {
        let entries = std::fs::read_dir(&dir).map_err(|source| RomError::Io {
            path: dir.clone(),
            source,
        })?;
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for entry in paths {
            let Ok(meta) = std::fs::metadata(&entry) else {
                continue;
            };
            if !meta.is_file() || meta.len() > MAX_LOOSE_FILE {
                continue;
            }
            let file_name = entry
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if file_name.starts_with("._") {
                continue; // macOS resource-fork metadata
            }
            if is_zip(&entry) {
                candidates.extend(candidates_from_zip(&entry)?);
            } else {
                candidates.push(Candidate::new(
                    entry.display().to_string(),
                    file_name,
                    read_file(&entry)?,
                ));
            }
        }
    }
    if candidates.is_empty() {
        return Err(RomError::NothingFound(path.to_owned()));
    }
    Ok(candidates)
}

/// The assembled, validated memory regions of one ROM set.
#[derive(Clone)]
pub struct RomSet {
    pub spec: &'static RomSetSpec,
    pub maincpu: Box<[u8]>,
    pub mcu: Box<[u8]>,
    pub graphics: Box<[u8]>,
    pub samples: Box<[u8]>,
}

impl fmt::Debug for RomSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RomSet")
            .field("set", &self.spec.name)
            .finish_non_exhaustive()
    }
}

impl RomSet {
    /// Load a ZIP already held in memory, without filesystem access.
    pub fn load_zip_bytes(
        origin: &str,
        data: &[u8],
    ) -> Result<(RomSet, ValidationReport), RomError> {
        let members = zip::read_zip(data)?;
        let candidates: Vec<_> = members
            .into_iter()
            .map(|m| {
                let name = m.name.rsplit('/').next().unwrap_or(&m.name).to_owned();
                Candidate::new(format!("{origin}:{}", m.name), name, m.data)
            })
            .collect();
        Self::load_candidates(&candidates)
    }

    /// Load, validate and assemble the best-matching set found at `path`.
    pub fn load(path: &Path) -> Result<(RomSet, ValidationReport), RomError> {
        let candidates = gather_candidates(path)?;
        Self::load_candidates(&candidates)
    }

    /// Validate and assemble candidates supplied by a platform.
    pub fn load_candidates(
        candidates: &[Candidate],
    ) -> Result<(RomSet, ValidationReport), RomError> {
        let report = identify(candidates).remove(0);
        if !report.is_complete() {
            return Err(RomError::Invalid(Box::new(report)));
        }
        let set = RomSet::assemble(&report, candidates);
        Ok((set, report))
    }

    /// Assemble regions from a complete report.
    ///
    /// # Panics
    /// If the report is not complete or does not refer to `candidates`.
    pub fn assemble(report: &ValidationReport, candidates: &[Candidate]) -> RomSet {
        assert!(report.is_complete(), "cannot assemble an incomplete set");
        let set = report.set;
        let mut regions: Vec<Vec<u8>> = Region::ALL
            .iter()
            .map(|&r| vec![0u8; set.region_size(r)])
            .collect();
        for (spec, _) in &report.files {
            let candidate = candidates
                .iter()
                .find(|c| c.sha1 == spec.sha1)
                .expect("validated file present");
            let index = Region::ALL
                .iter()
                .position(|&r| r == spec.region)
                .expect("known region");
            for &offset in spec.placements {
                regions[index][offset..offset + spec.size].copy_from_slice(&candidate.data);
            }
        }
        let mut regions = regions.into_iter().map(Vec::into_boxed_slice);
        RomSet {
            spec: set,
            maincpu: regions.next().expect("maincpu"),
            mcu: regions.next().expect("mcu"),
            graphics: regions.next().expect("graphics"),
            samples: regions.next().expect("samples"),
        }
    }

    pub fn region(&self, region: Region) -> &[u8] {
        match region {
            Region::MainCpu => &self.maincpu,
            Region::Mcu => &self.mcu,
            Region::Graphics => &self.graphics,
            Region::Samples => &self.samples,
        }
    }

    /// Big-endian 16-bit read from 68000 program space.
    pub fn main_u16(&self, address: u32) -> Option<u16> {
        be16(&self.maincpu, address as usize)
    }

    /// Big-endian 32-bit read from 68000 program space.
    pub fn main_u32(&self, address: u32) -> Option<u32> {
        be32(&self.maincpu, address as usize)
    }

    /// The 68000 reset vectors: (initial supervisor stack pointer, initial PC).
    pub fn reset_vectors(&self) -> (u32, u32) {
        (
            self.main_u32(0).expect("vector table"),
            self.main_u32(4).expect("vector table"),
        )
    }
}

pub fn be16(data: &[u8], offset: usize) -> Option<u16> {
    data.get(offset..offset + 2)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
}

pub fn be32(data: &[u8], offset: usize) -> Option<u32> {
    data.get(offset..offset + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// Location of the user's ROMs for integration tests and tools: the
/// `NCV2_ROM_PATH` environment variable, if set and existing.
pub fn rom_path_from_env() -> Option<PathBuf> {
    std::env::var_os("NCV2_ROM_PATH")
        .map(PathBuf::from)
        .filter(|p| p.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Synthetic files with the right names but wrong contents.
    fn fake(name: &str, size: usize) -> Candidate {
        Candidate::new(format!("test:{name}"), name.to_owned(), vec![0x5a; size])
    }

    /// Fabricate a set spec whose hashes match deterministic synthetic data,
    /// so assembly can be tested without real ROMs.
    fn synthetic() -> (&'static RomSetSpec, Vec<Candidate>) {
        fn leak<T>(value: T) -> &'static T {
            Box::leak(Box::new(value))
        }
        let datas: Vec<Vec<u8>> = (0u8..3)
            .map(|i| (0..8u32).map(|b| (b as u8) ^ (i * 0x11)).collect())
            .collect();
        let hashes: Vec<&'static str> = datas
            .iter()
            .map(|d| {
                &*Box::leak(
                    sha1_smol::Sha1::from(d)
                        .digest()
                        .to_string()
                        .into_boxed_str(),
                )
            })
            .collect();
        let files: &'static [RomFileSpec] = Box::leak(
            vec![
                RomFileSpec {
                    name: "a.bin",
                    alt_names: &[],
                    size: 8,
                    crc32: crc32fast::hash(&datas[0]),
                    sha1: hashes[0],
                    region: Region::MainCpu,
                    placements: &[0],
                },
                RomFileSpec {
                    name: "b.bin",
                    alt_names: &["b-alt.bin"],
                    size: 8,
                    crc32: crc32fast::hash(&datas[1]),
                    sha1: hashes[1],
                    region: Region::MainCpu,
                    placements: &[8],
                },
                RomFileSpec {
                    name: "g.bin",
                    alt_names: &[],
                    size: 8,
                    crc32: crc32fast::hash(&datas[2]),
                    sha1: hashes[2],
                    region: Region::Graphics,
                    placements: &[0, 8],
                },
            ]
            .into_boxed_slice(),
        );
        let set = leak(RomSetSpec {
            name: "synthetic",
            description: "test",
            files,
            region_sizes: [16, 0, 16, 0],
        });
        let candidates = vec![
            Candidate::new("t:x".into(), "renamed.bin".into(), datas[0].clone()),
            Candidate::new("t:b".into(), "b-alt.bin".into(), datas[1].clone()),
            Candidate::new("t:g".into(), "g.bin".into(), datas[2].clone()),
            Candidate::new("t:junk".into(), "junk".into(), vec![1, 2, 3]),
        ];
        (set, candidates)
    }

    #[test]
    fn matches_by_hash_and_assembles_with_reloads() {
        let (set, candidates) = synthetic();
        let report = validate(set, &candidates);
        assert!(report.is_complete(), "{report}");
        assert_eq!(report.unused, vec!["t:junk".to_owned()]);
        let roms = RomSet::assemble(&report, &candidates);
        assert_eq!(&roms.maincpu[..8], &candidates[0].data[..]);
        assert_eq!(&roms.maincpu[8..], &candidates[1].data[..]);
        assert_eq!(&roms.graphics[..8], &roms.graphics[8..]);
        assert_eq!(roms.main_u16(0), Some(u16::from_be_bytes([0, 1])));
        assert_eq!(roms.main_u32(14), None);
    }

    #[test]
    fn reports_missing_and_bad_dumps() {
        let candidates = vec![fake("ncs1sub.1d", 512 * 1024), fake("unrelated.txt", 10)];
        let reports = identify(&candidates);
        assert_eq!(reports[0].set.name, "ncv2");
        let report = &reports[0];
        assert!(!report.is_complete());
        let sub = report
            .files
            .iter()
            .find(|(s, _)| s.name == "ncs1sub.1d")
            .unwrap();
        assert!(matches!(sub.1, FileStatus::BadDump { .. }));
        let main0 = report
            .files
            .iter()
            .find(|(s, _)| s.name == "ncs2main0.14e")
            .unwrap();
        assert_eq!(main0.1, FileStatus::Missing);
        let text = report.to_string();
        assert!(
            text.contains("BAD") && text.contains("MISSING") && text.contains("unused"),
            "{text}"
        );
    }

    #[test]
    fn loads_from_directory_and_zip() {
        let (_, candidates) = synthetic();
        let dir = std::env::temp_dir().join(format!("ncv2-rom-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let zip = zip::tests::build_stored_zip(&[("inner/a.bin", &candidates[0].data)]);
        std::fs::write(dir.join("set.zip"), zip).unwrap();
        std::fs::write(dir.join("g.bin"), &candidates[2].data).unwrap();
        std::fs::write(dir.join("._g.bin"), b"resource fork").unwrap();
        let found = gather_candidates(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let names: Vec<_> = found.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["g.bin", "a.bin"]);
        assert_eq!(found[1].origin, "set.zip:inner/a.bin");
    }

    #[test]
    fn missing_path_is_an_io_error() {
        let error = gather_candidates(Path::new("/definitely/not/here")).unwrap_err();
        assert!(matches!(error, RomError::Io { .. }));
    }
}
