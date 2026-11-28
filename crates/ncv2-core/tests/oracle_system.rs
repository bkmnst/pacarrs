//! Differential tests of the collection's system layer
//! (`ncv2_core::system`) against the original routines, on generated
//! states.  Requires `NCV2_ROM_PATH`; skipped otherwise.

use ncv2_core::Ram;
use ncv2_core::sound;
use ncv2_core::system::tasks::{self, fields, kind, vars};
use ncv2_core::system::{Machine, Tasks, boot, eeprom, frame, global, stats, video};
use ncv2_graphics::VdpPorts;
use ncv2_oracle::{Board, Fault, Registers};
use ncv2_rom::RomSet;

const CASES: usize = 300;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn byte(&mut self) -> u8 {
        self.next() as u8
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
    fn fill(&mut self, bytes: &mut [u8]) {
        bytes.iter_mut().for_each(|b| *b = self.byte());
    }
}

fn roms() -> Option<RomSet> {
    match ncv2_rom::rom_path_from_env() {
        Some(path) => Some(RomSet::load(&path).expect("ROM set").0),
        None => {
            eprintln!("NCV2_ROM_PATH not set; skipping");
            None
        }
    }
}

fn machine_from(board: &Board) -> Machine {
    let mut machine = Machine {
        ram: Ram::from_image(&board.ram),
        vdp: board.vdp.clone(),
        ..Machine::default()
    };
    machine.eeprom.copy_from_slice(&board.eeprom);
    machine
}

/// Everything below the stack must match.
fn assert_same(what: &str, machine: &Machine, board: &Board) {
    let ours = machine.ram.image();
    let diffs: Vec<String> = (0..0xfe00)
        .filter(|&i| ours[i] != board.ram[i])
        .take(16)
        .map(|i| {
            format!(
                "{:06x}: native {:02x} original {:02x}",
                0x40_0000 + i,
                ours[i],
                board.ram[i]
            )
        })
        .collect();
    assert!(diffs.is_empty(), "{what}: {diffs:#?}");
    assert!(machine.eeprom[..] == board.eeprom[..], "{what}: EEPROM");
    let (a, b) = (&machine.vdp, &board.vdp);
    assert!(a.name_table == b.name_table, "{what}: name table");
    assert!(a.sprites == b.sprites, "{what}: sprites");
    assert!(a.scroll == b.scroll, "{what}: scroll");
    assert!(a.palette == b.palette, "{what}: palette");
    assert_eq!(a.regs, b.regs, "{what}: registers");
}

fn call(board: &mut Board, entry: u32, registers: Registers) -> ncv2_oracle::Outcome {
    let outcome = board
        .call(entry, registers)
        .unwrap_or_else(|e| panic!("{entry:#x}: {e}"));
    // `0x33f4` (spawn) and `0x3452` (unlink, used by kill and
    // kill-descendants) update the successor's back link without a null
    // check; with no successor the write lands in ROM (`0 + 4`) and is
    // dropped.
    // `0x34a2` may also follow that null link while counting descendants,
    // which ends in an address error (vector 3).
    let unexpected: Vec<_> = outcome
        .faults
        .iter()
        .filter(|f| {
            let tolerated = match f {
                Fault::RomWrite { address: 4..=7 } => [0x33f4, 0x344c, 0x34a2].contains(&entry),
                Fault::ExceptionVector { address: 12..=15 } => entry == 0x34a2,
                _ => false,
            };
            !tolerated
        })
        .collect();
    assert!(unexpected.is_empty(), "{entry:#x}: {unexpected:?}");
    outcome
}

#[test]
fn system_code_is_the_analysed_revision() {
    let Some(roms) = roms() else { return };
    ncv2_core::system::verify_rom(&roms).expect("pinned routines");
}

#[test]
fn statistics_match_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x5747_1234);
    let mut events = [0usize; 9];
    for case in 0..CASES {
        let mut board = Board::new(&roms.maincpu);
        rng.fill(&mut board.ram);
        rng.fill(&mut board.eeprom);
        // Counters near the cap, sometimes.
        for i in 0..20u32 {
            let value = if rng.chance(30) {
                stats::CAP - rng.below(3) as u32
            } else {
                rng.next() as u32 % stats::CAP
            };
            board.write_ram(stats::COUNTERS + 4 * i, &value.to_be_bytes());
        }
        for address in [stats::IDLE_FRAMES, stats::PLAY_FRAMES, stats::BIT30_FRAMES] {
            let value = stats::CAP - rng.below(4) as u32 * (rng.below(2) as u32 * 1000);
            board.write_ram(address, &value.to_be_bytes());
        }
        // Tallies near their cap of 999.
        for base in [stats::TALLIES_A, stats::TALLIES_B] {
            for i in 0..14u32 {
                if rng.chance(50) {
                    let value = 990 + rng.below(12) as u16;
                    board.write_ram(base + 2 * i, &value.to_be_bytes());
                }
            }
        }
        for address in [stats::BOTH_MODE_1, stats::BOTH_MODE_2] {
            board.write_ram(address, &[0, rng.below(2) as u8]);
        }
        for p in 0..2 {
            board.write_ram(stats::PLAYER_MODES + 2 * p, &[0, rng.below(3) as u8]);
        }
        // An event queue of valid events.
        let mut queue: Vec<u16> = Vec::new();
        for _ in 0..rng.below(5) {
            let code = 1 + rng.below(8) as u16;
            events[usize::from(code)] += 1;
            queue.push(code);
            match code {
                1 => queue.push(rng.below(8) as u16),
                3..=5 => queue.push(rng.below(6) as u16),
                6 | 7 => {
                    queue.push(rng.below(14) as u16);
                    queue.push(if rng.chance(50) {
                        rng.below(4) as u16
                    } else {
                        rng.next() as u16
                    });
                }
                _ => {}
            }
        }
        queue.push(0);
        let bytes: Vec<u8> = queue.iter().flat_map(|w| w.to_be_bytes()).collect();
        board.write_ram(stats::QUEUE, &bytes);
        let mut machine = machine_from(&board);
        call(&mut board, 0x19934, Registers::default());
        stats::vblank(&mut machine);
        assert_same(&format!("case {case} queue {queue:?}"), &machine, &board);
    }
    assert!(
        events[1..].iter().all(|&n| n > 10),
        "event coverage {events:?}"
    );
}

