#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod frontend;

use std::process::ExitCode;

use ncv2_core::system::Complete;
use pacman_arrangement::Game;

fn main() -> ExitCode {
    frontend::main(
        "Pac-Man Arrangement",
        frontend::missing_handler,
        |session, roms| session.run_native(&mut Complete(Game::new(roms)?), roms),
    )
}
