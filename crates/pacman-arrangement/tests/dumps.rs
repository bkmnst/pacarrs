//! Set NCV2_DUMPS to replay saved play failures against the original.
#[path = "../examples/support/dump.rs"]
mod dump;
use ncv2_core::system::PartialTasks;

#[test]
fn replay_play_dumps() {
    let Some(directory) = std::env::var_os("NCV2_DUMPS") else {
        return;
    };
    let roms = ncv2_testkit::roms().expect("NCV2_DUMPS requires ROMs");
    let mut paths: Vec<_> = std::fs::read_dir(directory)
        .unwrap()
        .map(|p| p.unwrap().path())
        .filter(|p| p.extension().is_some_and(|s| s == "ncv2dump"))
        .collect();
    paths.sort();
    for path in paths {
        replay(&path, &roms);
    }
}

fn replay(path: &std::path::Path, roms: &ncv2_rom::RomSet) {
    let dump = dump::Dump::read(path).unwrap();
    let mut game = pacman_arrangement::Game::new(roms).unwrap();
    let mut oracle = ncv2_testkit::OracleTasks::new(roms);
    let expected = oracle.simulate(&dump.machine, dump.handler, dump.registers);
    let mut native = dump.machine.clone();
    assert!(if dump.hook {
        game.try_hook(&mut native, dump.handler)
    } else {
        game.try_run(&mut native, dump.handler, dump.task)
    });
    let mut reference = dump.machine;
    reference.ram.image_mut().copy_from_slice(&expected.ram);
    reference.vdp = expected.vdp;
    reference.eeprom.copy_from_slice(&expected.eeprom);
    if let Some(bank) = expected.gfx_bank {
        reference.gfx_bank = bank;
    }
    let diffs = ncv2_testkit::machine_differences(&native, &reference, 32);
    assert!(
        diffs.is_empty(),
        "{} frame {}: {diffs:?}",
        path.display(),
        dump.frame
    );
    if !dump.hook {
        let wrong = native.residue.differing(
            &ncv2_testkit::residue_of(&expected.registers),
            &game.read_anywhere(),
        );
        assert!(wrong.is_empty(), "{} residue: {wrong:x?}", path.display());
    }
}

#[test]
fn complete_dump_roundtrip() {
    let Some(roms) = ncv2_testkit::roms() else {
        return;
    };
    let mut rng = ncv2_testkit::Rng(0xdeadbeef);
    let mut machine = ncv2_testkit::random_machine(&mut rng, 255);
    machine.residue.d = std::array::from_fn(|_| rng.bits() as u32);
    machine.residue.a = std::array::from_fn(|_| rng.bits() as u32);
    // Leave non-default cursors, including a partial palette triple.
    for (port, value) in [(5, 0xc5), (4, 27), (3, 11), (5, 0xc6), (4, 19), (1, 88)] {
        machine.vdp.write(port, value);
    }
    let mut oracle = ncv2_testkit::OracleTasks::new(&roms);
    oracle.registers.d = machine.residue.d;
    oracle.registers.a = machine.residue.a;
    let registers = oracle.handler_registers(&machine, 0x3dfda, 0x401c80);
    let saved = dump::Dump {
        machine,
        registers,
        handler: 0x3dfda,
        task: 0x401c80,
        frame: 123,
        hook: false,
    };
    let path = std::env::temp_dir().join(format!("ncv2-roundtrip-{}.ncv2dump", std::process::id()));
    saved.write(&path).unwrap();
    let loaded = dump::Dump::read(&path).unwrap();
    assert_eq!(loaded.machine.vdp, saved.machine.vdp);
    assert_eq!(loaded.machine.ram.image(), saved.machine.ram.image());
    assert_eq!(loaded.machine.eeprom, saved.machine.eeprom);
    assert_eq!(loaded.machine.gfx_bank, saved.machine.gfx_bank);
    assert_eq!(loaded.machine.residue, saved.machine.residue);
    assert_eq!(loaded.registers, saved.registers);
    assert_eq!(
        (loaded.frame, loaded.task, loaded.handler, loaded.hook),
        (123, 0x401c80, 0x3dfda, false)
    );
    replay(&path, &roms);
    std::fs::remove_file(path).unwrap();
}
