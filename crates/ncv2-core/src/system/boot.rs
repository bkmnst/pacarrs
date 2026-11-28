//! Main-CPU power-on state at the first VBlank wait (`0x24fc`).
//!
//! The reset vector at `0x000004` enters `0x2000`. The service bootstrap
//! (`0x17894`) validates the settings and restores bookkeeping before
//! jumping to the normal board initialization at `0x200a`.

use ncv2_rom::RomSet;

use super::{Machine, credits, eeprom, frame, global, handlers, stats, tasks, video};
use crate::program::{DataError, check_routine};
use crate::ram::Ram;

const RESET_CONTINUATION: u32 = 0x200a;
/// Address of the continuation used by the service bootstrap.
const CONTINUATION: u32 = SETTINGS + 16;
/// Coin bonus option selector and its decoded pair of counts.
const BONUS_OPTION: u32 = SETTINGS + 40;
const BONUS_COUNTS: u32 = SETTINGS + 150;
/// Settings checksum stored after the settings words.
const SETTINGS_SUM: u32 = SETTINGS + 148;
/// Service setup option tables have been initialized.
const SETTINGS_READY: u32 = 0x40_07ae;
const SETTINGS: u32 = 0x40_0600;
const SETTINGS_ID: u32 = 0x14ec0;
const SETTINGS_WORDS: usize = 74;
const COIN_OPTIONS: u32 = 0x16480;
const GAME_OPTION_LIMITS: u32 = 0x1606a;
const SCORE_SAVE: usize = 0x200;
const SCORE_BYTES: usize = 216;

struct ResetRom<'a>(&'a [u8]);

impl ResetRom<'_> {
    fn bytes(&self, address: u32, len: usize) -> &[u8] {
        &self.0[address as usize..address as usize + len]
    }

    fn b(&self, address: u32) -> u8 {
        self.0[address as usize]
    }

    fn w(&self, address: u32) -> u16 {
        u16::from_be_bytes(self.bytes(address, 2).try_into().unwrap())
    }

    fn l(&self, address: u32) -> u32 {
        u32::from_be_bytes(self.bytes(address, 4).try_into().unwrap())
    }
}

/// Routines `0x2000`, `0x17894`, `0x200a`: power on the board in normal
/// mode. Supply the logical AT28C16 array (one byte per even bus address)
/// or use an erased chip. The idle sub CPU acknowledges reset requests and
/// starts with zero coin totals and input. Power-on diagnostics and delays
/// have no elapsed emulated time in this entry point.
pub fn power_on(roms: &RomSet, saved_eeprom: Option<&[u8; 0x800]>) -> Result<Machine, DataError> {
    power_on_inner(roms, saved_eeprom, false)
}

/// Power on with the H8 released at 0x18c7a, before the service and normal
/// sound resets. Diagnostic screen delays remain instantaneous.
pub fn power_on_with_sound(
    roms: &RomSet,
    saved_eeprom: Option<&[u8; 0x800]>,
) -> Result<Machine, DataError> {
    power_on_inner(roms, saved_eeprom, true)
}

