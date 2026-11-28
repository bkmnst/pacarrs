use ncv2_audio::chip_bus::{C352Bus, Direction, RecordingBus};
use ncv2_audio::driver::{Boundary, SoundDriver, TIMER_PERIOD};
use ncv2_audio::shared::{self, SharedRam, SharedWrite};
use ncv2_h8_oracle::{Access, Oracle, Transaction};
use ncv2_rom::RomSet;

type Driver<'rom> = SoundDriver<'rom, RecordingBus<C352Bus<'rom>>>;

#[derive(Clone)]
struct Replay<'rom> {
    ram: Box<[u8; shared::LEN]>,
    native: Driver<'rom>,
    oracle: Oracle<'rom>,
    writes: Vec<SharedWrite>,
}

impl Drop for Replay<'_> {
    fn drop(&mut self) {
        use std::fmt::Write as _;
        use std::io::Write as _;

        if let Some(path) = std::env::var_os("NCV2_SOUND_COVERAGE") {
            let mut line = String::new();
            for pc in self.oracle.covered_instructions() {
                write!(line, "{pc:04x} ").unwrap();
            }
            if !line.is_empty() {
                line.push('\n');
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .unwrap()
                    .write_all(line.as_bytes())
                    .unwrap();
            }
        }
    }
}

impl<'rom> Replay<'rom> {
    fn cold(rom: &'rom RomSet, seed: u8) -> Self {
        let mut ram = Box::new([seed; shared::LEN]);
        let mut oracle = Oracle::new(&rom.mcu, &rom.samples, &ram);
        if std::env::var_os("NCV2_SOUND_COVERAGE").is_some() {
            oracle.track_instructions(0x29dc..0x3e26);
        }
        let mut writes = Vec::new();
        let native = SoundDriver::with_bus(
            rom,
            &mut SharedRam::new(ram.as_mut()).observing(&mut |write| writes.push(write)),
            RecordingBus::new(C352Bus::new(&rom.samples)),
        );
        let mut replay = Self {
            ram,
            native,
            oracle,
            writes,
        };
        replay.oracle.run_to_pc(0x10b0, 100_000).unwrap();
        replay.compare();
        replay
    }

    fn idle(rom: &'rom RomSet) -> Self {
        let mut replay = Self::cold(rom, 0);
        replay.tick();
        replay.put(shared::MAILBOX as usize, 0);
        replay.tick();
        replay
    }

    fn put(&mut self, offset: usize, value: u16) {
        let bytes = value.to_be_bytes();
        self.ram[offset..offset + 2].copy_from_slice(&bytes);
        self.oracle.ram_mut()[offset..offset + 2].copy_from_slice(&bytes);
    }

    fn tick(&mut self) {
        let cycle = self.native.next_tick();
        self.advance(cycle).unwrap();
        self.oracle.run_tick_with_chip_cycle(cycle).unwrap();
        self.compare();
    }

    fn finished(&self) -> bool {
        (0..usize::from(shared::SLOTS)).all(|slot| {
            self.ram[0x100 + slot * 2] & 0xc0 == 0
                && self.ram[0x950a + slot * 0x50] & 0x80 == 0
                && self.ram[0xc038 + slot * 0xc0] == 0
                && self.ram[0xc034 + slot * 0xc0] == self.ram[0xc035 + slot * 0xc0]
        })
    }

    fn advance(&mut self, cycle: u64) -> Result<(), Boundary> {
        self.native.advance_to(
            cycle,
            &mut SharedRam::new(self.ram.as_mut()).observing(&mut |write| self.writes.push(write)),
        )
    }

    fn compare(&mut self) {
        let tick = self.oracle.tick();
        let reference = self.oracle.take_trace();
        let shared = reference
            .iter()
            .filter(|tx| tx.access == Access::SharedWrite);
        compare_events(tick, "shared RAM", shared, self.writes.drain(..), |tx| {
            SharedWrite {
                offset: (tx.address - 0x200000) as u16,
                data: tx.data,
                mask: tx.mask,
            }
        });
        let chip = reference
            .iter()
            .filter(|tx| tx.access != Access::SharedWrite);
        let trace = self.native.bus_mut().take_trace();
        assert!(
            trace
                .windows(2)
                .all(|pair| pair[0].time.cycle <= pair[1].time.cycle)
        );
        compare_events(
            tick,
            "C352",
            chip,
            trace
                .iter()
                .map(|tx| (tx.time.tick, tx.direction, tx.offset, tx.data, tx.mask)),
            |tx| {
                let direction = if tx.access == Access::ChipWrite {
                    Direction::Write
                } else {
                    Direction::Read
                };
                (
                    tx.tick,
                    direction,
                    (tx.address - 0xa00000) as u16,
                    tx.data,
                    tx.mask,
                )
            },
        );
        if self.oracle.ram() != self.ram.as_ref() {
            let offset = self
                .oracle
                .ram()
                .iter()
                .zip(&*self.ram)
                .position(|(a, b)| a != b)
                .unwrap();
            panic!(
                "tick {tick}, RAM {offset:04x}: oracle {:02x} native {:02x}",
                self.oracle.ram()[offset],
                self.ram[offset]
            );
        }
    }
}

fn compare_events<'a, T: Eq + std::fmt::Debug>(
    tick: u64,
    name: &str,
    expected: impl Iterator<Item = &'a Transaction>,
    mut actual: impl Iterator<Item = T>,
    payload: impl Fn(&Transaction) -> T,
) {
    for (index, tx) in expected.enumerate() {
        assert_eq!(
            actual.next(),
            Some(payload(tx)),
            "tick {tick} {name} event {index}, H8 {tx:08x?}"
        );
    }
    assert!(
        actual.next().is_none(),
        "tick {tick} {name}: extra native events"
    );
}

fn local_rom() -> Option<RomSet> {
    let path = ncv2_rom::rom_path_from_env()?;
    Some(RomSet::load(&path).unwrap().0)
}

#[test]
fn cold_boot_applies_first_instrument() {
    let Some(rom) = local_rom() else { return };
    for seed in [0, 0x69] {
        let mut replay = Replay::cold(&rom, seed);
        replay.tick();
        replay.tick();
    }
}

#[test]
fn startup_to_idle() {
    let Some(rom) = local_rom() else { return };
    let mut replay = Replay::idle(&rom);
    for _ in 0..3 {
        replay.tick();
    }
}