#[test]
fn queue_reset_and_sound_flush_match_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x0bad_cafe);
    for case in 0..CASES {
        let mut board = Board::new(&roms.maincpu);
        rng.fill(&mut board.ram);
        for channel in 0..32 {
            if rng.chance(50) {
                board.write_ram(sound::COMMAND_SLOTS + 2 * channel, &[0, 0]);
            }
        }
        let mut machine = machine_from(&board);
        call(&mut board, 0x14c1e, Registers::default());
        call(&mut board, 0x14792, Registers::default());
        stats::reset_queue(&mut machine.ram);
        sound::flush(&mut machine.ram);
        assert_same(&format!("case {case}"), &machine, &board);
    }
}

fn random_video_globals(rng: &mut Rng, board: &mut Board) {
    rng.fill(&mut board.ram[0x800..0x900]);
    for offset in [106u32, 156] {
        if rng.chance(50) {
            let value = if offset == 106 { 3 } else { 0 };
            board.write_ram(global(offset), &[0, value]);
        }
    }
}

#[test]
fn video_shadow_and_upload_match_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x1d60_0608);
    for case in 0..CASES {
        let mut board = Board::new(&roms.maincpu);
        rng.fill(&mut board.ram);
        random_video_globals(&mut rng, &mut board);
        board.vdp = VdpPorts::with_mode(rng.below(4) as u8, rng.chance(50));
        rng.fill(&mut board.vdp.palette.as_flattened_mut()[..]);
        let mut machine = machine_from(&board);
        let outcome = call(&mut board, 0x2720, Registers::default());
        let mut system = ncv2_core::system::handlers::SystemTasks::new(&roms).unwrap();
        assert!(ncv2_core::system::PartialTasks::try_run(
            &mut system,
            &mut machine,
            0x271a,
            0
        ));
        assert_eq!(machine.residue.d[1], outcome.registers.d[1]);
        assert_eq!(machine.residue.d[4] as u16, outcome.registers.d[4] as u16);
        assert_eq!(machine.residue.d[7], outcome.registers.d[7]);
        assert_same(&format!("shadow case {case}"), &machine, &board);
        let outcome = call(&mut board, 0x2a32, Registers::default());
        video::vblank_upload(&mut machine);
        assert_same(&format!("upload case {case}"), &machine, &board);
        let bank = outcome.io.iter().rev().find_map(|e| match e {
            ncv2_oracle::IoEvent::CuskeyWrite {
                offset: 0x0d,
                value,
            } => Some(value & 3),
            _ => None,
        });
        assert_eq!(bank, Some(machine.gfx_bank), "gfx bank case {case}");
    }
}

fn live_tasks(ram: &Ram) -> Vec<u32> {
    let mut list = Vec::new();
    let mut task = ram.l(vars::ROOT);
    while task != 0 && list.len() < 200 {
        list.push(task);
        task = ram.l(task + fields::NEXT);
    }
    list
}

