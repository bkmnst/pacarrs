//! Run Arrangement with the 68000 test oracle for unfinished or divergent handlers.

#[path = "support/dump.rs"]
mod dump;
#[path = "../src/frontend/mod.rs"]
mod frontend;

use std::collections::HashSet;
use std::process::ExitCode;

use ncv2_core::system::{Machine, PartialTasks, Tasks};
use ncv2_testkit::{Hybrid, residue_of};
use pacman_arrangement::Game;

struct RecoveringHybrid<'r> {
    hybrid: Hybrid<'r, Game>,
    reported: HashSet<u32>,
    recoveries: u64,
    dumps: std::path::PathBuf,
}

fn mismatch(message: &str) -> bool {
    (message.starts_with("native handler 0x") || message.starts_with("native hook 0x"))
        && (message.contains("differs from the original:")
            || message.contains("reads inherited registers")
            || message.contains("outgoing residue differs:"))
}

impl RecoveringHybrid<'_> {
    fn save_dump(
        &self,
        machine: &Machine,
        registers: ncv2_oracle::Registers,
        handler: u32,
        task: u32,
        hook: bool,
    ) {
        let frame = frontend::FRAME.load(std::sync::atomic::Ordering::Relaxed);
        let snapshot = dump::Dump {
            machine: machine.clone(),
            registers,
            handler,
            task,
            frame,
            hook,
        };
        let result = (|| -> anyhow::Result<_> {
            std::fs::create_dir_all(&self.dumps)?;
            let path = self.dumps.join(format!(
                "{}-{frame}-{handler:x}-{}.ncv2dump",
                std::process::id(),
                self.recoveries
            ));
            snapshot.write(&path)?;
            // Read back once to validate the saved artifact before reporting it.
            dump::Dump::read(&path)?;
            Ok(path)
        })();
        match result {
            Ok(path) => eprintln!("mismatch dump: {}", path.display()),
            Err(error) => eprintln!("cannot write mismatch dump: {error:#}"),
        }
    }

    fn report(&mut self, address: u32, message: &str) {
        self.recoveries += 1;
        if self.reported.insert(address) {
            eprintln!("hybrid mismatch; retrying this call on the oracle\n{message}");
        }
    }
}

impl Tasks for RecoveringHybrid<'_> {
    fn run(&mut self, machine: &mut Machine, handler: u32, task: u32) {
        let before = machine.clone();
        let incoming = self.hybrid.oracle.registers;
        // The instructions exits (0x3e396, 0x3e960) and the end-of-game wait (0x8546c,
        // also entered directly from 0x8543e's last countdown frame) wait for
        // the live H8 sound reset. Check the 68000 work with the oracle's
        // immediate-acknowledgement model first, then rerun with live sound.
        let resets_sound = before.sound.is_some()
            && match handler {
                0x3e396 | 0x3e960 => before.ram.w(task + 54) == 5,
                0x8543e => before.ram.w(task + 40) == 1,
                0x8546c => before.ram.w(task + 16) == before.ram.w(task + 120),
                _ => false,
            };
        if resets_sound {
            machine.sound = None;
        }
        if let Err(message) = frontend::catch_reported(mismatch, || {
            self.hybrid.run(machine, handler, task);
        }) {
            self.hybrid.oracle.registers = incoming;
            let registers = self.hybrid.oracle.handler_registers(&before, handler, task);
            self.save_dump(&before, registers, handler, task, false);
            self.report(handler, &message);
            *machine = before;
            self.hybrid.oracle.run(machine, handler, task);
            machine.residue = residue_of(&self.hybrid.oracle.registers);
            self.hybrid.previous = Some((handler, false));
        } else if resets_sound {
            *machine = before;
            assert!(self.hybrid.native.try_run(machine, handler, task));
        }
    }

    fn hook(&mut self, machine: &mut Machine, hook: u32) {
        let before = machine.clone();
        let incoming = self.hybrid.oracle.registers;
        if let Err(message) = frontend::catch_reported(mismatch, || {
            self.hybrid.hook(machine, hook);
        }) {
            self.hybrid.oracle.registers = incoming;
            let mut registers = incoming;
            registers.a[0] = hook;
            registers.sp = ncv2_oracle::DEFAULT_SP;
            registers.sr = 0x2100;
            self.save_dump(&before, registers, hook, 0, true);
            self.report(hook, &message);
            *machine = before;
            self.hybrid.oracle.hook(machine, hook);
        }
    }
}