#[test]
fn reset_acknowledges_only_after_work_and_skips_dispatch() {
    let Some(rom) = local_rom() else { return };
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0xc10a);
    replay.put(0x140, 0x010e);
    replay.put(0x200, 0x5678);
    replay.put(0x4fc, 0x0091);
    replay.put(0x4fe, 0x0192);
    replay.put(0x500, 0x0400);
    replay.put(0x502, 0x89ab);
    replay.put(0x580, 0x5a01);
    replay.put(0x58a, 0xddee);
    replay.put(0x9f00, 0x1111);
    replay.put(0x950c, 0x2222);
    replay.put(0xa012, 0x3333);
    replay.put(0xc034, 0x4444);
    replay.put(0xd800, 0x5555);
    replay.put(0xdc00, 0x6666);
    replay.put(0xe000, 0x7777);
    replay.tick();
    assert_eq!(replay.native.gain_mask(), 0xff);
    assert_eq!(replay.ram[0x580..0x582], [0, 0]);
    replay.put(0x100, shared::START);
    replay.tick();
    assert_eq!(replay.native.gain_mask(), 0xdd);
    replay.put(0x100, 0);
    replay.tick();
}

#[test]
fn stop_and_replace_with_owned_children() {
    let Some(rom) = local_rom() else { return };
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    replay.put(0x106, 0x4812);
    replay.put(0x146, 0x0100);
    replay.put(0x11c, 0x4813);
    replay.put(0x15c, 0x0100);
    replay.tick();

    // Replacing the parent also visits matching child owner entries.
    replay.put(0x100, 0xc18c);
    replay.put(0x95f0, 0x1111);
    replay.put(0x9960, 0x1111);
    replay.tick();
    assert_eq!(replay.ram[0x106..0x108], [0x08, 0x12]);

    // An inactive owner causes its still-live records to finish.
    replay.put(0x100, 0);
    replay.put(0x04fe, 0x0100);
    replay.put(0x0500, 0x0400);
    replay.put(0x0502, 0x1357);
    replay.tick();
    replay.tick();
    replay.tick();
    replay.tick();
}

#[test]
fn authentic_replacement_updates_voices() {
    let Some(rom) = local_rom() else { return };
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    replay.tick();
    replay.put(0x100, 0x418c);
    replay.tick();
    replay.tick();
}

#[test]
fn mailbox_flags_and_wrapping_due_times() {
    let Some(rom) = local_rom() else { return };
    let mut replay = Replay::idle(&rom);
    for _ in 2..1022 {
        replay.tick();
    }
    // No scan should occur short of a timer boundary.
    let next = replay.native.next_tick();
    replay.advance(next - 1).unwrap();
    replay.compare();
    replay.put(0x10e, 0x410a);
    replay.tick();
    assert_eq!(replay.native.next_tick(), next + TIMER_PERIOD);
    assert_eq!(replay.native.clock(), 0xffc0);
    replay.put(0x9730, 0x0040); // slot 7 due time, across the wrap
    replay.put(0x10e, 0x910a);
    replay.put(0x974e, 0x02a0); // slot 7 level source
    replay.put(0x02a0, 0xf006);
    replay.tick();
    assert_eq!(replay.native.clock(), 0);
    assert_eq!(replay.ram[0x9750], 0xff);
    replay.put(0x10e, 0xb10a);
    replay.put(0x9748, 0xcfc0);
    replay.put(0x9730, 0x0080);
    replay.tick();
    replay.tick();
}

#[test]
fn raw_queue_drains_after_strobe_and_preserves_linear_entry_on_wrap() {
    let Some(rom) = local_rom() else { return };
    let mut replay = Replay::idle(&rom);
    replay.put(0x4fc, 0xff12);
    replay.put(0x4fe, 0x0134);
    replay.put(0x8fc, 0x0400);
    replay.put(0x8fe, 0x1234);
    replay.put(0x900, 0x0009); // H8 word beats align the chip address
    replay.put(0x902, 0x5678);
    replay.put(0x500, 0x0040);
    replay.put(0x502, 0x9abc);
    replay.tick();
    replay.tick();
}

#[test]
fn child_operands_and_scan_order() {
    let Some(mut rom) = local_rom() else { return };
    // Synthetic script in a local copy of the ROM, with actual H8 handlers.
    // Slot 1 is behind the cursor and slot 5 is ahead. The parent terminates.
    let script = 0x07_ff00;
    rom.mcu[script..script + 8].copy_from_slice(&[0x0d, 1, 0x0a, 1, 0x0e, 5, 0xff, 0x15]);
    let mut replay = Replay::idle(&rom);
    replay.put(0x104, 0x410a);
    replay.tick();
    replay.put(0x95b0, script as u16);
    replay.put(0x95b2, 0x0700);
    replay.put(0x03fe, 0xf928);
    replay.tick();
    assert_eq!(replay.ram[0x102..0x104], [0x49, 0x0a]);
    assert_eq!(replay.ram[0x10a..0x10c], [0x89, 0x28]);
    replay.tick();
    replay.tick();
}

#[test]
fn allocated_lane_release_clears_owner_and_drains_events() {
    let Some(rom) = local_rom() else { return };
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    replay.tick();
    replay.put(0x100, 0);
    replay.put(0xa052, 0x00ff);
    replay.put(0xd800, 0x6401);
    replay.put(0xa050, 0x0003);
    replay.put(0xa056, 0xc240);
    replay.put(0xc274, 0x0907);
    replay.put(0x9f06, 0xa040);
    replay.put(0xd861, 0x7000);
    replay.put(0xdc61, 0x0400);
    let mut released = replay.clone();
    released.tick();
    released.tick();
    replay.put(0xc246, 0x8000); // nonzero physical release byte
    replay.tick();
    assert_eq!(replay.ram[0xc26e], 1);
}

#[test]
fn pending_voice_event_crosses_due_boundary() {
    let Some(rom) = local_rom() else { return };
    let mut replay = Replay::idle(&rom);
    replay.put(0xc034, 0x0100);
    replay.put(0xc080, 0x0100);
    replay.tick(); // clock c0, event not due
    replay.tick();
}