/// Random spawn / kill / kill-descendants sequences from a fresh task
/// system, each step compared with the original routine.
#[test]
fn task_operations_match_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x7a5c_0001);
    let mut counts = [0usize; 6];
    for case in 0..40 {
        let mut board = Board::new(&roms.maincpu);
        rng.fill(&mut board.ram);
        let mut machine = machine_from(&board);
        call(&mut board, 0x32ce, Registers::default());
        tasks::init(&mut machine.ram);
        assert_same(&format!("init case {case}"), &machine, &board);
        // Early steps mostly spawn (to reach the 127-task limit).
        for step in 0..400 {
            let live = live_tasks(&machine.ram);
            let what = format!("case {case} step {step}");
            let roll = if step < 200 {
                if rng.chance(95) { 0 } else { 5 }
            } else {
                match rng.below(20) {
                    0..=7 => 0,
                    8..=17 => 5,
                    _ => 9,
                }
            };
            match roll {
                0..=4 => {
                    let parent = live[rng.below(live.len() as u64) as usize];
                    let kind_ = if rng.chance(50) {
                        kind::OBJECT
                    } else {
                        kind::TASK
                    };
                    let keep = rng.chance(20);
                    let mut registers = Registers::default();
                    registers.a[5] = parent;
                    registers.d[0] = u32::from(kind_);
                    let outcome = call(&mut board, if keep { 0x33f4 } else { 0x3350 }, registers);
                    let spawned = if keep {
                        tasks::spawn_keep(&mut machine.ram, parent, kind_)
                    } else {
                        tasks::spawn(&mut machine.ram, parent, kind_)
                    };
                    let carry = outcome.registers.sr & 1 != 0;
                    assert_eq!(spawned.is_some(), carry, "{what}: spawn result");
                    if let Some(block) = spawned {
                        assert_eq!(outcome.registers.a[4], block, "{what}: block");
                        counts[usize::from(keep)] += 1;
                    } else {
                        counts[2] += 1;
                    }
                }
                5..=8 => {
                    let childless: Vec<u32> = live[1..]
                        .iter()
                        .copied()
                        .filter(|&t| machine.ram.w(t + fields::CHILDREN) == 0)
                        .collect();
                    if childless.is_empty() {
                        continue;
                    }
                    let task = childless[rng.below(childless.len() as u64) as usize];
                    let mut registers = Registers::default();
                    registers.a[5] = task;
                    call(&mut board, 0x344c, registers);
                    tasks::kill(&mut machine.ram, task).expect("childless");
                    counts[3] += 1;
                }
                _ => {
                    let parents: Vec<u32> = live[1..]
                        .iter()
                        .copied()
                        .filter(|&t| machine.ram.w(t + fields::CHILDREN) != 0)
                        .collect();
                    if parents.is_empty() {
                        continue;
                    }
                    let task = parents[rng.below(parents.len() as u64) as usize];
                    let mut registers = Registers::default();
                    registers.a[5] = task;
                    let outcome = call(&mut board, 0x34a2, registers);
                    let native = tasks::kill_descendants(&mut machine.ram, &roms.maincpu, task);
                    // Descendants at the end of the list: both crash.
                    let crashed = outcome
                        .faults
                        .iter()
                        .any(|f| matches!(f, Fault::ExceptionVector { address: 12..=15 }));
                    assert_eq!(
                        native.is_err(),
                        crashed,
                        "{what}: {native:?} vs {:?}",
                        outcome.faults
                    );
                    if crashed {
                        counts[5] += 1;
                        break;
                    }
                    counts[4] += 1;
                }
            }
            assert_same(&what, &machine, &board);
        }
    }
    assert!(counts.iter().all(|&n| n > 20), "coverage {counts:?}");
}

/// Handlers are stubs: the oracle returns immediately, the native side
/// records the call order.  Some stubs turn their task into an object.
struct Recorder {
    calls: Vec<(u32, u32)>,
}

impl Tasks for Recorder {
    fn run(&mut self, machine: &mut Machine, handler: u32, task: u32) {
        self.calls.push((handler, task));
        let _ = machine;
    }
    fn hook(&mut self, _machine: &mut Machine, hook: u32) {
        self.calls.push((hook, 0));
    }
}

const STUBS: [u32; 4] = [0x1000, 0x1004, 0x1008, 0x100c];

#[test]
fn scheduler_matches_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x5c4e_d01e);
    for case in 0..100 {
        let mut board = Board::new(&roms.maincpu);
        rng.fill(&mut board.ram);
        let mut machine = machine_from(&board);
        tasks::init(&mut machine.ram);
        for _ in 0..rng.below(120) {
            let live = live_tasks(&machine.ram);
            let parent = live[rng.below(live.len() as u64) as usize];
            let kind_ = if rng.chance(50) {
                kind::OBJECT
            } else {
                kind::TASK
            };
            tasks::spawn(&mut machine.ram, parent, kind_);
        }
        for task in live_tasks(&machine.ram) {
            let stub = STUBS[rng.below(4) as usize];
            machine.ram.set_l(task + fields::HANDLER, stub);
        }
        if rng.chance(30) {
            machine.ram.set_w(vars::PAUSED, 1);
        }
        board.ram.copy_from_slice(machine.ram.image());
        board.stubs = STUBS.to_vec();
        let outcome = call(&mut board, 0x265e, Registers::default());
        let mut recorder = Recorder { calls: Vec::new() };
        tasks::run_all(&mut machine, &mut recorder);
        let original: Vec<(u32, u32)> = outcome
            .stub_calls
            .iter()
            .map(|c| (c.address, c.registers.a[5]))
            .collect();
        assert_eq!(recorder.calls, original, "case {case}: call order");
        for (stub, native) in outcome.stub_calls.iter().zip(&recorder.calls) {
            assert_eq!(stub.registers.d[0], native.1, "case {case}: d0");
        }
        assert_same(&format!("case {case}"), &machine, &board);
    }
}

struct Handshake;

impl frame::SubCpu for Handshake {
    fn exchange(&mut self, machine: &mut Machine) {
        machine.ram.set_w(frame::HANDSHAKE, 0);
    }
}