fn power_on_inner(
    roms: &RomSet,
    saved_eeprom: Option<&[u8; 0x800]>,
    attached: bool,
) -> Result<Machine, DataError> {
    super::verify_rom(roms)?;
    for (start, end, crc) in [
        (0x2000, 0x232e, 0x330e_853b),
        (0x37fc, 0x382c, 0xf2f1_862b),
        (0x14ec0, 0x17900, 0x9e42_2e64),
        (0x17900, 0x19cfe, 0x1cca_f2cb),
    ] {
        check_routine(roms, start, end, crc, "board power-on")?;
    }

    let rom = ResetRom(&roms.maincpu);
    let mut machine = Machine {
        eeprom: Box::new(saved_eeprom.copied().unwrap_or([0xff; 0x800])),
        ..Machine::default()
    };
    machine.vdp.write(7, 1);
    machine.vdp.write(5, 0xc7);
    machine.vdp.write(4, 5);
    machine.vdp.write(4, 0xf0);
    video::fill_service_name_table(&mut machine, 32);
    machine.ram.set_l(CONTINUATION, RESET_CONTINUATION);
    // 0x18c6c releases the H8 and waits for its ready bit; 0x19688 then
    // resets sound before the service workspace is initialized at 0x17a30.
    if attached {
        machine.enable_sound(roms);
        let setting = machine.ram.w(0x40_0630);
        crate::sound::reset_mailbox_with_wait(&mut machine.ram, setting, |ram| {
            super::board_sound::BoardSound::wait_reset(&mut machine.sound, ram);
        });
    }
    finish_service_boot(&mut machine, roms, |machine| {
        machine.ram.set_w(frame::HANDSHAKE, 0);
    });
    let ram = &mut machine.ram;
    ram.set_b(0x40_0002, 0x80); // H8 boot-ready bit polled by 0x18c6c.
    copy_settings(ram);

    // 0x210c..0x216e: board capabilities and pointers to shared buffers.
    for (index, value) in [1, 1, 0, 1, 2, 5, 3, 4, 1].into_iter().enumerate() {
        ram.set_w(global(1206 + 2 * index as u32), value);
    }
    for (index, address) in [
        stats::QUEUE,
        global(0),
        tasks::BLOCKS,
        tasks::vars::OBJECT_LIST,
        0x40_65dc,
        0x40_6800,
    ]
    .into_iter()
    .enumerate()
    {
        ram.set_l(global(1224 + 4 * index as u32), address);
    }
    ram.set_l(global(1252), global(1252));
    let scores = &machine.eeprom[SCORE_SAVE + 2..SCORE_SAVE + 2 + SCORE_BYTES];
    if machine.eeprom[SCORE_SAVE] == 1
        && scores.iter().copied().fold(0u8, u8::wrapping_add) == machine.eeprom[SCORE_SAVE + 1]
    {
        for (index, &byte) in scores.iter().enumerate() {
            ram.set_b(global(294 + index as u32), byte);
        }
    }
    init_video(&mut machine, &rom);
    credits::reset_machine_sound(&mut machine);
    tasks::init(&mut machine.ram);
    stats::reset_queue(&mut machine.ram);
    machine.ram.set_w(frame::HANDSHAKE, 0xffff);
    if attached {
        machine.finish_sound_boot();
    }
    Ok(machine)
}

/// Routine `0x17a30`: reset the service workspace, validate or initialize
/// the EEPROM and return the continuation address jumped to in A0 with
/// SR = `0x2700`. At each handshake, the callback models the sub CPU
/// clearing the request and providing its status and input bytes.
///
/// # Panics
/// Panics if the callback returns before clearing the handshake word.
pub fn finish_service_boot(
    machine: &mut Machine,
    roms: &RomSet,
    mut acknowledge: impl FnMut(&mut Machine),
) -> u32 {
    let rom = &ResetRom(&roms.maincpu);
    loop {
        let ram = &mut machine.ram;
        stats::reset_modes(ram);
        let preserved = [stats::PLAY_FRAMES, stats::IDLE_FRAMES, CONTINUATION]
            .map(|address| (address, ram.l(address)));
        ram.image_mut()[(SETTINGS - crate::ram::BASE) as usize..].fill(0);
        for (address, value) in preserved {
            ram.set_l(address, value);
        }
        init_settings(ram, rom);

        if &machine.eeprom[..16] == rom.bytes(SETTINGS_ID, 16) {
            restore_settings(machine, rom);
            stats::restore(machine);
        } else {
            show_service_message(machine, rom, 0x161ca);
            eeprom::erase_settings_region(machine);
            for _ in 0..2 {
                save_settings(machine, rom);
            }
            for _ in 0..2 {
                stats::save(machine);
            }
            service_delay(&mut machine.ram, 500);
        }

        machine.vdp.write(5, 0xc7);
        for value in [5, 0xf0, 0, 0x40, 0] {
            machine.vdp.write(4, value);
        }
        machine.ram.set_w(frame::HANDSHAKE, 0xffff);
        acknowledge(machine);
        assert_eq!(
            machine.ram.w(frame::HANDSHAKE),
            0,
            "sub-CPU acknowledgement"
        );
        if machine.ram.b(frame::SUB_STATUS) & 8 != 0 && machine.ram.b(frame::SUB_INPUTS) & 0x80 != 0
        {
            // The service input combination invalidates the first EEPROM
            // word and starts validation over.
            eeprom::write_word(machine, 0, 0);
        } else {
            machine.ram.set_w(frame::IRQ_ENABLED, 1);
            return machine.ram.l(CONTINUATION);
        }
    }
}

/// Routine `0x18e58`: disable VBlank work and clear the watchdog during a
/// spin delay. The native board applies the final state synchronously.
pub fn service_delay(ram: &mut Ram, _duration: u16) {
    ram.set_w(frame::IRQ_ENABLED, 0);
    ram.set_b(frame::WATCHDOG, 0);
}