#[test]
fn direct_script_fields_and_counts() {
    let Some(mut rom) = local_rom() else { return };
    let script = 0x07_ff00;
    let operations = [
        0x01, 0x82, 0x44, 0x02, // voice count
        0x01, 0x84, 0x54, 0x01, // sequence count
        0x01, 0x22, 0x02, 0x98, // generic byte write
        0x02, 0x25, 0x02, 0x34, 0x12, // generic LE operand / aligned BE store
        0x03, 0x89, 0xff, // high byte of parameter ff
        0x43, 0x08, 0x67, // immediate byte; bit 6 does not change this handler
        0x15,
    ];
    rom.mcu[script..script + operations.len()].copy_from_slice(&operations);
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    replay.tick();
    replay.put(0x9500, 0xffc0); // already due under wrapping subtraction
    replay.put(0x9510, script as u16);
    replay.put(0x9512, 0x0700);
    replay.put(0x0102, 0x410a); // past the newly reduced slot count
    let last_parameter = shared::parameter_offset(0xff) as usize;
    replay.put(last_parameter, 0x32e3);
    replay.tick();
    assert_eq!(replay.ram[0x9508..0x950a], [0x67, 0x32]);
}

#[test]
fn word_store_advances_across_the_script_bank() {
    let Some(mut rom) = local_rom() else { return };
    let script = 0x06_fffd;
    rom.mcu[script..script + 6].copy_from_slice(&[0x02, 0x00, 0x24, 0x55, 0x01, 0x15]);
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    replay.tick();
    replay.put(0x9510, script as u16);
    replay.put(0x9512, 0x0600);
    replay.tick();
}

#[test]
fn every_rom_sequence_matches() {
    let Some(rom) = local_rom() else { return };
    let [table_lo, table_hi, next_lo, next_hi] = rom.mcu[0x8000..0x8004].try_into().unwrap();
    let table = u16::from_le_bytes([table_lo, table_hi]);
    let next_table = u16::from_le_bytes([next_lo, next_hi]);
    let count = (next_table - table) / 3;
    let idle = Replay::idle(&rom);
    let report = std::env::var_os("NCV2_SOUND_SWEEP").is_some();
    let selected = std::env::var("NCV2_SOUND_ID").ok().map(|ids| {
        let parse = |id: &str| u16::from_str_radix(id, 16).unwrap();
        if let Some((first, last)) = ids.split_once('-') {
            parse(first)..=parse(last)
        } else {
            let id = parse(&ids);
            id..=id
        }
    });
    let cap = std::env::var("NCV2_SOUND_CAP")
        .ok()
        .map_or(8192, |cap| cap.parse().unwrap());
    let mut failed = Vec::new();
    for id in selected.clone().unwrap_or(0..=count - 1) {
        let mut replay = idle.clone();
        let slot = usize::from(rom.maincpu[0x1481e + usize::from(id)]);
        assert!(
            slot < usize::from(shared::SLOTS),
            "sequence {id:03x}: slot {slot}"
        );
        replay.put(shared::MAILBOX as usize + 2 * slot, shared::START | id);
        let mut matched = 0;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            for _ in 0..cap {
                replay.tick();
                matched += 1;
                if replay.finished() {
                    return "end";
                }
            }
            "cap"
        }));
        match result {
            Ok(reason) => {
                if report {
                    eprintln!("{id:03x} slot {slot:02} {matched} {reason}");
                }
            }
            Err(error) => {
                eprintln!("{id:03x} slot {slot:02} {matched} failed");
                if selected
                    .as_ref()
                    .is_some_and(|range| range.start() == range.end())
                {
                    std::panic::resume_unwind(error);
                }
                failed.push((id, matched));
            }
        }
    }
    assert!(
        failed.is_empty(),
        "World IDs and matched ticks before divergence {failed:03x?}"
    );
}

/// Both repeat forms, a banked return and all three tempo sources.
#[test]
fn control_flow_and_tempo_match_each_tick() {
    let Some(mut rom) = local_rom() else { return };
    let main = [
        0x06, 7, 4, 0x07, 6, 2, 0x0c, 3, 16, 32, 0xff, 0x82, 0x2d, 9, 16, 0x11, 0, 0xff, 6, 0x09,
        7, 0x81, 0x06, 7, 4, 0x0b, 32, 110, 0x80, 0x80, 0x0b, 1, 1, 0x80, 0x0b, 0xff, 101, 0x80,
        0x15,
    ];
    let sub = [
        0x80, 0x12, 2, 0, 0xff, 6, 0x13, 2, 0x10, 0xff, 6, 0x10, 6, 0xff, 6, 0x00, 0x14,
    ];
    rom.mcu[0x7ff00..][..main.len()].copy_from_slice(&main);
    rom.mcu[0x6ff00..][..sub.len()].copy_from_slice(&sub);
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    replay.put(0x20e, 64);
    replay.tick();
    replay.put(0x9510, 0xff00);
    replay.put(0x9512, 0x0700);
    for _ in 0..48 {
        replay.tick();
    }
    assert_eq!(replay.ram[0x100] & 0x80, 0);
}

#[test]
fn parameter_arithmetic_and_conditional_operand_modes() {
    let Some(mut rom) = local_rom() else { return };
    let mut script = vec![
        0x1e, 0x30, 0, 0xff, 0xff, // word immediate
        0x1e, 0x21, 0, 2, // byte immediate, addition with carry
    ];
    // Each condition selects a distinct write before both targets rejoin.
    for (mode, operands) in [
        (0xa7, vec![0, 0]),
        (0x00, vec![1, 2]),
        (0xa1, vec![3, 3]),
        (0xa2, vec![3, 3]),
        (0xa2, vec![3, 4]),
        (0xa5, vec![3, 2]),
        (0x51, vec![4, 5]),
        (0xe2, vec![0, 1, 0x80]),
        (0xb3, vec![1, 1, 1]),
        (0xa4, vec![2, 1]),
        (0xa4, vec![1, 2]),
        (0xa5, vec![2, 3]),
        (0xa6, vec![0, 0]),
        (0xa8, vec![0, 0]),
        (0xa9, vec![0, 0]),
        (0xa6, vec![0xff, 0]),
        (0xa7, vec![0, 0]),
        (0xa8, vec![0xff, 0]),
        (0xa9, vec![0xff, 0]),
    ] {
        if mode & 0x0f >= 6 && operands[0] == 0xff {
            script.extend([0x1e, 0x30, 0, 0xff, 0xff, 0x1e, 0x31, 0, 0xfe, 0xff]);
        }
        script.extend([0x1f, mode]);
        script.extend(operands);
        let then = 0xfc00 + script.len() as u16 + 6;
        let otherwise = then + 8;
        let end = otherwise + 4;
        for destination in [then, otherwise] {
            script.extend(destination.to_le_bytes());
            script.push(7);
        }
        script.extend([0x1e, 0x20, 0x15, 0x11, 0x10]);
        script.extend(end.to_le_bytes());
        script.extend([7, 0x1e, 0x20, 0x15, 0x22]);
    }
    script.extend([
        0x1e, 0x42, 4, 2, // indirect destination, direct RHS
        0x1e, 0x17, 1, 5, // indirect RHS
        0x1e, 0x38, 1, 0, 0x80, 0x1e, 0x39, 1, 0x34, 0x12, 0x1e, 0x33, 1, 0xff,
        0xff, // high product word
        0x1e, 0x24, 1, 9, 0x1e, 0x24, 1, 0, 0x1e, 0x25, 1, 11, 0x1e, 0x25, 1, 0, 0x1e, 0x26, 1, 13,
        0x1e, 0x26, 1, 13, 0x1e, 0x26, 1, 0, 0x1e, 0x23, 1,
        7, // low product word when the high word is zero
        0x2f, 3, 7, 0xf8, 0xfd, 0xff, // seed a state that shifts to zero
        0x1e, 0x26, 1, 13, 0x15,
    ]);
    rom.mcu[0x7fc00..][..script.len()].copy_from_slice(&script);
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    for (index, word) in [(1, 0x0123), (2, 0x4321), (4, 1), (5, 2), (7, 0x8000)] {
        replay.put(0x200 + 2 * index, word);
    }
    replay.tick();
    replay.put(0x9510, 0xfc00);
    replay.put(0x9512, 0x0700);
    replay.tick();
}