/// VBlank interrupt and main-loop pass on random states, with the task
/// handlers and hooks stubbed.
#[test]
fn vblank_and_main_pass_match_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x0024_08ab);
    let mut skipped = 0;
    for case in 0..CASES {
        let mut board = Board::new(&roms.maincpu);
        rng.fill(&mut board.ram);
        random_video_globals(&mut rng, &mut board);
        let mut machine = machine_from(&board);
        tasks::init(&mut machine.ram);
        for _ in 0..rng.below(20) {
            let live = live_tasks(&machine.ram);
            let parent = live[rng.below(live.len() as u64) as usize];
            tasks::spawn(&mut machine.ram, parent, kind::OBJECT);
        }
        for task in live_tasks(&machine.ram) {
            machine.ram.set_l(task + fields::HANDLER, STUBS[0]);
        }
        let ram = &mut machine.ram;
        ram.set_w(frame::IRQ_ENABLED, 1);
        ram.set_w(frame::SERVICE_ACTIVE, 0);
        ram.update_b(frame::SUB_STATUS, |v| v & !0b110);
        if rng.chance(70) {
            ram.update_b(frame::SUB_STATUS, |v| v & !1);
        }
        if rng.chance(50) {
            ram.set_w(frame::VBLANK_DONE, 0);
        }
        if rng.chance(50) {
            ram.set_w(tasks::vars::PAUSED, 0);
        }
        if rng.chance(50) {
            ram.set_l(frame::RASTER_HOOK, 0);
        }
        for hook in frame::HOOKS {
            let value = if rng.chance(50) {
                0
            } else {
                STUBS[1 + rng.below(3) as usize]
            };
            ram.set_l(hook, value);
        }
        // Statistics: an empty queue and plausible counters.
        ram.set_w(stats::QUEUE, 0);
        ram.set_l(stats::ACTIVE, 0x8000_0001);
        if ram.b(frame::SUB_STATUS) & 1 != 0 {
            skipped += 1;
        }
        board.ram.copy_from_slice(machine.ram.image());
        board.stubs = STUBS.to_vec();
        let registers = Registers {
            sr: 0x2000,
            ..Registers::default()
        };
        let irq = board.interrupt(0x2408, 1, registers).expect("IRQ1");
        assert!(irq.faults.is_empty(), "{:?}", irq.faults);
        let mut recorder = Recorder { calls: Vec::new() };
        frame::vblank(&mut machine, &mut recorder).expect("supported path");
        let hooks: Vec<u32> = irq.stub_calls.iter().map(|c| c.address).collect();
        let native: Vec<u32> = recorder.calls.iter().map(|c| c.0).collect();
        assert_eq!(native, hooks, "case {case}: hooks");
        assert_same(&format!("vblank case {case}"), &machine, &board);

        let body = board
            .run_until(0x2502, registers, &[0x251e, 0x24fc])
            .expect("body");
        assert!(body.faults.is_empty(), "{:?}", body.faults);
        if body.stopped_at == Some(0x251e) {
            board.write_ram(frame::HANDSHAKE, &[0, 0]);
            let tail = board.run_until(0x251e, registers, &[0x24fc]).expect("tail");
            assert!(tail.faults.is_empty(), "{:?}", tail.faults);
        }
        frame::main_pass(&mut machine, &mut recorder, &mut Handshake);
        assert_same(&format!("main pass case {case}"), &machine, &board);
    }
    assert!(
        skipped > 20 && skipped < CASES - 20,
        "skip coverage {skipped}"
    );
}

#[test]
fn sprite_builder_matches_original() {
    use ncv2_core::system::sprites;
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x5b17_e5ed);
    for case in 0..CASES {
        let mut board = Board::new(&roms.maincpu);
        rng.fill(&mut board.ram);
        let count = match rng.below(4) {
            0 => rng.below(2) as u16,
            1 => 60 + rng.below(30) as u16,
            _ => rng.below(64) as u16,
        };
        board.write_ram(vars::OBJECT_COUNT, &count.to_be_bytes());
        for i in 0..u32::from(count) {
            let object = tasks::BLOCKS + tasks::BLOCK_SIZE * rng.below(128) as u32;
            board.write_ram(vars::OBJECT_LIST + 4 * i, &object.to_be_bytes());
            let visible = if rng.chance(25) {
                0
            } else {
                rng.below(3) as u16
            };
            board.write_ram(object + sprites::fields::VISIBLE, &visible.to_be_bytes());
            if rng.chance(30) {
                board.write_ram(
                    object + sprites::fields::PRIORITY,
                    &[[0, 255, 1][rng.below(3) as usize]],
                );
            }
        }
        let mut machine = machine_from(&board);
        let outcome = call(&mut board, 0x13fd6, Registers::default());
        sprites::build_with_residue(&mut machine);
        assert_eq!(
            machine.residue.d[1], outcome.registers.d[1],
            "D1 case {case}"
        );
        assert_eq!(machine.residue.d[4] as u16, outcome.registers.d[4] as u16);
        assert_eq!(machine.residue.d[5] as u16, outcome.registers.d[5] as u16);
        assert_eq!(machine.residue.d[7], outcome.registers.d[7]);
        assert_same(&format!("case {case} ({count} objects)"), &machine, &board);
    }
}