/// Routine `0x18cb0`: initialize the service settings from ROM defaults.
fn init_settings(ram: &mut Ram, rom: &ResetRom<'_>) {
    ram.set_l(SETTINGS + 20, rom.l(0x18cc4));
    ram.set_w(SETTINGS + 24, 54);
    ram.set_w(SETTINGS + 26, 26);
    for (i, &byte) in rom.bytes(SETTINGS_ID, 16).iter().enumerate() {
        ram.set_b(SETTINGS + i as u32, byte);
    }
    for entry in (COIN_OPTIONS..)
        .step_by(8)
        .take_while(|&a| rom.l(a) != u32::MAX)
    {
        default_option(ram, rom, entry);
    }
    for offset in (52..148).step_by(4) {
        ram.set_l(SETTINGS + offset, 0);
    }
    for entry in (0x150e4..).step_by(8).take_while(|&a| rom.l(a) != u32::MAX) {
        default_option(ram, rom, entry);
    }
    for group in (0x15074..0x150e4).step_by(16) {
        let table = rom.l(group + 4);
        for entry in 0..u32::from(rom.w(rom.l(group + 8))) {
            default_option(ram, rom, table + 8 * entry);
        }
    }
    ram.set_w(SETTINGS_READY, 1);
}

/// Routine `0x19730`: save settings and their wrapping word sum.
fn save_settings(machine: &mut Machine, rom: &ResetRom<'_>) {
    update_bonus_counts(&mut machine.ram, rom);
    let mut sum = 0u16;
    for index in 0..SETTINGS_WORDS {
        let offset = 2 * index;
        let word = machine.ram.w(SETTINGS + offset as u32);
        sum = sum.wrapping_add(word);
        eeprom::write_word(machine, offset, word);
    }
    machine.ram.set_w(SETTINGS_SUM, sum);
    eeprom::write_word(machine, 2 * SETTINGS_WORDS, sum);
}

/// Routine `0x19764`: read settings, repairing invalid options or a
/// mismatched checksum and showing the corresponding service message.
fn restore_settings(machine: &mut Machine, rom: &ResetRom<'_>) {
    let mut corrected = false;
    let mut sum = 0u16;
    for index in 0..SETTINGS_WORDS {
        let offset = 2 * index;
        let mut word = eeprom::read_word(&machine.eeprom, offset);
        sum = sum.wrapping_add(word);
        let limits = match index {
            14..22 => {
                let option = rom.l(COIN_OPTIONS + 8 * (index as u32 - 14));
                (rom.b(option), rom.b(option + 3))
            }
            22.. => {
                let option = GAME_OPTION_LIMITS + 2 * (index as u32 - 22);
                (rom.b(option), rom.b(option + 1))
            }
            _ => (0, 0),
        };
        if limits.0 != 0 && word >= u16::from(limits.0) {
            word = u16::from(limits.1);
            eeprom::write_word(machine, offset, word);
            corrected = true;
        }
        machine.ram.set_w(SETTINGS + offset as u32, word);
    }
    // The option-repair path leaves the old checksum for a later boot.
    if corrected {
        show_service_message(machine, rom, 0x161dc);
        service_delay(&mut machine.ram, 1500);
    } else if sum != eeprom::read_word(&machine.eeprom, 2 * SETTINGS_WORDS) {
        eeprom::write_word(machine, 2 * SETTINGS_WORDS, sum);
        show_service_message(machine, rom, 0x161ee);
        service_delay(&mut machine.ram, 1500);
    }
    let ram = &mut machine.ram;
    update_bonus_counts(ram, rom);
    for (offset, min, max) in [(24, 38, 70), (26, 10, 42)] {
        let address = SETTINGS + offset;
        let mut word = ram.w(address);
        // The original checks the sign bit of the word-sized subtraction.
        if word.wrapping_sub(max) as i16 >= 0 {
            word = max;
        }
        if (word.wrapping_sub(min) as i16) < 0 {
            word = min;
        }
        ram.set_w(address, word);
    }
}

fn show_service_message(machine: &mut Machine, rom: &ResetRom<'_>, address: u32) {
    video::fill_service_name_table(machine, 32);
    video::draw_service_text_with_colour(machine, &rom.0[address as usize..], 0);
}

/// Routine `0x198be`: decode the operator's coin bonus option into the two
/// packed count bytes. Returns the signed word table displacement in D0.
pub fn decode_bonus_counts(ram: &mut Ram, roms: &RomSet) -> u16 {
    update_bonus_counts(ram, &ResetRom(&roms.maincpu))
}

fn update_bonus_counts(ram: &mut Ram, rom: &ResetRom<'_>) -> u16 {
    const BONUS_TABLE: u32 = 0x16ecc;
    let displacement = ram.w(BONUS_OPTION).wrapping_mul(2);
    ram.set_w(
        BONUS_COUNTS,
        rom.w(BONUS_TABLE.wrapping_add_signed(i32::from(displacement as i16))),
    );
    displacement
}