#[test]
fn lane_fields_and_presets_match_with_mixed_operands() {
    let Some(mut rom) = local_rom() else { return };
    let script = [
        0x19, 4, 0x01, 0xe0, 0x34, 0x12, 0x11, 0x22, 0x33, 0x18, 2, 0x01, 0xe0, 0x78, 0x56, 0x44,
        0x55, 0x66, 0x44, 0xc0, 0x11, 7, // selectors
        0x5d, 0xc0, 0x00, 0x22, // equal priority, both select voice 7
        0x5b, 0xc0, 0x00, 0x45, 0x26, // common low and high wave bytes
        0x1b, 0xc0, 0x00, 0x46, 0x27, 0x47, 0x28, 0x5b, 0xc0, 0x80, 5, 6,
        7, // alternate parameter form
        0x1c, 0xc0, 0x80, 6, 0xff, 0x4f, 0xc0, 0x00, 4, 0x4f, 0x40, 0x00, 0, 0x08, 0x40, 0x04,
        0x55, 0x1a, 0x40, 0x04, 0x55, 0x28, 0x40, 0x0e, 0x44, 0x29, 0x40, 0x04, 0x55, 0x2a, 0x40,
        0x04, 0x55, 0x2b, 0x40, 0x04, 0x55, 0x15,
    ];
    rom.mcu[0x7ff00..][..script.len()].copy_from_slice(&script);
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    replay.put(0x20c, 0x1234);
    replay.put(0x20e, 0x5678);
    replay.put(0x3fe, 0x9abc);
    replay.tick();
    replay.put(0x9510, 0xff00);
    replay.put(0x9512, 0x0700);
    replay.tick();
}

#[test]
fn overlapping_claims_steal_and_resume_at_replacement() {
    let Some(mut rom) = local_rom() else { return };
    for (offset, priority) in [(0x7ff00, 0x20), (0x7ff10, 0x30), (0x7ff20, 0x10)] {
        let script = [0x44, 0x80, 0x11, 3, 0x5d, 0x80, 0, priority, 0xff];
        rom.mcu[offset..][..script.len()].copy_from_slice(&script);
    }
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    replay.put(0x102, 0x418c);
    replay.put(0x104, 0x410a);
    replay.tick();
    for (record, pc) in [(0x9500, 0xff00), (0x9550, 0xff10), (0x95a0, 0xff20)] {
        replay.put(record + 0x10, pc);
        replay.put(record + 0x12, 0x0700);
    }
    replay.tick();
    assert_eq!(&replay.ram[0x9f06..0x9f08], &[0xa1, 0x00]);
    // A new mailbox command retires the winning slot and restores slot 0.
    replay.put(0x102, 0x418c);
    replay.tick();
    assert_eq!(&replay.ram[0x9f06..0x9f08], &[0xa0, 0x00]);
}

#[test]
fn parameter_bus_copy_preserves_width_and_byte_lanes() {
    let Some(mut rom) = local_rom() else { return };
    let script = [
        0x2f, 0, 1, 0x25, 2, 0x20, // shared odd byte to high parameter byte
        0x2f, 1, 2, 0x25, 2, 0x20, // aligned shared word
        0x2f, 2, 2, 1, 4, 0xa0, // write C352 control low byte
        0x2f, 0, 3, 1, 4, 0xa0, // read control low byte
        0x2f, 1, 4, 0, 4, 0xa0, // read control word
        0x2f, 3, 4, 0x26, 2, 0x20, // copy word to shared
        0x2f, 3, 2, 0, 4, 0xa0, // word write
        0x2f, 1, 5, 0, 0, 0, // ROM word
        0x2f, 0, 6, 0, 0, 0x90, // open bus
        0x15,
    ];
    rom.mcu[0x7ff00..][..script.len()].copy_from_slice(&script);
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    replay.tick();
    replay.put(0x9510, 0xff00);
    replay.put(0x9512, 0x0700);
    replay.put(0x224, 0x12fc);
    replay.tick();
}