#[test]
fn coin_task_matches_original() {
    use ncv2_core::sound::SoundChannels;
    use ncv2_core::system::credits::{self, vars as c};
    let Some(roms) = roms() else { return };
    let channels = SoundChannels::extract(&roms).expect("sound table");
    let mut rng = Rng(0xc0_1d5);
    let mut started = 0;
    let mut coins = 0;
    for case in 0..CASES * 4 {
        let mut board = Board::new(&roms.maincpu);
        board.acks = vec![(credits::SOUND_RESET, credits::SOUND_RESET_REQUEST)];
        rng.fill(&mut board.ram);
        let task = tasks::BLOCKS + tasks::BLOCK_SIZE * (1 + rng.below(127) as u32);
        let small = |rng: &mut Rng, n: u64| (rng.below(n) as u16).to_be_bytes();
        board.write_ram(task + 32, &small(&mut rng, 2));
        for (address, n) in [
            (c::CHIME_RESET, 2),
            (c::CHIME_PLAIN, 2),
            (c::GAME, 3),
            (c::ARRANGEMENT, 2),
            (c::GAME_VARIANT, 2),
            (c::START_MODE, 2),
            (c::START_ENABLED, 2),
            (c::START_BLOCKED, 2),
            (c::START_BLOCKED + 2, 2),
            (c::STARTED, 2),
            (c::STARTED + 2, 2),
            (c::CONTINUING, 2),
            (c::CONTINUING + 2, 2),
            (c::CREDITS_PER_START, 4),
            (c::HALF_PRICE_CONTINUE, 2),
            (c::COIN_MULTIPLIER, 4),
            (c::COINS_PER_BONUS, 5),
            (c::BONUS_CREDITS, 3),
            (c::FREE_PLAY, 2),
            (c::CREDIT_MODE, 2),
            (c::METER_MODE, 2),
            (c::SERVICE_CREDITS, 3),
        ] {
            board.write_ram(address, &small(&mut rng, n));
        }
        // Mostly-sane task counters, sometimes near the 256 cap.
        for offset in [40u32, 42, 44, 50, 52, 54] {
            let value = if rng.chance(20) {
                250 + rng.below(10) as u16
            } else {
                rng.below(6) as u16
            };
            board.write_ram(task + offset, &value.to_be_bytes());
        }
        // New coins (0..12, including glitches >= 10) per slot.
        for slot in 0..2u32 {
            let last = rng.next() as u16;
            let new = last.wrapping_add(if rng.chance(50) {
                rng.below(12) as u16
            } else {
                0
            });
            board.write_ram(task + 46 + 2 * slot, &last.to_be_bytes());
            board.write_ram(credits::COIN_TOTALS + 2 * slot, &new.to_be_bytes());
        }
        // Inputs: Start presses (pressed bytes at +1 and +3).
        let p1 = if rng.chance(50) { 0x80 } else { 0 };
        let p2 = if rng.chance(30) { 0x80 } else { 0 };
        board.write_ram(global(36), &[0, p1, 0, p2]);
        let mut machine = machine_from(&board);
        let coins_before = machine.ram.w(c::COINS_TOTAL);
        let mut registers = Registers::default();
        registers.a[5] = task;
        registers.d[1] = 0xa123beef;
        registers.d[3] = rng.next() as u32;
        registers.d[4] = rng.next() as u32;
        registers.d[5] = rng.next() as u32;
        registers.d[7] = rng.next() as u32;
        machine.residue.d = registers.d;
        let outcome = call(&mut board, 0x14172, registers);
        credits::coin_task(&mut machine, &channels, task);
        assert_eq!(
            machine.residue.d[1], outcome.registers.d[1],
            "coin D1 case {case}"
        );
        assert_eq!(
            machine.residue.d[3], outcome.registers.d[3],
            "coin D3 case {case}"
        );
        // Arrangement's read_anywhere union: full D1, low D4/D5, high D7.
        // Keep the initial baseline used by the boot replay independently checked.
        for (register, mask) in [(1, u32::MAX), (4, 0xffff), (5, 0xffff), (7, 0xffff0000)] {
            assert_eq!(
                machine.residue.d[register] & mask,
                outcome.registers.d[register] & mask,
                "coin D{register} case {case}"
            );
        }
        assert_same(&format!("case {case}"), &machine, &board);
        started += usize::from(machine.ram.w(task + 60) != 0 || machine.ram.w(task + 62) != 0);
        coins += usize::from(machine.ram.w(c::COINS_TOTAL) != coins_before);
    }
    assert!(
        started > 100 && coins > 100,
        "coverage: {started} starts, {coins} coins"
    );
}

fn service_board<'a>(roms: &'a RomSet, rng: &mut Rng) -> (Board<'a>, Registers) {
    let mut board = Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_SYSTEM_COVERAGE").is_some();
    rng.fill(&mut board.ram);
    rng.fill(&mut board.eeprom);
    board.vdp = VdpPorts::with_mode(2, false);
    rng.fill(&mut board.vdp.name_table);
    rng.fill(&mut board.vdp.sprites);
    let registers = Registers {
        d: std::array::from_fn(|_| rng.next() as u32),
        a: std::array::from_fn(|_| rng.next() as u32),
        sr: 0x2700 | rng.below(32) as u16,
        ..Registers::default()
    };
    (board, registers)
}

fn assert_service_state(entry: u32, machine: &Machine, board: &Board) {
    assert_same(&format!("{entry:#x}"), machine, board);
    assert!(machine.vdp == board.vdp, "{entry:#x}: VDP port state");
    if let Some(path) = std::env::var_os("NCV2_SYSTEM_COVERAGE") {
        use std::fmt::Write as _;
        use std::io::Write as _;
        let mut seen = vec![false; 0x1a000];
        let mut lines = String::new();
        for &pc in &board.visited {
            if (pc as usize) < seen.len() && !std::mem::replace(&mut seen[pc as usize], true) {
                writeln!(lines, "{pc:x}").unwrap();
            }
        }
        std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
            .unwrap()
            .write_all(lines.as_bytes())
            .unwrap();
    }
}

#[test]
fn service_sound_channel_lookup_matches_original() {
    let Some(roms) = roms() else { return };
    let channels = sound::SoundChannels::extract(&roms).unwrap();
    let mut rng = Rng(0x14756);
    for bit_nine in [0, 0x200] {
        let (mut board, mut registers) = service_board(&roms, &mut rng);
        registers.d[0] = registers.d[0] & !0x200 | bit_nine;
        let machine = machine_from(&board);
        let word = sound::channel_state(&machine.ram, &channels, registers.d[0] as u16);
        let result = call(&mut board, 0x14756, registers).registers;
        assert_eq!(result.d[0], registers.d[0] & 0xffff_0000 | u32::from(word));
        assert_eq!(result.a, registers.a);
        assert_service_state(0x14756, &machine, &board);
    }
}

