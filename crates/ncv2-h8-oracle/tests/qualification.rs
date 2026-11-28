use std::{fs, path::Path};

use ncv2_h8_oracle::{Access, Oracle, SHARED_LEN, Transaction};
use ncv2_rom::RomSet;

fn word(ram: &[u8], offset: usize) -> u16 {
    u16::from_be_bytes(ram[offset..offset + 2].try_into().unwrap())
}

fn poke(oracle: &mut Oracle<'_>, offset: usize, value: u16) {
    oracle.ram_mut()[offset..offset + 2].copy_from_slice(&value.to_be_bytes());
}

#[test]
fn isolated_tick_api() {
    let Some(path) = ncv2_rom::rom_path_from_env() else {
        return;
    };
    let (rom, _) = RomSet::load(&path).unwrap();
    let mut oracle = Oracle::new(&rom.mcu, &rom.samples, &[0; SHARED_LEN]);
    oracle.run_ticks(6).unwrap();
    assert_eq!(oracle.tick(), 6);
    oracle.take_trace();

    poke(&mut oracle, 0x580, 0x5a5a);
    oracle.run_ticks(1).unwrap();
    let ack: Vec<_> = oracle
        .take_trace()
        .into_iter()
        .filter(|event| event.access == Access::SharedWrite && event.address == 0x200580)
        .map(|event| (event.tick, event.data, event.mask))
        .collect();
    assert_eq!(ack, [(7, 0xa5a5, 0xffff), (7, 0, 0xffff)]);
    assert_eq!(word(oracle.ram(), 0x580), 0);

    poke(&mut oracle, 0x100, 0x410a);
    oracle.run_ticks(5).unwrap();
    assert_eq!(word(oracle.ram(), 0x100), 0x810a);
    let events = oracle.take_trace();
    assert!(events.iter().any(|event| {
        event.access == Access::ChipWrite && event.address == 0xa00404 && event.mask == 0xffff
    }));
    assert!(
        events
            .iter()
            .any(|event| { event.access == Access::ChipRead && event.data & 0x8000 != 0 })
    );
    assert!(events.windows(2).all(|pair| pair[0].cycle <= pair[1].cycle));
}

fn hex(text: &str) -> u32 {
    u32::from_str_radix(text, 16).unwrap()
}

fn decimal(text: &str) -> u64 {
    text.parse().unwrap()
}

fn payload(event: &Transaction) -> (u64, Access, u32, u16, u16) {
    (
        event.tick,
        event.access,
        event.address,
        event.data,
        event.mask,
    )
}

fn compare(label: &str, expected: &[Transaction], actual: &[Transaction]) {
    for (index, (expected, actual)) in expected.iter().zip(actual).enumerate() {
        assert_eq!(
            payload(expected),
            payload(actual),
            "{label} event {index}\nMAME   {expected:08x?}\nOracle {actual:08x?}"
        );
    }
    assert_eq!(
        expected.len(),
        actual.len(),
        "{label} event count; next MAME {:?}, next oracle {:?}",
        expected.get(actual.len()),
        actual.get(expected.len())
    );
    let max_drift = expected
        .iter()
        .zip(actual)
        .map(|(expected, actual)| expected.cycle.abs_diff(actual.cycle))
        .max()
        .unwrap_or(0);
    eprintln!(
        "{label}: {} matching bus beats, max timestamp drift {max_drift} H8 cycles",
        actual.len()
    );
}

fn ram_image(trace_path: &Path, label: &str) -> Box<[u8; SHARED_LEN]> {
    let mut path = trace_path.as_os_str().to_owned();
    path.push(format!(".{label}.ram"));
    fs::read(path)
        .unwrap()
        .into_boxed_slice()
        .try_into()
        .unwrap()
}

fn advance(oracle: &mut Oracle<'_>, next_irq5: &mut u64, cycle: u64) {
    // The synthetic main program leaves the power-on 402 × 261 screen
    // at 6.144 MHz, so each vblank is exactly 279792 H8 cycles apart.
    const VBLANK: u64 = 279_792;
    while *next_irq5 <= cycle {
        oracle.run_until(*next_irq5).unwrap();
        oracle.pulse_irq5();
        *next_irq5 += VBLANK;
    }
    oracle.run_until(cycle).unwrap();
}