#[test]
fn masked_events_capture_linked_lanes_and_wrap_the_ring() {
    let Some(mut rom) = local_rom() else { return };
    let script = [
        0x44, 0xc0, 0x11, 2, // both claim the same physical voice
        0x5d, 0xc0, 0, 0x30, // lane 1 wins
        0x44, 0x40, 0x14, 1, // lane 1 mirrors lane 0
        0x44, 0x40, 8, 4, // schedule four ticks out
        0x44, 0x40, 0x10, 1, // select preset through the 800c table
        0x44, 0x40, 0x12, 2, // two events carry the skip bit
        0x44, 0x40, 0x1c, 6, // use parameter for level address
        0x03, 0x17, 0xff, // suppress one event
        0x20, 0xc0, 1, 2, 0x03, 0x17, 1, // process events without yielding
        0x20, 0, 0x03, 0x17, 0, 0x03, 0x13, 7, // allow seven events before yielding
        0x20, 0x80, 0x40, 0x61, 0x80, 1, 0x22, 0x80, 2, 0x63, 0x80, 1, 0x24, 0x80, 4, 0x65, 0x80,
        1, 0x26, 0x80, 0x11, 0x67, 0x80, 1, 0x08, 0,
        0, // fallthrough after the final event yields
        0xff,
    ];
    rom.mcu[0x7ff00..][..script.len()].copy_from_slice(&script);
    rom.mcu[0x800c..0x800e].copy_from_slice(&0x7f00u16.to_le_bytes());
    rom.mcu[0x7f01..0x7f07].copy_from_slice(&[9, 1, 0, 8, 3, 0xff]);
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    replay.tick();
    replay.put(0x9510, 0xff00);
    replay.put(0x9512, 0x0700);
    replay.put(0x0202, 4);
    replay.put(0xc1b4, 0xfefe);
    replay.put(0xc1b6, 0xc230);
    replay.tick();
    assert_eq!(&replay.ram[0xc1b4..0xc1b6], &[6, 0xfe]);
    replay.tick();
    replay.tick();
    replay.tick();
    assert_eq!(&replay.ram[0xc1b4..0xc1b8], &[6, 0xff, 0xc2, 0x38]);
}

#[test]
fn event_consumer_coalesces_overdue_entries_before_equal_deadline() {
    let Some(rom) = local_rom() else { return };
    let mut replay = Replay::idle(&rom);
    replay.put(0xc034, 0x01fe);
    replay.put(0xc036, 0xc0b0);
    replay.put(0xc0b0, 0x0080);
    replay.put(0xc0b8, 0x0080);
    replay.put(0xc080, 0x00c0);
    replay.tick();
    assert_eq!(&replay.ram[0xc034..0xc038], &[1, 0, 0xc0, 0x80]);
}

#[test]
fn arithmetic_and_conditionals_index_operands_across_bank_edges() {
    let Some(mut rom) = local_rom() else { return };
    // Indexed reads can see the next bank. The explicit PC increment in
    // these handlers wraps its low word before reading the next operand.
    rom.mcu[0x6fffe..0x70001].copy_from_slice(&[0x1e, 0x30, 0x11]);
    rom.mcu[0x60000..0x60007].copy_from_slice(&[0x34, 0x78, 0x56, 0x10, 0xfe, 0xff, 5]);
    rom.mcu[0x5fffe..0x60000].copy_from_slice(&[0x1f, 0xa0]);
    rom.mcu[0x50001] = 0x34;
    rom.mcu[0x50002..0x50008].copy_from_slice(&[0x20, 0, 5, 0x30, 0, 5]);
    rom.mcu[0x50020..0x50024].copy_from_slice(&[0x03, 6, 0x77, 0x15]);
    rom.mcu[0x50030..0x50034].copy_from_slice(&[0x03, 6, 0x88, 0x15]);

    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    replay.tick();
    replay.put(0x9510, 0xfffe);
    replay.put(0x9512, 0x0600);
    replay.tick();
    assert_eq!(&replay.ram[0x222..0x224], &[0x56, 0x78]);
    assert_eq!(replay.ram[0x9506], 0x77);
}

#[test]
fn gain_curve_install_crosses_bank_and_updates_private_dispatch_slot() {
    let Some(mut rom) = local_rom() else { return };
    test_wave(&mut rom, 2);
    let script = 0x6ffd9;
    let entry = [0x2f, 1, 8, 0x3c, 0xfe, 0xff, 0x2e];
    rom.mcu[script..][..entry.len()].copy_from_slice(&entry);
    let table = script + entry.len();
    for index in 0..64 {
        rom.mcu[table + index] = 63 - index as u8;
    }
    let verify = [
        0x2f, 1, 9, 0x3c, 0xfe, 0xff, 0x02, 0xdc, 0, 0x78, 0x56, 0x2f, 0, 10, 0xed, 0xfd, 0xff,
        0x15,
    ];
    rom.mcu[table + 64..][..verify.len()].copy_from_slice(&verify);
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    replay.tick();
    replay.put(0x9510, script as u16);
    replay.put(0x9512, 0x0600);
    replay.tick();
    assert_eq!(
        &replay.ram[0x210..0x216],
        &[0x30, 0x1e, 0x2f, 0xd0, 0x78, 0]
    );
    for axis in [0x00, 0x40, 0x80, 0xc0] {
        replay.put(0xe002, axis);
        replay.put(0xe00e, 0x7f00);
        voice_event(&mut replay, 55, 0);
        replay.tick();
    }
}

#[test]
fn nested_repeats_keep_each_loop_site_and_consume_helper_opcode() {
    let Some(mut rom) = local_rom() else { return };
    let script = [
        0x12, 2, 0x05, 0xff, 7, // nested repeat jumps
        0x13, 2, 0x0d, 0xff, 7, // nested skip falls through
        0x2c, 0, 0x2c, 1, 0x80,
    ];
    rom.mcu[0x7ff00..][..script.len()].copy_from_slice(&script);
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    replay.tick();
    replay.put(0x9510, 0xff00);
    replay.put(0x9512, 0x0700);
    replay.put(0x9514, 0x0001);
    replay.put(0x9516, 0x0100);
    replay.put(0x9534, 0x0307);
    replay.put(0x9536, 0xff20);
    replay.put(0x9544, 0x0307);
    replay.put(0x9546, 0xff25);
    replay.tick();
    assert_eq!(&replay.ram[0x9514..0x9518], &[0, 2, 2, 0]);
}

#[test]
fn live_voice_retires_when_chip_is_idle() {
    let Some(rom) = local_rom() else { return };
    let mut replay = Replay::idle(&rom);
    replay.put(0xc038, 0xff00);
    replay.tick();
}

#[test]
fn preset_table_low_ff_uses_first_selector() {
    let Some(mut rom) = local_rom() else { return };
    let script = [
        0x44, 0x80, 0x11, 2, 0x5d, 0x80, 0, 0x30, 0x44, 0x80, 0x10, 1, 0x60, 0x80, 0x40,
    ];
    rom.mcu[0x7ff00..][..script.len()].copy_from_slice(&script);
    rom.mcu[0x800c..0x800e].copy_from_slice(&0x7effu16.to_le_bytes());
    rom.mcu[0x7f00..0x7f10].fill(0);
    rom.mcu[0x7f00] = 9; // first preset despite a threshold of zero
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    replay.tick();
    replay.put(0x9510, 0xff00);
    replay.put(0x9512, 0x0700);
    replay.tick();
    assert_eq!(&replay.ram[0xc204..0xc206], &[0xe0, 0x90]);
}