fn main() -> ExitCode {
    frontend::main("Pac-Man Arrangement (hybrid)", mismatch, |session, roms| {
        let mut tasks = RecoveringHybrid {
            hybrid: Hybrid::new(Game::new(roms)?, roms),
            reported: HashSet::new(),
            recoveries: 0,
            dumps: session.dumps(),
        };
        let result = session.run(&mut tasks, roms);
        println!("hybrid recovered {} mismatched calls", tasks.recoveries);
        let oracle = &tasks.hybrid.oracle.calls;
        println!(
            "native share of handler calls {:.1}%; {} handlers ran on the oracle:",
            100.0 * tasks.hybrid.native_share(),
            oracle.len()
        );
        let mut untranslated: Vec<_> = oracle.iter().collect();
        untranslated.sort_by(|a, b| b.1.cmp(a.1));
        for (handler, calls) in untranslated {
            println!("  {handler:#07x} {calls}");
        }
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ncv2_core::system::tasks;

    #[test]
    fn instructions_exit_keeps_the_live_sound_reset() {
        let Some(roms) = ncv2_testkit::roms() else {
            return;
        };
        let mut machine = pacman_arrangement::boot::boot_with_sound(&roms, None).unwrap();
        tasks::init(&mut machine.ram);
        tasks::spawn(&mut machine.ram, tasks::BLOCKS, 1).unwrap();
        let scene = tasks::spawn(&mut machine.ram, tasks::BLOCKS, 2).unwrap();
        let child = tasks::spawn(&mut machine.ram, scene, 3).unwrap();
        machine.ram.set_w(scene + 54, 5);
        for address in 0x409500..0x40e000 {
            machine
                .ram
                .set_b(address, (address as u8).wrapping_mul(37) | 1);
        }
        let mut tasks = RecoveringHybrid {
            hybrid: Hybrid::new(Game::new(&roms).unwrap(), &roms),
            reported: HashSet::new(),
            recoveries: 0,
            dumps: std::env::temp_dir().join("ncv2-hybrid-test-dumps"),
        };
        machine.residue = residue_of(&tasks.hybrid.oracle.registers);
        tasks.run(&mut machine, 0x3e396, scene);
        assert_eq!(tasks.recoveries, 0);
        assert_eq!(machine.ram.w(0x40950a), 0);
        assert_eq!(machine.ram.w(scene + tasks::fields::KIND), 0);
        assert_eq!(machine.ram.w(child + tasks::fields::KIND), 0);
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    #[test]
    fn residue_failure_recovers_and_saves_incoming_state() {
        let Some(roms) = ncv2_testkit::roms() else {
            return;
        };
        let directory = std::env::temp_dir().join(format!("ncv2-recovery-{}", std::process::id()));
        let mut tasks = RecoveringHybrid {
            hybrid: Hybrid::new(Game::new(&roms).unwrap(), &roms),
            reported: HashSet::new(),
            recoveries: 0,
            dumps: directory.clone(),
        };
        let mut machine = Machine::default();
        machine.residue = residue_of(&tasks.hybrid.oracle.registers);
        machine.residue.d[5] ^= 0x100; // Force an outgoing-only mismatch in a preserving handler.
        let before = machine.clone();
        let registers = tasks
            .hybrid
            .oracle
            .handler_registers(&before, 0x3dfda, 0x401c80);
        tasks.run(&mut machine, 0x3dfda, 0x401c80);
        assert_eq!(tasks.recoveries, 1);
        assert_eq!(machine.residue, residue_of(&tasks.hybrid.oracle.registers));
        let files: Vec<_> = std::fs::read_dir(&directory).unwrap().collect();
        assert_eq!(files.len(), 1);
        let saved = dump::Dump::read(&files[0].as_ref().unwrap().path()).unwrap();
        assert_eq!(saved.registers, registers);
        assert_eq!(saved.machine.ram.image(), before.ram.image());
        assert_eq!(saved.machine.vdp, before.vdp);
        assert_eq!(saved.machine.residue, before.residue);
        assert_eq!(saved.machine.eeprom, before.eeprom);
        std::fs::remove_dir_all(directory).unwrap();
    }
}
