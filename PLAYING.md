# Playing Pac-Man Arrangement

Build the SDL3 release with:

```sh
cargo build --release -p pacman-arrangement --no-default-features --features sdl3
```

Launch `target/release/pacman-arrangement` (Windows: `.exe`). On first launch,
drop your own `ncv2.zip` onto the setup window. Invalid sets show a reason and
can be replaced by another drop. A valid set starts the game immediately and
its location is remembered in `settings.toml`. Keep the archive at that location.
Q or Esc closes the setup window.

If a live session fails, an error dialog shows the report paths. Send
`crash.log`, `crash.inputs` and `crash.inputs.eeprom` from the settings directory
with your bug report. Each crash replaces the previous report. Do not send ROMs.
The log includes a replay command and frame count; copy the EEPROM before
replaying, since runs can update it.

```sh
pacman-arrangement --headless N --inputs crash.inputs --eeprom crash.inputs.eeprom
```

Windows releases launch without a console. For command-line diagnostics, use
explicit output redirection and wait for completion; debug builds retain the
console. See [frontend documentation](docs/frontend.md) for details, settings
and platform notes.
