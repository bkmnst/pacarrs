//! `ncv2-inspect`: verify and inspect a Namco Classic Collection Vol. 2 ROM
//! set, export decoded graphics, and compare native rendering with MAME.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use ncv2_graphics::capture::Capture;
use ncv2_graphics::{PatternRom, PatternSize, render_screen};
use ncv2_rom::{Region, RomSet, gather_candidates, identify};
use ncv2_tools::{read_png, write_png};

const USAGE: &str = "\
usage: ncv2-inspect <command> [args]

commands:
  verify <roms>                      validate a ROM zip/directory against known sets
  info <roms>                        summarise regions, vectors and known data
  strings <roms> [--min N]           list ASCII strings in the 68000 program
  crc <roms> START-END...            CRC-32 of 68000 program byte ranges (hex,
                                     end exclusive), for pinning routines
  atlas <roms> -o FILE [--size 8|16|32|64] [--first N] [--columns N] [--rows N]
                                     export 4bpp patterns as a greyscale sheet
  render <roms> <capture> [-o FILE]  render a MAME capture natively and compare
                                     it with the capture's mame-reference.png
  montage -o FILE [--columns N] <png>...
                                     tile equally sized PNGs into one sheet
";

struct Args {
    positional: Vec<String>,
    options: Vec<(String, String)>,
}

impl Args {
    fn parse(raw: impl Iterator<Item = String>) -> Result<Args> {
        let mut positional = Vec::new();
        let mut options = Vec::new();
        let mut raw = raw.peekable();
        while let Some(arg) = raw.next() {
            if let Some(name) = arg
                .strip_prefix("--")
                .or_else(|| arg.strip_prefix('-'))
                .filter(|n| !n.is_empty())
            {
                let value = raw
                    .next()
                    .with_context(|| format!("option {arg} needs a value"))?;
                options.push((name.to_owned(), value));
            } else {
                positional.push(arg);
            }
        }
        Ok(Args {
            positional,
            options,
        })
    }

    fn option(&self, names: &[&str]) -> Option<&str> {
        self.options
            .iter()
            .rev()
            .find(|(k, _)| names.contains(&k.as_str()))
            .map(|(_, v)| v.as_str())
    }

    fn number(&self, names: &[&str], default: usize) -> Result<usize> {
        self.option(names).map_or(Ok(default), |v| {
            let parsed = if let Some(hex) = v.strip_prefix("0x") {
                usize::from_str_radix(hex, 16)
            } else {
                v.parse()
            };
            parsed.with_context(|| format!("bad number {v:?}"))
        })
    }

    fn output(&self) -> Result<PathBuf> {
        self.option(&["o", "output"])
            .map(PathBuf::from)
            .context("missing -o FILE")
    }

    fn path(&self, index: usize, what: &str) -> Result<PathBuf> {
        self.positional
            .get(index)
            .map(PathBuf::from)
            .with_context(|| format!("missing {what}"))
    }
}

fn load_roms(path: &Path) -> Result<RomSet> {
    let (roms, report) = RomSet::load(path).map_err(anyhow::Error::from)?;
    eprint!("{report}");
    Ok(roms)
}

fn cmd_verify(args: &Args) -> Result<bool> {
    let path = args.path(0, "ROM path")?;
    let candidates = gather_candidates(&path).map_err(anyhow::Error::from)?;
    let reports = identify(&candidates);
    for report in &reports {
        print!("{report}");
        println!(
            "  => {}\n",
            if report.is_complete() {
                "COMPLETE"
            } else {
                "incomplete"
            }
        );
    }
    Ok(reports[0].is_complete())
}

fn cmd_crc(args: &Args) -> Result<()> {
    let roms = load_roms(&args.path(0, "ROM path")?)?;
    if args.positional.len() < 2 {
        bail!("missing START-END range");
    }
    for range in &args.positional[1..] {
        let (start, end) = range
            .split_once('-')
            .and_then(|(a, b)| {
                Some((
                    usize::from_str_radix(a.trim_start_matches("0x"), 16).ok()?,
                    usize::from_str_radix(b.trim_start_matches("0x"), 16).ok()?,
                ))
            })
            .with_context(|| format!("bad range {range:?}, expected START-END in hex"))?;
        let bytes = roms
            .maincpu
            .get(start..end)
            .with_context(|| format!("range {range} outside the program"))?;
        println!("{start:#07x}..{end:#07x}  crc32 {:08x}", crc32(bytes));
    }
    Ok(())
}

fn cmd_info(args: &Args) -> Result<()> {
    let roms = load_roms(&args.path(0, "ROM path")?)?;
    println!("\nset: {} ({})", roms.spec.name, roms.spec.description);
    for region in Region::ALL {
        let data = roms.region(region);
        println!(
            "region {:<8} {:>9} bytes  crc32 {:08x}",
            region.name(),
            data.len(),
            crc32(data)
        );
    }
    let (sp, pc) = roms.reset_vectors();
    println!("68000 reset vectors: SSP={sp:#010x} PC={pc:#010x}");
    if let Some(at) = find(&roms.maincpu, b"PROGRAM_TEAM") {
        let text: String = roms.maincpu[at..at + 112]
            .iter()
            .map(|&b| printable(b))
            .collect();
        println!("credits string at {at:#07x}: {text}");
    }
    let pattern_rom = PatternRom::new(&roms.graphics);
    for size in PatternSize::ALL {
        println!(
            "4bpp {:>2}x{:<2} patterns: {}",
            size.pixels(),
            size.pixels(),
            pattern_rom.count_4bpp(size)
        );
    }
    Ok(())
}