#[test]
fn service_sound_reset_and_command_match_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x19688);
    for (setting, start_with_flag) in [(0, false), (1, true)] {
        let (mut board, mut registers) = service_board(&roms, &mut rng);
        let setting = if setting == 0 {
            0
        } else {
            1 + rng.below(65535) as u16
        };
        board.write_ram(0x400630, &setting.to_be_bytes());
        let mut machine = machine_from(&board);
        let muted = sound::reset_service_sound(&mut machine.ram);
        let result = if setting == 0 {
            // Enter with a normal RTS frame and let one poll run while the
            // sub CPU is still busy, then provide the acknowledgement.
            registers.sp -= 4;
            board.write_ram(registers.sp, &ncv2_oracle::SENTINEL.to_be_bytes());
            let waiting = board.run_until(0x19688, registers, &[0x196c0]).unwrap();
            assert_eq!(waiting.stopped_at, Some(0x196c0));
            let polled = board
                .run_until(0x196c0, waiting.registers, &[0x196ba])
                .unwrap();
            assert_eq!(polled.stopped_at, Some(0x196ba));
            board.write_ram(ncv2_core::system::credits::SOUND_RESET, &[0, 0]);
            let result = board.run_until(0x196ba, polled.registers, &[]).unwrap();
            assert!(
                waiting.faults.is_empty() && polled.faults.is_empty() && result.faults.is_empty()
            );
            result.registers
        } else {
            use ncv2_core::system::credits::{SOUND_RESET, SOUND_RESET_REQUEST};
            board.acks.push((SOUND_RESET, SOUND_RESET_REQUEST));
            call(&mut board, 0x19688, registers).registers
        };
        assert_eq!(result.d[0], u32::from(muted));
        assert_service_state(0x19688, &machine, &board);

        // Check code bits as well as forcing bit 14 on.
        let flag = if start_with_flag { 0x4000 } else { 0 };
        registers.d[0] = (rng.next() as u32 & !0x4000) | flag;
        registers.sp = Registers::default().sp;
        let result = call(&mut board, 0x196cc, registers).registers;
        let command = sound::service_command(&mut machine.ram, registers.d[0] as u16);
        assert_eq!(
            result.d[0],
            registers.d[0] & 0xffff_0000 | u32::from(command)
        );
        assert_service_state(0x196cc, &machine, &board);
    }
}

#[test]
fn service_delay_and_statistics_resets_match_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x19906);
    for entry in [0x18e58, 0x198f0, 0x19906] {
        let (mut board, mut registers) = service_board(&roms, &mut rng);
        let mut machine = machine_from(&board);
        let duration = 1 + rng.below(10) as u16;
        registers.d[0] = registers.d[0] & 0xffff_0000 | u32::from(duration);
        let d0 = match entry {
            0x18e58 => {
                boot::service_delay(&mut machine.ram, duration);
                registers.d[0]
            }
            0x198f0 => {
                stats::reset_timers(&mut machine.ram);
                0
            }
            _ => {
                stats::reset_modes(&mut machine.ram);
                0
            }
        };
        let result = call(&mut board, entry, registers).registers;
        assert_eq!(result.d[0], d0);
        assert_eq!(result.d[1..], registers.d[1..]);
        assert_eq!(result.a, registers.a);
        assert_service_state(entry, &machine, &board);
    }
}

#[test]
fn service_video_table_fills_match_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x18e80);
    for entry in [0x18e80, 0x1941e] {
        let (mut board, registers) = service_board(&roms, &mut rng);
        // Seed stale name-table and sprite pointers.
        board.vdp.write(5, 0xc0);
        for value in [7, 0x8a, 0xa3, 127] {
            board.vdp.write(4, value);
        }
        let mut machine = machine_from(&board);
        let result = call(&mut board, entry, registers).registers;
        if entry == 0x18e80 {
            video::fill_service_name_table(&mut machine, registers.d[0] as u16);
            assert_eq!(result.d, registers.d);
            assert_eq!(result.a, registers.a);
        } else {
            video::reset_service_sprites(&mut machine);
        }
        assert_service_state(entry, &machine, &board);
    }
}

#[test]
fn service_text_streams_match_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x18f88);
    for entry in [0x18f88, 0x18f9a] {
        for terminates_in_high_byte in [false, true] {
            let (mut board, mut registers) = service_board(&roms, &mut rng);
            let mut text = vec![rng.below(25) as u8, rng.below(25) as u8];
            text.extend([rng.below(253) as u8, 0xfd, 0xfe, rng.below(253) as u8]);
            if !terminates_in_high_byte {
                text.push(rng.below(253) as u8);
            }
            text.extend([0xff, 0]);
            registers.a[0] = 0x402000;
            board.write_ram(registers.a[0], &text);
            let mut machine = machine_from(&board);
            if entry == 0x18f88 {
                video::draw_service_text_with_colour(&mut machine, &text, registers.d[0] as u16);
            } else {
                video::draw_service_text(&mut machine, &text);
            }
            let result = call(&mut board, entry, registers).registers;
            assert_eq!(result.d, registers.d);
            assert_eq!(result.a, registers.a);
            assert_ne!(result.sr & 4, 0, "string terminated with Z clear");
            assert_service_state(entry, &machine, &board);
        }
    }
}

