# ncv2-osd

Platform independent pixel pause menu, notifications and side HUD. Direct
production dependencies: `ncv2-graphics`, `ncv2-rom`, `ncv2-input`; unsafe Rust
is forbidden. This crate does not read files or operate devices.

```rust,no_run
use ncv2_osd::{DipOptions, MenuInputs, OsdAction, OsdMenu, RomFont, Surface};
use ncv2_rom::RomSet;

fn pause_frame(roms: &RomSet, eeprom: &mut [u8; 0x800], pixels: &mut [u32]) {
    let font = RomFont::new(roms); // cache across frames
    let mut menu = OsdMenu::default(); // likewise retain menu state
    menu.set_dips(DipOptions::pacman_arrangement(roms).unwrap(), eeprom);
    menu.set_track_count(677); // host supplies its supported sound-ID range
    menu.open(MenuInputs::default()); // pass actual held state to suppress opener
    for action in menu.update(MenuInputs::default(), std::time::Duration::from_millis(16)) {
        match action {
            OsdAction::EepromChanged(change) => change.apply(eeprom).unwrap(),
            _ => { /* host handles rendering/audio settings, restart, quit, tracks */ }
        }
    }
    menu.render(&mut Surface::new(pixels, 320, 240), &font);
}
```

Use `RomFont::fallback()` only before ROM loading. Its original 475-byte 5×7
ASCII bitmap uses uppercase letterforms. Native service ASCII tiles are 4bpp,
clockwise rotated into screen orientation; pen 1 supplies the glyph and the
native `>` tile supplies the cursor. The optional black shadow is drawn at
(+1,+1). No extracted ROM or external font assets are stored here.

Settings are validated choice indices; `Setting::label` exposes their labels.
Aspect: 0 PIXEL 7:9, 1 ARCADE 3:4; Scaling: 0 INTEGER, 1 SMOOTH;
Rotation: 0/1/2/3 = 0/90/180/270 degrees; RunAhead: 0 ARCADE, 1 FAST -1F;
Pitch: 0 ARCADE, 1 GBA +1 ST. VSync, SidePanels and Mute: 0 OFF, 1 ON.
Volume is a percentage (0–100, menu steps of 5). CRT is a boolean capability
that the host can omit with `set_crt_available(false)`. PRACTICE opens stage
selection directly. New toasts replace the current message immediately.

Pass held `CabinetInputs` directly to `update`, or maintain `MenuInputs` with
`set_key` for Arrow keys, Enter/Space and Escape/Backspace. Direction repeat
starts at 350ms, then advances once per 80ms; stalls produce at most one step.
Confirm and Back only react to new presses. Combine host sources before feeding
the OSD. The caller supplies elapsed durations, independently of emulated frames.

`EepromChanged` describes a logical big-endian settings-word write. `apply`
updates its two bytes and the wrapping checksum at 0x94–0x95. Free play is
0x2a, Arrangement difficulty 0x4c, lives 0x4e, bonus 0x50. Labels and choice
order come from program ROM service descriptors. Apply to the host image,
persist using host code and restart the board to load the new settings into
runtime RAM. An unloaded menu displays `ROM REQUIRED` in ARCADE DIPS.

`ToastQueue` displays the latest notification at the top right,
fading over the last 250ms. Its clock advances only through `update`.
`SidePanels` takes explicit left/right margin rectangles in final display
pixels and a `HudSnapshot`; set `tate` for portrait cabinets. Size the margins
for 8px text. Narrow panels truncate text to their bounds. Rankings use strictly
higher scores; `next_extra_life` is an absolute score threshold. No game RAM
knowledge is required.

Run `cargo test -p ncv2-osd`. With `NCV2_ROM_PATH`, this also checks the native
font and cycles every supported DIP through the actual ROM option tables.
