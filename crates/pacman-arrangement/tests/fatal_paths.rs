//! Compare fatal boundaries before the original's unbalanced RTS or parked loop.
use ncv2_core::system::{Halt, Machine, tasks};
use ncv2_oracle::{Board, Registers};
use ncv2_testkit::{differences, roms};
use pacman_arrangement::{player_effects, program::Program, round_setup};

#[test]
fn effect_overflow_stops_at_unbalanced_return() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    for entry in [0x95f10, 0x936f0] {
        let mut m = Machine::default();
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        while tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).is_some() {}
        m.ram.set_l(t + 28, 0x90b4e);
        m.ram.set_l(0x406e6c, t);
        m.ram.set_w(t + 90, 60);
        let mut b = Board::new(&roms.maincpu);
        b.ram.copy_from_slice(m.ram.image());
        b.vdp = m.vdp.clone();
        let mut r = Registers::default();
        r.a[5] = t;
        r.a[6] = 0x400800;
        r.a[2] = 0x407012;
        r.d[0] = if entry == 0x95f10 { 100 } else { 1 };
        r.sp = 0x40ff00;
        let result = b.run_until(entry, r, &[0x8426a]).unwrap();
        assert_eq!(result.stopped_at, Some(0x8426a));
        assert!(result.faults.is_empty());
        if entry == 0x95f10 {
            player_effects::trail(&mut m, &p, t, 100);
        } else {
            assert!(!player_effects::tile_effect(&mut m, &p, t, 1, 0, 0x407012));
        }
        assert_eq!(m.halt, Some(Halt::CpuFault { address: 0x8426a }));
        let diffs = differences(&m, &b, 16);
        assert!(diffs.is_empty(), "entry {entry:x}: {diffs:?}");
        // The RTS will consume the saved D1 (trail) or D0 (tile), rather
        // than the routine's return address. No duration/count stores follow.
        assert_eq!(
            u32::from(b.ram_u16(result.registers.sp)) << 16
                | u32::from(b.ram_u16(result.registers.sp + 2)),
            if entry == 0x95f10 { r.d[1] } else { r.d[0] }
        );
    }
}

#[test]
fn object_overflow_parks_before_map_and_count_stores() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut m = Machine::default();
    for i in 0..1152 {
        m.ram.set_b(0x4074d2 + i, if i < 251 { 0 } else { 255 });
    }
    // Distinguish omitted final stores from writes of zero.
    for at in [0x407a48, 0x407a4a, 0x406fe4, 0x406fe6] {
        m.ram.set_w(at, 0x5555);
    }
    let mut b = Board::new(&roms.maincpu);
    b.ram.copy_from_slice(m.ram.image());
    let mut r = Registers::default();
    r.a[6] = 0x400800;
    r.sp = 0x40ff00;
    let result = b.run_until(0x9e8c6, r, &[0x9e990]).unwrap();
    assert_eq!(result.stopped_at, Some(0x9e990));
    assert!(result.faults.is_empty());
    round_setup::objects(&mut m, &p);
    assert_eq!(m.halt, Some(Halt::DiagnosticLoop { address: 0x9e990 }));
    let diffs = differences(&m, &b, 16);
    assert!(diffs.is_empty(), "{diffs:?}");
}

#[test]
fn halted_frames_keep_uploading_without_scheduling() {
    use ncv2_core::system::{Tasks, frame, video};
    struct NoTasks;
    impl Tasks for NoTasks {
        fn run(&mut self, _: &mut Machine, _: u32, _: u32) {
            panic!("scheduled a halted CPU");
        }
        fn hook(&mut self, _: &mut Machine, _: u32) {}
    }
    let mut m = Machine {
        halt: Some(Halt::DiagnosticLoop { address: 0x9e990 }),
        ..Machine::default()
    };
    m.ram.set_w(frame::IRQ_ENABLED, 1);
    // A changed shadow must reach the display on successive halted frames.
    for value in [0x1200, 0x3400] {
        m.ram.set_w(video::SHADOW, value);
        let before = m.vdp.clone();
        frame::run(
            &mut m,
            &mut NoTasks,
            &mut ncv2_testkit::ScriptedSub::default(),
        )
        .unwrap();
        assert_ne!(m.vdp, before);
    }
}