/// Run real overlapping mailbox starts through key-on, replacement and tails.
#[test]
fn overlapping_rom_starts_and_replacement_match() {
    let Some(rom) = local_rom() else { return };
    let mut replay = Replay::idle(&rom);
    for tick in 0..600 {
        for &(offset, value) in overlap_commands(tick) {
            replay.put(offset, value);
        }
        replay.tick();
    }
}

fn overlap_commands(tick: u64) -> &'static [(usize, u16)] {
    match tick {
        0 => &[(0x100, 0x410a), (0x118, 0x4043)],
        29 => &[(0x100, 0x418c), (0x114, 0x4010)],
        303 => &[(0x100, 0), (0x118, 0x4043)],
        510 => &[(0x114, 0), (0x118, 0)],
        _ => &[],
    }
}

/// Run the H8 on its own clock and render its recorded bus transactions
/// at their actual sample indices and with the writes grouped by tick.
#[test]
fn timed_chip_replay() {
    let Some(rom) = local_rom() else { return };
    let mut oracle = Oracle::new(&rom.mcu, &rom.samples, &[0; shared::LEN]);
    oracle.run_idle_tick().unwrap();
    oracle.ram_mut()[0x100..0x102].fill(0);
    oracle.run_idle_tick().unwrap();
    for tick in 0..600 {
        for &(offset, value) in overlap_commands(tick) {
            oracle.ram_mut()[offset..offset + 2].copy_from_slice(&value.to_be_bytes());
        }
        oracle.run_idle_tick().unwrap();
    }
    let trace = oracle.take_trace();
    let end = sample_at(oracle.cycle() + TIMER_PERIOD);

    let timed = render_chip(&rom.samples, &trace, end, false);
    let grouped = render_chip(&rom.samples, &trace, end, true);
    let first = timed.iter().position(|frame| *frame != [0; 4]).unwrap();
    let first_grouped = grouped.iter().position(|frame| *frame != [0; 4]).unwrap();
    let differences = timed.iter().zip(&grouped).filter(|(a, b)| a != b).count();
    eprintln!(
        "{end} frames, onset at {first} (timed) and {first_grouped} (tick), {differences} differing frames"
    );

    if let Some(directory) = std::env::var_os("NCV2_SOUND_REPLAY_DIR") {
        let directory = std::path::Path::new(&directory);
        export_replay(directory, "timed", &trace, false, &timed);
        export_replay(directory, "tick", &trace, true, &grouped);

        let (samples, branches) = chip_branch_trace();
        let pcm = render_chip(&samples, &branches, 4096, false);
        std::fs::write(directory.join("chip-branches.bin"), samples).unwrap();
        export_replay(directory, "chip-branches", &branches, false, &pcm);
    }
}

fn export_replay(
    directory: &std::path::Path,
    name: &str,
    trace: &[Transaction],
    group: bool,
    pcm: &[[i16; 4]],
) {
    use std::io::Write;

    let mut events = std::io::BufWriter::new(
        std::fs::File::create(directory.join(format!("{name}.tsv"))).unwrap(),
    );
    for tx in trace {
        let Some((mode, sample)) = replay_sample(tx, group) else {
            continue;
        };
        writeln!(
            events,
            "{mode} {sample} {} {} {}",
            tx.address - 0xa00000,
            tx.data,
            tx.mask
        )
        .unwrap();
    }
    writeln!(events, "E {} 0 0 0", pcm.len()).unwrap();
    events.flush().unwrap();
    let bytes: Vec<_> = pcm
        .iter()
        .flatten()
        .flat_map(|sample| sample.to_le_bytes())
        .collect();
    std::fs::write(directory.join(format!("{name}.pcm")), bytes).unwrap();
}

/// Sample paths independent of the World music used in the timed replay.
/// The first chord drives all four sums past the 16-bit output range.
fn chip_branch_trace() -> (Vec<u8>, Vec<Transaction>) {
    let mut samples = vec![0x7f; 0x20000];
    samples[0x10100..0x10108].copy_from_slice(&[0, 0x80, 0x7f, 0xff, 0x20, 0xa0, 0x33, 0xcc]);
    let mut trace = Vec::new();
    let mut write = |cycle, offset: u32, data| {
        trace.push(Transaction {
            cycle,
            tick: 0,
            pc: 0,
            access: Access::ChipWrite,
            address: 0xa00000 + offset,
            data,
            mask: 0xffff,
        })
    };
    for voice in 0..32 {
        let base = 16 * voice;
        for (register, data) in [
            (0, 0xffff),
            (2, 0xffff),
            (4, 0xffff),
            (6, 0x4002),
            (8, 0),
            (10, 0xffff),
            (12, 4),
            (14, 0),
        ] {
            write(0, base + register, data);
        }
    }
    write(0, 0x404, 32);
    for voice in 0..32 {
        write(300_000, 16 * voice + 6, 0x2000);
    }
    write(300_000, 0x404, 32);

    // Noise voices share the LFSR. The other voices exercise mu-law,
    // reverse loops, phase bits and linked addressing.
    for (voice, flags) in [0x4010, 0x4190, 0x400b, 0x4022].into_iter().enumerate() {
        let base = 16 * voice as u32;
        for (register, data) in [
            (0, 0xfeaf),
            (2, 0xbcff),
            (4, 0xe234),
            (6, flags),
            (8, 1),
            (10, 0x0101),
            (12, 0x0107),
            (14, 0x0100),
        ] {
            write(310_000, base + register, data);
        }
    }
    write(310_000, 0x404, 32);
    // Change the link bank selected by the already playing voice.
    write(310_100, 3 * 16 + 10, 0);
    (samples, trace)
}

fn sample_at(cycle: u64) -> usize {
    (cycle * 85_333 / ncv2_audio::driver::H8_CLOCK_HZ) as usize
}

fn replay_sample(tx: &Transaction, grouped: bool) -> Option<(char, usize)> {
    let mode = match tx.access {
        Access::ChipWrite => 'W',
        Access::ChipRead if !grouped => 'R',
        // Grouping changes busy timing, so keep the recorded writes on
        // both schedules and check captured reads at their original times.
        _ => return None,
    };
    let cycle = if !grouped {
        tx.cycle
    } else if tx.tick == 0 {
        0
    } else {
        ncv2_audio::driver::FIRST_TICK + (tx.tick - 1) * TIMER_PERIOD
    };
    Some((mode, sample_at(cycle)))
}