#[test]
fn service_text_character_matches_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x18fd0);
    for character in [rng.below(253) as u8, 0xfd, 0xfe, 0xff] {
        let (mut board, mut registers) = service_board(&roms, &mut rng);
        // Exercise wrapping on the skip and newline controls.
        if character == 0xfd {
            registers.d[2] &= 0xffff_0000;
        }
        if character == 0xfe {
            registers.d[1] |= 0xffff;
        }
        registers.d[5] = registers.d[5] & !0xff | u32::from(character);
        registers.a[1] = 0x800000;
        let mut machine = machine_from(&board);
        let mut cursor = video::ServiceTextCursor {
            line_start: registers.d[0] as u16,
            line: registers.d[1] as u16,
            column: registers.d[2] as u16,
            row: registers.d[3] as u16,
        };
        let finished = video::write_service_character(
            &mut machine,
            &mut cursor,
            character,
            registers.d[6] as u8,
        );
        let result = call(&mut board, 0x18fd0, registers).registers;
        for (index, low) in [cursor.line_start, cursor.line, cursor.column, cursor.row]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                result.d[index],
                registers.d[index] & 0xffff_0000 | u32::from(low)
            );
        }
        assert_eq!(result.sr & 4 != 0, finished);
        assert_service_state(0x18fd0, &machine, &board);
    }
}

#[test]
fn service_eeprom_fill_and_erase_match_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x198dc);
    for entry in [0x198d4, 0x198dc] {
        for already_matching in [false, true] {
            let (mut board, registers) = service_board(&roms, &mut rng);
            let word = if entry == 0x198d4 {
                u16::MAX
            } else {
                registers.d[0] as u16
            };
            if already_matching {
                for bytes in board.eeprom[..0x400].chunks_exact_mut(2) {
                    bytes.copy_from_slice(&word.to_be_bytes());
                }
            }
            let mut machine = machine_from(&board);
            if entry == 0x198d4 {
                eeprom::erase_settings_region(&mut machine);
            } else {
                eeprom::fill_settings_region(&mut machine, word);
            }
            let result = call(&mut board, entry, registers).registers;
            assert_eq!(result.d[0], registers.d[0] & 0xffff_0000 | u32::from(word));
            assert_service_state(entry, &machine, &board);
        }
    }
}

#[test]
fn service_coin_bonus_lookup_matches_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x198be);
    for selector in [rng.below(4) as u16, 0x4000 | rng.below(0x4000) as u16] {
        let (mut board, registers) = service_board(&roms, &mut rng);
        board.write_ram(0x400628, &selector.to_be_bytes());
        let mut machine = machine_from(&board);
        let displacement = boot::decode_bonus_counts(&mut machine.ram, &roms);
        let result = call(&mut board, 0x198be, registers).registers;
        assert_eq!(
            result.d[0],
            registers.d[0] & 0xffff_0000 | u32::from(displacement)
        );
        assert_service_state(0x198be, &machine, &board);
    }
}

#[test]
fn service_boot_continuation_matches_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x17a30);
    let mut factory = Board::new(&roms.maincpu);
    call(&mut factory, 0x18cb0, Registers::default());
    call(&mut factory, 0x19730, Registers::default());
    for (status, pressed, bad_checksum, invalid_option) in [
        (0, false, false, false),
        (8, false, true, false),
        (8, true, false, true),
    ] {
        let (mut board, mut registers) = service_board(&roms, &mut rng);
        board.eeprom[..150].copy_from_slice(&factory.eeprom[..150]);
        board.ram[3] = board.ram[3] & !8 | status;
        board.ram[4] = board.ram[4] & !0x80 | if pressed { 0x80 } else { 0 };
        let continuation = 0x200a + 2 * rng.below(16) as u32;
        board.write_ram(0x400610, &(continuation - 0x100).to_be_bytes());
        board.eeprom[16..20].copy_from_slice(&continuation.to_be_bytes());
        board.eeprom[24..28].copy_from_slice(&[0, 54, 0, 26]);
        if bad_checksum {
            board.eeprom[25] = 0;
            board.eeprom[27] = 80;
        }
        if invalid_option {
            board.eeprom[25] = 80;
            board.eeprom[27] = 0;
            board.eeprom[0x1d] = 0xff;
            board.eeprom[0x4d] = 0xff;
        }
        let sum = board.eeprom[..148]
            .chunks_exact(2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
            .fold(0, u16::wrapping_add);
        let sum = if bad_checksum { sum ^ 1 } else { sum };
        board.eeprom[148..150].copy_from_slice(&sum.to_be_bytes());
        let mut machine = machine_from(&board);
        let mut checkpoints = Vec::new();
        let target = boot::finish_service_boot(&mut machine, &roms, |machine| {
            assert_eq!(machine.ram.w(frame::HANDSHAKE), 0xffff);
            checkpoints.push(machine.clone());
            machine.ram.set_w(frame::HANDSHAKE, 0);
            if checkpoints.len() > 1 {
                machine.ram.set_b(frame::SUB_INPUTS, 0);
            }
        });

        let mut pc = 0x17a30;
        let mut exchanges = 0;
        let result = loop {
            let waiting = board
                .run_until(pc, registers, &[0x17b10, continuation])
                .unwrap();
            assert!(waiting.faults.is_empty(), "{:?}", waiting.faults);
            if waiting.stopped_at == Some(continuation) {
                break waiting;
            }
            assert_eq!(waiting.stopped_at, Some(0x17b10));
            let busy = board
                .run_until(0x17b10, waiting.registers, &[0x17b16])
                .unwrap();
            assert_eq!(busy.stopped_at, Some(0x17b16));
            assert!(busy.faults.is_empty(), "{:?}", busy.faults);
            let polled = board
                .run_until(0x17b16, busy.registers, &[0x17b10])
                .unwrap();
            assert_eq!(polled.stopped_at, Some(0x17b10));
            assert!(polled.faults.is_empty(), "{:?}", polled.faults);
            assert_eq!(board.ram_u16(frame::HANDSHAKE), 0xffff);
            let checkpoint = &checkpoints[exchanges];
            assert_same(
                "before service bootstrap acknowledgement",
                checkpoint,
                &board,
            );
            assert!(
                checkpoint.vdp == board.vdp,
                "VDP at service handshake {exchanges}"
            );
            board.write_ram(frame::HANDSHAKE, &[0, 0]);
            if exchanges > 0 {
                board.write_ram(frame::SUB_INPUTS, &[0]);
            }
            exchanges += 1;
            let acknowledged = board
                .run_until(0x17b10, polled.registers, &[0x17b18])
                .unwrap();
            assert_eq!(acknowledged.stopped_at, Some(0x17b18));
            assert!(acknowledged.faults.is_empty(), "{:?}", acknowledged.faults);
            registers = acknowledged.registers;
            pc = 0x17b18;
        };
        assert_eq!(checkpoints.len(), exchanges);
        assert_eq!(result.stopped_at, Some(target));
        assert_eq!(result.registers.a[0], target);
        assert_eq!(result.registers.sr, 0x2700);
        assert_service_state(0x17a30, &machine, &board);
    }
}