/// Routines `0x18d0e` and `0x18d28`: an option descriptor points to the
/// definition (default at +3) and the destination settings word.
fn default_option(ram: &mut Ram, rom: &ResetRom<'_>, entry: u32) {
    ram.set_w(rom.l(entry + 4), u16::from(rom.b(rom.l(entry) + 3)));
}

/// Routine `0x200a` (0x2178..0x229a): expand operator settings into the
/// runtime globals. The destination order follows the main program.
fn copy_settings(ram: &mut Ram) {
    let sources = [
        0x1c, 0x1e, 0x20, 0x22, 0, 0, 0x2a, 0x2e, 0x30, 0, 0x34, 0x36, 0x40, 0x42, 0x44, 0x46,
        0x4c, 0x4e, 0x50, 0x58, 0x5a, 0x5c, 0x64, 0x66, 0x68, 0x70, 0x72, 0x7c, 0x7e, 0x80, 0x82,
        0x88, 0x8a, 0x8c,
    ];
    for (index, offset) in sources.into_iter().enumerate() {
        if offset != 0 {
            let value = ram.w(SETTINGS + offset);
            let add = u16::from(matches!(offset, 0x1c | 0x20 | 0x22));
            ram.set_w(global(226 + 2 * index as u32), value.wrapping_add(add));
        }
    }
    ram.set_w(
        credits::vars::COINS_PER_BONUS,
        u16::from(ram.b(SETTINGS + 150)),
    );
    ram.set_w(
        credits::vars::BONUS_CREDITS,
        u16::from(ram.b(SETTINGS + 151)),
    );
}

/// Routines `0x190cc`, `0x19376`, `0x200a`: final VDP state following the
/// service screen and normal board initialization.
fn init_video(machine: &mut Machine, rom: &ResetRom<'_>) {
    let ram = &mut machine.ram;
    for (offset, value) in [
        (68, 144),
        (70, 111),
        (106, 1),
        (126, 1),
        (128, 1),
        (130, 1),
        (132, 1),
        (166, 512),
        (168, 512),
    ] {
        ram.set_w(global(offset), value);
    }

    machine.vdp.write(5, 0xe7);
    let horizontal = ram.b(SETTINGS + 25);
    let vertical = ram.b(SETTINGS + 27);
    for value in [98, 100, horizontal, 146, 96, 28, 0x80 | vertical, 5] {
        machine.vdp.write(4, value);
    }
    video::build_shadow(ram);
    video::upload_shadow(machine);

    // 0x3504 selects the initial palette group from ROM for the next VBlank.
    machine.ram.set_w(video::PALETTE_DIRTY, 1);
    for i in 0..48 {
        machine.ram.set_b(video::PALETTE + i, rom.b(0x37fc + i));
    }
    machine.vdp.write(5, 0xc5);
    machine.vdp.write(4, 0);
    for i in 0..96 {
        machine.vdp.write(3, rom.b(0x160d2 + i));
    }
    video::reset_service_sprites(machine);
    // 0x13a18 then 0x139fc clear both planes to the blank pattern.
    for plane in [0, 0x40] {
        machine.vdp.write(5, 0xc0);
        machine.vdp.write(4, plane);
        machine.vdp.write(4, 0x80);
        for _ in 0..1024 {
            machine.vdp.write(0, 32);
            machine.vdp.write(0, 0);
        }
    }
    machine.vdp.write(5, 0xcd);
    machine.vdp.write(4, 0);
    machine.vdp.write(5, 0xce);
    for value in [3, 0, 0] {
        machine.vdp.write(4, value);
    }
}

/// Routine `0x26c0`: install the system tasks in original allocation order.
/// The caller installs its own child of the system root.
///
/// # Panics
/// If the task pool has no room for the three system tasks.
pub fn start_system_tasks(machine: &mut Machine) -> u32 {
    let ram = &mut machine.ram;
    let root = ram.l(tasks::vars::ROOT);
    let coin = tasks::spawn(ram, root, tasks::kind::TASK).expect("empty task pool");
    credits::init_coin_task(ram, coin);
    for handler in [handlers::SHADOW_TASK, handlers::SPRITE_BUILDER] {
        let child = tasks::spawn(ram, root, tasks::kind::TASK).expect("empty task pool");
        ram.set_l(child + tasks::fields::HANDLER, handler);
    }
    ram.set_l(root + tasks::fields::HANDLER, handlers::ROOT_IDLE);
    root
}