fn render_chip(samples: &[u8], trace: &[Transaction], end: usize, grouped: bool) -> Vec<[i16; 4]> {
    let mut chip = ncv2_audio::C352::new();
    let mut pcm = Vec::with_capacity(end);
    for tx in trace {
        let Some((mode, sample)) = replay_sample(tx, grouped) else {
            continue;
        };
        assert!(sample >= pcm.len());
        pcm.extend((pcm.len()..sample).map(|_| chip.tick(samples)));
        let offset = (tx.address - 0xa00000) / 2;
        if mode == 'R' {
            assert_eq!(chip.read(offset) & tx.mask, tx.data, "{tx:?}");
        } else if tx.mask == 0xffff {
            chip.write(offset, tx.data);
        } else if offset != 0x202 {
            let old = chip.read(offset);
            chip.write(offset, (old & !tx.mask) | tx.data);
        }
    }
    pcm.extend((pcm.len()..end).map(|_| chip.tick(samples)));
    pcm
}

fn test_wave(rom: &mut RomSet, flags: u16) {
    rom.mcu[0x8002..0x8004].copy_from_slice(&0x7c00u16.to_le_bytes());
    rom.mcu[0x7c00..0x7c02].copy_from_slice(&0x7c20u16.to_le_bytes());
    for (index, word) in [0u16, 0, flags, 1, 80, 0].into_iter().enumerate() {
        let address = 0x7c20 + 2 * index;
        rom.mcu[address..address + 2].copy_from_slice(&word.to_le_bytes());
    }
}

fn voice_event(replay: &mut Replay<'_>, value: u8, kind: u8) {
    let cursor = replay.ram[0xc035];
    let entry = 0xc080 + 8 * usize::from(cursor & 7);
    replay.put(0xc034, u16::from_be_bytes([cursor.wrapping_add(1), cursor]));
    replay.put(entry, replay.native.clock().wrapping_add(0x40));
    replay.put(entry + 2, u16::from_be_bytes([value, kind]));
    replay.put(entry + 4, 0xe000);
    replay.put(entry + 6, 0x0200);
}

#[test]
fn key_event_variants_and_linked_sample_match() {
    let Some(mut rom) = local_rom() else { return };
    test_wave(&mut rom, 0x0022);
    for (index, word) in [0u16, 81, 0, 100, 0x8022, 1, 101, 0x8022, 10]
        .into_iter()
        .enumerate()
    {
        let address = 0x7c2c + 2 * index;
        rom.mcu[address..address + 2].copy_from_slice(&word.to_le_bytes());
    }
    let mut replay = Replay::idle(&rom);
    replay.put(0xe000, 0x8000);
    replay.put(0xe006, 0x0101);
    replay.put(0xe00a, 0x0210);
    replay.put(0xe00c, 0x0102);
    replay.put(0xe00e, 0x7d00);
    for (value, kind) in [
        (45, 0),
        (8, 1),
        (2, 2),
        (5, 3),
        (40, 0x80),
        (0x80, 0),
        (0x7f, 0x80),
    ] {
        voice_event(&mut replay, value, kind);
        for _ in 0..10 {
            replay.tick();
        }
    }
}

#[test]
fn timed_pan_streams_match() {
    let Some(mut rom) = local_rom() else { return };
    test_wave(&mut rom, 0x0002);
    rom.mcu[0x8008..0x800a].copy_from_slice(&0x7d00u16.to_le_bytes());
    rom.mcu[0x7d00..0x7d02].copy_from_slice(&0x7d20u16.to_le_bytes());
    rom.mcu[0x4030..0x4032].copy_from_slice(&0x2000u16.to_be_bytes());
    for (mode, stream) in [
        (0x7e, [3, 8, 0x83, 0, 0, 0x7f, 0x10, 0x90, 0x33, 0x80]),
        (0x7c, [3, 8, 12, 0x83, 0, 0, 0, 0x7f, 0x10, 0x33]),
        (0x7c, [1, 0, 0, 0x0a, 0, 0x20, 0x80, 0, 0, 0]),
        (0x7c, [1, 0, 0, 0x0a, 0, 0xe0, 0x82, 0, 0, 0]),
        (0x7c, [1, 0, 0, 0x84, 0, 0x20, 0x80, 0, 0, 0]),
    ] {
        rom.mcu[0x7d20..][..stream.len()].copy_from_slice(&stream);
        rom.mcu[0x7d20 + stream.len()] = 0x80;
        let mut replay = Replay::idle(&rom);
        replay.put(0x0582, 0x0100); // Exercise r0h on the last voice.
        replay.put(0xe002, 1);
        replay.put(0xe00e, mode << 8);
        voice_event(&mut replay, 55, 0);
        for _ in 0..64 {
            replay.tick();
        }
    }
}

#[test]
fn pan_stream_selector_advance_and_retrigger_match() {
    let Some(mut rom) = local_rom() else { return };
    test_wave(&mut rom, 2);
    rom.mcu[0x8008..0x800a].copy_from_slice(&0x7d00u16.to_le_bytes());
    rom.mcu[0x7d00..0x7d04].copy_from_slice(&[0x20, 0x7d, 0x40, 0x7d]);
    for (mode, first, second) in [
        (0x7e, &[0xff, 3, 0x81, 3, 5, 0x80][..], &[0xff, 5, 0x80][..]),
        (
            0x7c,
            &[0xff, 3, 4, 0x81, 0xff, 5, 6, 0x80][..],
            &[0xff, 5, 6, 0x80][..],
        ),
    ] {
        rom.mcu[0x7d20..][..first.len()].copy_from_slice(first);
        rom.mcu[0x7d40..][..second.len()].copy_from_slice(second);
        let mut replay = Replay::idle(&rom);
        replay.put(0x0582, 0x0100);
        replay.put(0xe002, 1);
        replay.put(0xe00e, mode << 8);
        for note in [55, 50, 58] {
            voice_event(&mut replay, note, 0);
            replay.tick();
        }
        assert_eq!(replay.ram[0xe003], 2);
    }
}