fn printable(b: u8) -> char {
    if b.is_ascii_graphic() || b == b' ' {
        b as char
    } else {
        '.'
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn crc32(data: &[u8]) -> u32 {
    // Bitwise CRC-32 (IEEE); speed is irrelevant for a one-off summary.
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn cmd_strings(args: &Args) -> Result<()> {
    let roms = load_roms(&args.path(0, "ROM path")?)?;
    let min = args.number(&["min"], 6)?;
    let mut start = None;
    for (i, &b) in roms
        .maincpu
        .iter()
        .enumerate()
        .chain(std::iter::once((roms.maincpu.len(), &0)))
    {
        let text = (0x20..0x7f).contains(&b);
        match (text, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if i - s >= min {
                    let text: String = roms.maincpu[s..i].iter().map(|&b| b as char).collect();
                    println!("{s:#07x}  {text}");
                }
                start = None;
            }
            _ => {}
        }
    }
    Ok(())
}

fn cmd_atlas(args: &Args) -> Result<()> {
    let roms = load_roms(&args.path(0, "ROM path")?)?;
    let size = match args.number(&["size"], 8)? {
        8 => PatternSize::S8,
        16 => PatternSize::S16,
        32 => PatternSize::S32,
        64 => PatternSize::S64,
        other => bail!("unsupported pattern size {other}"),
    };
    let first = args.number(&["first"], 0)? as u32;
    let columns = args.number(&["columns"], 32)?;
    let rows = args.number(&["rows"], 32)?;
    let side = size.pixels();
    let pitch = side + 1;
    let (width, height) = (columns * pitch + 1, rows * pitch + 1);
    let mut pixels = vec![0x0040_0000u32; width * height];
    let rom = PatternRom::new(&roms.graphics);
    for cell in 0..columns * rows {
        let code = first + cell as u32;
        if code >= rom.count_4bpp(size) {
            break;
        }
        let (ox, oy) = (1 + (cell % columns) * pitch, 1 + (cell / columns) * pitch);
        for y in 0..side {
            for x in 0..side {
                let grey = u32::from(rom.pen_4bpp(size, code, x, y)) * 0x11;
                pixels[(oy + y) * width + ox + x] = grey * 0x01_0101;
            }
        }
    }
    let output = args.output()?;
    write_png(&output, width, height, &pixels)?;
    println!(
        "wrote {} ({} {}x{} patterns from {first:#x})",
        output.display(),
        columns * rows,
        side,
        side
    );
    Ok(())
}

fn cmd_render(args: &Args) -> Result<bool> {
    let roms = load_roms(&args.path(0, "ROM path")?)?;
    let capture =
        Capture::load(&args.path(1, "capture directory")?).map_err(anyhow::Error::from)?;
    let (frame, warnings) = render_screen(&capture.video, &roms.graphics);
    for warning in &warnings {
        eprintln!("warning: {warning:?}");
    }
    if let Some(output) = args.option(&["o", "output"]) {
        write_png(Path::new(output), frame.width, frame.height, &frame.pixels)?;
        println!("wrote {output}");
    }
    let reference = capture.reference_png();
    if !reference.exists() {
        return Ok(true);
    }
    let (w, h, expected) = read_png(&reference)?;
    if (w, h) != (frame.width, frame.height) {
        println!(
            "size differs: native {}x{}, MAME {w}x{h}",
            frame.width, frame.height
        );
        return Ok(false);
    }
    let differing = frame
        .pixels
        .iter()
        .zip(&expected)
        .filter(|(a, b)| a != b)
        .count();
    println!(
        "frame {}: {differing} of {} pixels differ from MAME",
        capture.frame,
        expected.len()
    );
    Ok(differing == 0)
}

fn cmd_montage(args: &Args) -> Result<()> {
    let columns = args.number(&["columns"], 8)?.max(1);
    let images = args
        .positional
        .iter()
        .map(|p| read_png(Path::new(p)))
        .collect::<Result<Vec<_>>>()?;
    let Some(&(w, h, _)) = images.first() else {
        bail!("no input images")
    };
    if images.iter().any(|(iw, ih, _)| (*iw, *ih) != (w, h)) {
        bail!("all images must be {w}x{h}");
    }
    let rows = images.len().div_ceil(columns);
    let (sheet_w, sheet_h) = (columns * (w + 2), rows * (h + 2));
    let mut sheet = vec![0x0030_3030u32; sheet_w * sheet_h];
    for (index, (_, _, pixels)) in images.iter().enumerate() {
        let (ox, oy) = ((index % columns) * (w + 2), (index / columns) * (h + 2));
        for y in 0..h {
            sheet[(oy + y) * sheet_w + ox..][..w].copy_from_slice(&pixels[y * w..][..w]);
        }
    }
    let output = args.output()?;
    write_png(&output, sheet_w, sheet_h, &sheet)?;
    println!("wrote {}", output.display());
    Ok(())
}

fn run() -> Result<bool> {
    let mut raw = std::env::args().skip(1);
    let Some(command) = raw.next() else {
        eprint!("{USAGE}");
        return Ok(false);
    };
    let args = Args::parse(raw)?;
    match command.as_str() {
        "verify" => cmd_verify(&args),
        "info" => cmd_info(&args).map(|()| true),
        "strings" => cmd_strings(&args).map(|()| true),
        "crc" => cmd_crc(&args).map(|()| true),
        "atlas" => cmd_atlas(&args).map(|()| true),
        "render" => cmd_render(&args),
        "montage" => cmd_montage(&args).map(|()| true),
        "help" | "-h" | "--help" => {
            print!("{USAGE}");
            Ok(true)
        }
        other => bail!("unknown command {other:?}\n\n{USAGE}"),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::from(2)
        }
    }
}