/// All five entries: nonzero RAM, factor boundaries, initialized/uninitialized
/// tasks, both retirement branches, and allocation success/exhaustion.
#[test]
fn palette_fades_match_original() {
    use ncv2_core::system::{Residue, palette_fade as fade};
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x3624_3726);
    let mut covered = std::collections::BTreeSet::new();
    for entry in [0x3590, 0x3624, 0x3652, 0x36dc, 0x3726] {
        for case in 0..96 {
            let mut board = Board::new(&roms.maincpu);
            rng.fill(&mut board.ram);
            board.trace_pcs = true;
            let mut m = machine_from(&board);
            tasks::init(&mut m.ram);
            let parent = m.ram.l(vars::ROOT);
            let task = tasks::spawn(&mut m.ram, parent, 2).unwrap();
            // A successor makes kill's unconditional backlink write valid RAM.
            tasks::spawn(&mut m.ram, task, 1).unwrap();
            m.ram.set_w(task + fields::CHILDREN, 0);
            let source = rng.below(4096) as u16;
            let destination = rng.next() as u16;
            let delta = [0, 1, 255, 256, 768, 0x4000, 0xffff, 0x8000][case % 8];
            let value = [0, 1, 255, 0x3fff, 0x4000, 0x4001, 0x7fff, 0xffff][case / 8 % 8];
            for (offset, value) in [
                (54, (case % 2) as u16),
                (56, source),
                (58, destination),
                (60, delta),
                (62, value),
            ] {
                m.ram.set_w(task + offset, value);
            }
            if case % 3 == 0 && [0x3624, 0x3652].contains(&entry) {
                m.ram.set_w(vars::LIVE, 127);
            }
            let mut registers = Registers::default();
            for value in &mut registers.d {
                *value = rng.next() as u32;
            }
            for value in &mut registers.a[..7] {
                *value = rng.next() as u32;
            }
            registers.a[5] = task;
            registers.a[6] = 0x400800;
            registers.d[0] = (registers.d[0] & 0xffff0000) | u32::from(source);
            registers.d[1] = (registers.d[1] & 0xffff0000) | u32::from(destination);
            registers.d[2] = (registers.d[2] & 0xffff0000) | u32::from(delta);
            m.residue = Residue {
                d: registers.d,
                a: registers.a[..7].try_into().unwrap(),
            };
            board.ram.copy_from_slice(m.ram.image());
            match entry {
                0x3590 => fade::scale(&mut m, &roms.maincpu, source, destination, delta),
                0x3624 => {
                    fade::spawn_out(&mut m, task, source, destination, delta);
                }
                0x3652 => {
                    fade::spawn_in(&mut m, task, source, destination, delta);
                }
                0x36dc => fade::fade_out(&mut m, &roms.maincpu, task),
                0x3726 => fade::fade_in(&mut m, &roms.maincpu, task),
                _ => unreachable!(),
            }
            let out = call(&mut board, entry, registers);
            covered.extend(board.visited.drain(..));
            assert_same(&format!("{entry:x} case {case}"), &m, &board);
            // Union of Arrangement's read_anywhere masks (including D7's upper word).
            let mask = Residue {
                d: [0, u32::MAX, 0, 0, u32::MAX, u32::MAX, 0, 0xffff0000],
                a: [0; 7],
            };
            let expected = Residue {
                d: out.registers.d,
                a: out.registers.a[..7].try_into().unwrap(),
            };
            assert!(
                m.residue.differing(&expected, &mask).is_empty(),
                "{entry:x} case {case}: residue"
            );
        }
    }
    if let Some(path) = std::env::var_os("NCV2_FADE_COVERAGE") {
        std::fs::write(
            path,
            covered
                .iter()
                .map(|pc| format!("{pc:x}\n"))
                .collect::<String>(),
        )
        .unwrap();
    }
}