#[test]
fn static_pan_saturates_both_rear_offsets() {
    let Some(mut rom) = local_rom() else { return };
    test_wave(&mut rom, 2);
    let mut replay = Replay::idle(&rom);
    replay.put(0xe00e, 0x3f00);
    for axis in [0x3f, 0xc0] {
        replay.put(0xe002, axis);
        voice_event(&mut replay, 55, 0);
        replay.tick();
    }
}

#[test]
fn modulation_shapes_match() {
    let Some(mut rom) = local_rom() else { return };
    test_wave(&mut rom, 0x0002);
    rom.mcu[0x800a..0x800c].copy_from_slice(&0x7d00u16.to_le_bytes());
    for mode in 0..=15 {
        eprintln!("modulation shape {mode}");
        rom.mcu[0x7d00..0x7d08].copy_from_slice(&[mode, 1, 0x45, 0xfe, 0x48, 0xfc, 0x54, 0x7f]);
        let mut replay = Replay::idle(&rom);
        replay.put(0xe00c, 0x0100);
        voice_event(&mut replay, 55, 0);
        for _ in 0..200 {
            replay.tick();
        }
    }
}

#[test]
fn linked_wave_continuations_follow_the_descriptor() {
    let Some(mut rom) = local_rom() else { return };
    for (state, branch) in [(0xff00, false), (0x7f00, false), (0x7f00, true)] {
        let target = match (state, branch) {
            (0xff00, _) => 0x7c29,
            (_, true) => 0x7c40,
            _ => 0x7c28,
        };
        for (address, word) in [
            (0x7c22, 0x8822u16),
            (0x7c26, 50),
            (0x7c28, if branch { 0x8000 } else { 0x30 }),
            (0x7c2a, target),
            (0x7c2c, 0x21),
            (0x7c40, 0x40),
            (0x7c42, 0x8800),
            (0x7c44, 0x41),
        ] {
            rom.mcu[address..address + 2].copy_from_slice(&word.to_le_bytes());
        }
        let mut replay = Replay::idle(&rom);
        replay.put(0x500, 6);
        replay.put(0x502, 0x8820);
        replay.put(0x4fe, 0x0100);
        replay.tick();
        replay.put(0xc006, 0x00ff); // first continuation carries into the selector byte
        replay.put(0xc012, 0x7c20);
        replay.put(0xc032, state);
        replay.put(0xc038, 0xff00);
        replay.put(0xc05a, 0x32f6);
        replay.put(0xc05c, 0x32f6);
        replay.put(0xc060, 0x3242);
        if state == 0x7f00 {
            replay.put(0xc006, 0);
        }
        replay.tick();
        if state == 0xff00 {
            assert_eq!(&replay.ram[0xc006..0xc008], &[1, 0]);
        }
    }
}

#[test]
fn parameter_pitch_glide_and_redirected_level_match() {
    let Some(mut rom) = local_rom() else { return };
    test_wave(&mut rom, 2);
    rom.mcu[0x8006..0x8008].copy_from_slice(&0x7d00u16.to_le_bytes());
    rom.mcu[0x7d00..0x7d04].copy_from_slice(&[0x20, 0x7d, 0x28, 0x7d]);
    rom.mcu[0x7d20..0x7d22].copy_from_slice(&[0, 1]);
    rom.mcu[0x7d28..0x7d2e].copy_from_slice(&[0x7f, 0x80, 0xfe, 0x7f, 0xa0, 0xff]);
    let mut replay = Replay::idle(&rom);
    replay.put(0xe002, 1);
    replay.put(0xe006, 0x0100);
    replay.put(0xe00c, 0x0008);
    replay.put(0xe00e, 0x4001);
    voice_event(&mut replay, 55, 0);
    for tick in 0..120 {
        match tick {
            0 => replay.put(0x0202, 0x3380),
            40 => replay.put(0x0202, 0x1003),
            60 => replay.put(0x0202, 0x9090),
            90 => voice_event(&mut replay, 0x7f, 0),
            _ => {}
        }
        replay.tick();
    }
}

#[test]
fn unsupported_script_is_strict_or_retires_only_its_sequence() {
    let Some(mut rom) = local_rom() else { return };
    let script = 0x7fe00;
    rom.mcu[script] = 0x3f; // Explicit unsupported opcode, not ROM data.
    let mut replay = Replay::idle(&rom);
    replay.put(0x100, 0x410a);
    replay.tick();
    replay.put(0x9500, 0xffc0);
    replay.put(0x9510, script as u16);
    replay.put(0x9512, 0x0700);
    // Claimed physical voice 0 has a pending event and busy chip state.
    replay.put(0xd800, 0x0100);
    replay.put(0x9f00, 0xa000);
    // Voice 1 has a weaker claim from the failed sequence, but another
    // sequence owns its hardware. Recovery must leave it alone.
    replay.put(0xd820, 0x0100);
    replay.put(0x9f02, 0xa100);
    replay.put(0xc0f8, 1);
    replay.put(0xc034, 0x0100);
    replay.put(0xc038, 1);
    let cycle = replay.native.next_tick();
    let mut strict = replay.clone();
    assert_eq!(
        strict.advance(cycle),
        Err(Boundary::Opcode {
            slot: 0,
            address: script as u32,
            opcode: 0x3f
        })
    );
    replay.native.set_strict(false);
    replay.advance(cycle).unwrap();
    let faults = replay.native.take_faults();
    assert_eq!(faults.len(), 1);
    assert_eq!(faults[0].sound_id, 0x10a);
    assert_eq!(replay.ram[0xc038..0xc03a], [0, 0]);
    assert_eq!(replay.ram[0xc034], replay.ram[0xc035]);
    assert_eq!(replay.ram[0xc0f8..0xc0fa], [0, 1]);
    replay.put(0xc0f8, 0); // Restore the synthetic unrelated voice before ticking.
    assert_eq!(replay.ram[0x100] & 0x80, 0);
    replay.advance(cycle + TIMER_PERIOD * 10).unwrap();
    assert!(replay.native.take_faults().is_empty());
    // Retry the same failed script: the frontend must receive no duplicate.
    replay.put(0x100, 0x810a);
    replay.put(0x950a, 0x810a);
    replay.advance(cycle + TIMER_PERIOD * 11).unwrap();
    assert!(replay.native.take_faults().is_empty());
    replay.put(0x580, 0x5a5a);
    replay.advance(cycle + TIMER_PERIOD * 12).unwrap();
    assert_eq!(replay.ram[0x580..0x582], [0, 0]);
}