#[test]
fn matches_mame_probe() {
    let Some(trace_path) = std::env::var_os("NCV2_SOUND_REFERENCE") else {
        return;
    };
    let trace_path = Path::new(&trace_path);
    let rom_path = ncv2_rom::rom_path_from_env().expect("qualification needs NCV2_ROM_PATH");
    let (rom, _) = RomSet::load(&rom_path).unwrap();
    let mut oracle = Oracle::new(&rom.mcu, &rom.samples, &ram_image(trace_path, "initial"));
    let mut reference = Vec::new();
    let mut release = None;
    let mut next_irq5 = 279_792;
    let mut checkpoints = Vec::new();
    let mut tick = 0;
    let mut last_reload = None;
    let mut reload_intervals = Vec::new();
    let contents = fs::read_to_string(trace_path).unwrap();
    for line in contents.lines() {
        let fields: Vec<_> = line.split_ascii_whitespace().collect();
        let origin = release.unwrap_or(0);
        match fields.as_slice() {
            ["snapshot", "initial", "0"] => {}
            ["ports", dip, player] => oracle.set_inputs(hex(dip) as u16, hex(player) as u16),
            ["release", cycle] => {
                assert!(release.replace(decimal(cycle)).is_none());
                next_irq5 -= decimal(cycle);
            }
            ["input", cycle, offset, value] => {
                advance(&mut oracle, &mut next_irq5, decimal(cycle) - origin);
                poke(&mut oracle, hex(offset) as usize, hex(value) as u16);
            }
            ["snapshot", label, cycle] => {
                advance(&mut oracle, &mut next_irq5, decimal(cycle) - origin);
                assert_eq!(oracle.tick(), tick, "{label} timer interrupts");
                compare(label, &reference, &oracle.take_trace());
                reference.clear();
                let expected = ram_image(trace_path, label);
                if let Some(offset) = expected.iter().zip(oracle.ram()).position(|(a, b)| a != b) {
                    panic!(
                        "{label} RAM {offset:04x}: MAME {:02x}, oracle {:02x}",
                        expected[offset],
                        oracle.ram()[offset]
                    );
                }
                checkpoints.push(*label);
            }
            ["T", cycle, "ffff68", "bd55", "ffff", "000134"] => {
                tick += 1;
                let cycle = decimal(cycle);
                if let Some(previous) = last_reload.replace(cycle) {
                    reload_intervals.push(cycle - previous);
                }
            }
            ["T", _, "ffff68", "bd55", "ffff", "0010a4"] => {}
            [kind, cycle, address, data, mask, pc] => {
                let access = match *kind {
                    "C" => Access::ChipWrite,
                    "R" => Access::ChipRead,
                    "W" => Access::SharedWrite,
                    _ => panic!("unknown event {line}"),
                };
                reference.push(Transaction {
                    cycle: decimal(cycle) - origin,
                    tick,
                    pc: hex(pc),
                    access,
                    address: hex(address),
                    data: hex(data) as u16,
                    mask: hex(mask) as u16,
                });
            }
            _ => panic!("invalid row {line}"),
        }
    }
    assert!(release.is_some());
    assert_eq!(checkpoints, ["boot", "irq5", "reset", "start"]);
    assert!(reference.is_empty());
    assert_eq!(tick, 28);
    eprintln!(
        "MAME TCNT0 reload intervals: {}–{} H8 cycles",
        reload_intervals.iter().min().unwrap(),
        reload_intervals.iter().max().unwrap()
    );
}

#[test]
fn idle_poll_elision_preserves_full_timed_trace() {
    let Some(path) = ncv2_rom::rom_path_from_env() else {
        return;
    };
    let (rom, _) = RomSet::load(&path).unwrap();
    let mut full = Oracle::new(&rom.mcu, &rom.samples, &[0; SHARED_LEN]);
    let mut fast = full.clone();
    for tick in 0..64 {
        if tick == 7 {
            for oracle in [&mut full, &mut fast] {
                poke(oracle, 0x100, 0x410a);
            }
        }
        full.run_ticks(1).unwrap();
        fast.run_idle_tick().unwrap();
        assert_eq!(full.cycle(), fast.cycle(), "tick {tick}");
        assert_eq!(full.take_trace(), fast.take_trace(), "tick {tick}");
        assert_eq!(full.ram(), fast.ram(), "tick {tick}");
    }
}
