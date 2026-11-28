//! Cold-boot replays of the same input files consumed by the shipped binary.
#[path = "../src/frontend/input.rs"]
mod host_input;

use ncv2_core::system::{Complete, credits, frame};
use pacman_arrangement::{Game, boot, root};

#[test]
#[ignore = "7200-frame native cold-boot replays; requires local ROMs"]
fn native_input_scripts_reach_game_over() {
    let Some(roms) = ncv2_testkit::roms() else {
        return;
    };
    for (players, script) in [
        (1, include_str!("inputs/native-1p.txt")),
        (2, include_str!("inputs/native-2p.txt")),
    ] {
        let rows: std::collections::BTreeMap<u32, host_input::Controls> = script
            .lines()
            .filter_map(|line| {
                let line = line.split('#').next().unwrap().trim();
                if line.is_empty() {
                    return None;
                }
                let columns: Vec<_> = line.split_whitespace().collect();
                Some((
                    columns[0].parse().unwrap(),
                    host_input::Controls {
                        held: [
                            u8::from_str_radix(columns[1], 16).unwrap(),
                            u8::from_str_radix(columns[2], 16).unwrap(),
                        ],
                        coins: u8::from_str_radix(columns[3], 16).unwrap(),
                        service: false,
                    },
                ))
            })
            .collect();
        let mut machine = boot::boot_with_sound(&roms, None).unwrap();
        let mut game = Complete(Game::new(&roms).unwrap());
        let mut mailbox = host_input::InputMailbox::default();
        let mut began = None;
        let mut ended = None;
        let mut started = [false; 2];
        let mut resumed = None;
        let mut attract = None;
        for at in 1..=7200 {
            if let Some(controls) = rows.get(&at) {
                mailbox.controls = *controls;
            }
            frame::run(&mut machine, &mut game, &mut mailbox).unwrap();
            assert!(
                machine.halt.is_none(),
                "{players}p frame {at}: {:?}",
                machine.halt
            );
            for (player, seen) in started.iter_mut().enumerate() {
                *seen |= machine.ram.w(credits::vars::STARTED + player as u32 * 2) != 0;
            }
            if boot::resume_attract(&mut machine, &roms).unwrap() {
                resumed.get_or_insert(at);
            }
            let phase = machine.ram.w(root::vars::PHASE);
            // Startup/title phases are signed (-3..7); require the display
            // to be enabled and no player active after the previous game ends.
            if resumed.is_some()
                && (phase as i16) < 8
                && machine.ram.w(ncv2_core::system::global(44)) != 0
                && machine.ram.w(root::vars::PLAYING) == 0
            {
                attract.get_or_insert(at);
            }

            if machine.ram.w(root::vars::PLAYING) != 0 {
                began.get_or_insert(at);
            }
            if phase == 396 {
                ended.get_or_insert(at);
            }
        }
        eprintln!("{players}p: relaunched={resumed:?}, attract={attract:?}");
        assert!(
            attract > ended && ended.is_some(),
            "{players}p did not return to attract"
        );
        eprintln!(
            "{players}p: started={started:?}, play={began:?}, exit={ended:?}, final phase={}",
            machine.ram.w(root::vars::PHASE)
        );
        assert!(began.is_some(), "{players}p never entered play");
        assert!(
            ended > began,
            "{players}p never reached game over after play"
        );
        assert!(
            started[..players].iter().all(|x| *x),
            "{players}p start not accepted"
        );
    }
}
