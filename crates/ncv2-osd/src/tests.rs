use crate::*;
use ncv2_input::{Action, CabinetInputs};
use std::time::Duration;

fn press(menu: &mut OsdMenu, key: &str) -> Vec<OsdAction> {
    menu.update(MenuInputs::default(), Duration::ZERO);
    let mut held = MenuInputs::default();
    held.set_key(key, true);
    menu.update(held, Duration::ZERO)
}
fn page(menu: &mut OsdMenu, index: usize, expected: MenuPage) {
    menu.open(MenuInputs::default());
    for _ in 0..index {
        press(menu, "ArrowDown");
    }
    assert!(press(menu, "Enter").is_empty());
    assert_eq!(menu.page(), expected);
}

#[test]
fn navigation_edges_repeat_back_and_opening_key() {
    let mut menu = OsdMenu::default();
    let down = MenuInputs {
        down: true,
        ..MenuInputs::default()
    };
    menu.open(down);
    menu.update(down, Duration::from_millis(349));
    assert_eq!(menu.selected(), 0);
    menu.update(down, Duration::from_millis(1));
    assert_eq!(menu.selected(), 1);
    menu.update(down, Duration::from_millis(79));
    assert_eq!(menu.selected(), 1);
    menu.update(down, Duration::from_millis(1));
    assert_eq!(menu.selected(), 2);
    press(&mut menu, "Enter");
    assert_eq!(menu.page(), MenuPage::Video);
    let held = MenuInputs {
        confirm: true,
        ..MenuInputs::default()
    };
    assert!(menu.update(held, Duration::from_secs(20)).is_empty());
    assert_eq!(menu.settings.get(Setting::Aspect), 0);
    press(&mut menu, "Escape");
    assert_eq!(menu.page(), MenuPage::Main);
    assert_eq!(menu.selected(), 2);
    assert_eq!(press(&mut menu, "Escape"), vec![OsdAction::Resume]);
    assert!(!menu.is_open());
    assert!(menu.update(down, Duration::from_secs(20)).is_empty());
    menu.open(MenuInputs::default());
    press(&mut menu, "ArrowUp");
    assert_eq!(menu.selected(), 7);
    assert_eq!(press(&mut menu, "Enter"), vec![OsdAction::Quit]);
    menu.open(MenuInputs::default());
    press(&mut menu, "ArrowDown");
    assert_eq!(press(&mut menu, "Enter"), vec![OsdAction::Restart]);
}

#[test]
fn every_video_audio_setting() {
    let mut menu = OsdMenu::default();
    for (index, setting) in Setting::ALL.iter().take(5).copied().enumerate() {
        page(&mut menu, 2, MenuPage::Video);
        for _ in 0..index {
            press(&mut menu, "ArrowDown");
        }
        // Default VSync is ON; other video settings are zero.
        let old = menu.settings.get(setting);
        let actions = press(&mut menu, "ArrowRight");
        let expected = if old == 1 { 0 } else { 1 };
        assert_eq!(
            actions,
            vec![OsdAction::SettingChanged {
                setting,
                value: expected
            }]
        );
        press(&mut menu, "ArrowLeft");
        assert_eq!(menu.settings.get(setting), old);
    }
    page(&mut menu, 2, MenuPage::Video);
    for _ in 0..2 {
        press(&mut menu, "ArrowDown");
    }
    press(&mut menu, "ArrowLeft");
    assert_eq!(menu.settings.get(Setting::Rotation), 3);
    press(&mut menu, "ArrowRight");
    assert_eq!(menu.settings.get(Setting::Rotation), 0);
    press(&mut menu, "ArrowDown");
    assert_eq!(
        press(&mut menu, "ArrowRight"),
        vec![OsdAction::SettingChanged {
            setting: Setting::Crt,
            value: 1
        }]
    );
    assert_eq!(
        press(&mut menu, "ArrowRight"),
        vec![OsdAction::SettingChanged {
            setting: Setting::Crt,
            value: 0
        }]
    );
    page(&mut menu, 3, MenuPage::Audio);
    assert!(press(&mut menu, "ArrowRight").is_empty());
    press(&mut menu, "ArrowLeft");
    assert_eq!(menu.settings.get(Setting::Volume), 95);
    for _ in 0..30 {
        press(&mut menu, "ArrowLeft");
    }
    assert_eq!(menu.settings.get(Setting::Volume), 0);
    press(&mut menu, "ArrowDown");
    assert_eq!(
        press(&mut menu, "Enter"),
        vec![OsdAction::SettingChanged {
            setting: Setting::Mute,
            value: 1
        }]
    );
    press(&mut menu, "ArrowDown");
    assert_eq!(
        press(&mut menu, "Enter"),
        vec![OsdAction::SettingChanged {
            setting: Setting::Pitch,
            value: 1
        }]
    );
    // AUDIO wraps directly from pitch to volume; no sound test is exposed.
    press(&mut menu, "ArrowDown");
    assert_eq!(menu.page(), MenuPage::Audio);
    assert_eq!(menu.selected(), 0);
    assert_eq!(
        press(&mut menu, "ArrowRight"),
        vec![OsdAction::SettingChanged {
            setting: Setting::Volume,
            value: 5
        }]
    );
    press(&mut menu, "Escape");
    assert_eq!(menu.page(), MenuPage::Main);
    assert_eq!(menu.selected(), 3);
}

#[test]
fn cabinet_controls_and_opposites() {
    let mut menu = OsdMenu::default();
    menu.open(MenuInputs::default());
    let mut c = CabinetInputs::default();
    c.set(Action::P1Down, true);
    menu.update(c, Duration::ZERO);
    assert_eq!(menu.selected(), 1);
    c.set(Action::P1Up, true);
    menu.update(c, Duration::from_secs(1));
    assert_eq!(menu.selected(), 1);
    c = CabinetInputs::default();
    c.set(Action::P1Button1, true);
    assert_eq!(menu.update(c, Duration::ZERO), vec![OsdAction::Restart]);
}

#[test]
fn toasts_replace_immediately_and_expire_from_latest_change() {
    let mut queue = ToastQueue::default();
    queue.push("OLD", Duration::from_secs(2));
    queue.update(Duration::from_millis(1500));
    queue.push("NEW", Duration::from_secs(1));
    assert_eq!(queue.current(), Some("NEW"));
    assert_eq!(queue.len(), 1);
    queue.update(Duration::from_millis(999));
    assert_eq!(queue.current(), Some("NEW"));
    queue.update(Duration::from_millis(1));
    assert!(queue.is_empty());
    for _ in 0..20 {
        queue.push("LAST", Duration::from_secs(1));
    }
    assert_eq!(queue.len(), 1);
}

#[test]
fn native_decoder_rotates_and_selects_foreground() {
    let mut graphics = vec![0; 128 * 32];
    // Synthetic tile, never ROM bytes. Source (2,3) becomes output (4,2).
    graphics[65 * 32 + 3 * 4 + 1] = 0x10;
    graphics[65 * 32 + 4 * 4 + 1] = 0x20;
    let font = RomFont::from_graphics(&graphics);
    assert_eq!(font.glyph('A')[2], 1 << 4);
    assert_eq!(
        font.glyph('A').iter().map(|r| r.count_ones()).sum::<u32>(),
        1
    );
    assert_eq!(font.glyph('a'), font.glyph('A'));
    assert!(font.is_native());
    assert!(
        RomFont::from_graphics(&[])
            .glyph('A')
            .iter()
            .all(|&r| r == 0)
    );
}

#[test]
fn text_shadow_alpha_panel_and_clipping() {
    let font = RomFont::fallback();
    let mut pixels = [0xff000000; 32 * 16];
    let mut s = Surface::new(&mut pixels, 32, 16);
    s.fill(
        Rect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        },
        0x80ffffff,
    );
    font.text(&mut s, 8, 2, "A", 0xffff0000, true);
    assert_eq!(pixels[0], 0xff808080);
    assert!(pixels.contains(&0xffff0000));
    let mut transparent = [0];
    Surface::new(&mut transparent, 1, 1).pixel(0, 0, 0x80ff0000);
    assert_eq!(transparent[0], 0x80ff0000);
    for (w, h, len) in [
        (0, 0, 0),
        (1, 1, 1),
        (7, 3, 21),
        (320, 240, 37),
        (1920, 1080, 128),
        (usize::MAX, usize::MAX, 1),
    ] {
        let mut storage = vec![0; len + 2];
        storage[0] = 0x12345678;
        storage[len + 1] = 0x12345678;
        let mut surface = Surface::new(&mut storage[1..len + 1], w, h);
        surface.panel(
            Rect {
                x: -10,
                y: -4,
                width: 30,
                height: 20,
            },
            0x80000080,
            0xffffffff,
        );
        font.text(&mut surface, -3, -2, "HELLO\n0123 !?", 0xffffffff, true);
        font.text(&mut surface, i32::MAX, i32::MAX, "AB\nCD", 0xffffffff, true);
        let mut menu = OsdMenu::default();
        menu.open(MenuInputs::default());
        menu.render(&mut surface, &font);
        page(&mut menu, 4, MenuPage::ArcadeDips);
        menu.render(&mut surface, &font);
        let mut queue = ToastQueue::default();
        queue.push("SAVED", Duration::from_secs(1));
        queue.render(&mut surface, &font);
        let panels = SidePanels {
            left: Rect {
                x: 0,
                y: 0,
                width: 64,
                height: 200,
            },
            right: Rect {
                x: 80,
                y: 0,
                width: 64,
                height: 200,
            },
            enabled: true,
            tate: false,
        };
        panels.render(&mut surface, &font, &HudSnapshot::default());
        assert_eq!(storage[0], 0x12345678);
        assert_eq!(storage[len + 1], 0x12345678);
    }
}

#[test]
fn side_panels_keep_gameplay_clear_and_hide_in_tate() {
    let font = RomFont::fallback();
    let mut pixels = vec![0; 400 * 240];
    let mut panels = SidePanels {
        left: Rect {
            x: 0,
            y: 0,
            width: 80,
            height: 240,
        },
        right: Rect {
            x: 320,
            y: 0,
            width: 80,
            height: 240,
        },
        enabled: true,
        tate: false,
    };
    let hud = HudSnapshot {
        world: 2,
        round: 10,
        bonus: Some("SPEED CAPSULE".into()),
        score: 10000,
        ranked_scores: [100000, 50000, 10000],
        next_extra_life: Some(40000),
        ..HudSnapshot::default()
    };
    panels.render(&mut Surface::new(&mut pixels, 400, 240), &font, &hud);
    assert!(pixels.iter().any(|p| *p != 0));
    for row in pixels.chunks_exact(400) {
        assert!(row[80..320].iter().all(|p| *p == 0));
    }
    let first = pixels.clone();
    pixels.fill(0);
    let mut pressed = hud.clone();
    pressed.inputs.set(Action::P1Left, true);
    panels.render(&mut Surface::new(&mut pixels, 400, 240), &font, &pressed);
    assert_ne!(first, pixels);
    pixels.fill(0);
    panels.tate = true;
    panels.render(&mut Surface::new(&mut pixels, 400, 240), &font, &hud);
    assert!(pixels.iter().all(|p| *p == 0));
    panels.tate = false;
    panels.enabled = false;
    panels.render(&mut Surface::new(&mut pixels, 400, 240), &font, &hud);
    assert!(pixels.iter().all(|p| *p == 0));
}

#[test]
fn eeprom_write_preserves_other_bytes_and_updates_checksum() {
    let mut image = [0xa5; 0x800];
    let before = image;
    EepromChange {
        offset: 0x4e,
        value: 4,
    }
    .apply(&mut image)
    .unwrap();
    assert_eq!(&image[0x4e..0x50], &[0, 4]);
    let sum = image[..148].chunks_exact(2).fold(0u16, |s, b| {
        s.wrapping_add(u16::from_be_bytes([b[0], b[1]]))
    });
    assert_eq!(u16::from_be_bytes([image[148], image[149]]), sum);
    for i in 0..image.len() {
        if ![0x4e, 0x4f, 148, 149].contains(&i) {
            assert_eq!(image[i], before[i]);
        }
    }
    let saved = image;
    assert_eq!(
        EepromChange {
            offset: 0x4e,
            value: 5
        }
        .apply(&mut image),
        Err(DipError::InvalidWrite)
    );
    assert_eq!(image, saved);
}

#[test]
fn local_rom_font_and_operator_menu() {
    let Some(path) = std::env::var_os("NCV2_ROM_PATH") else {
        return;
    };
    let (roms, _) = ncv2_rom::RomSet::load(std::path::Path::new(&path)).unwrap();
    let font = RomFont::new(&roms);
    for ch in "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789:>%+-/".chars() {
        assert!(font.glyph(ch).iter().any(|r| *r != 0), "missing {ch}");
    }
    let dips = DipOptions::pacman_arrangement(&roms).unwrap();
    assert_eq!(
        dips.options().iter().map(|o| o.offset).collect::<Vec<_>>(),
        [0x2a, 0x4e, 0x4c, 0x50]
    );
    let mut image = [0; 0x800];
    let mut menu = OsdMenu::default();
    menu.set_dips(dips, &image);
    page(&mut menu, 4, MenuPage::ArcadeDips);
    for (offset, count) in [(0x2a, 2), (0x4e, 5), (0x4c, 3), (0x50, 3)] {
        for value in (1..count).chain(std::iter::once(0)) {
            let actions = press(&mut menu, "ArrowRight");
            assert_eq!(
                actions,
                vec![OsdAction::EepromChanged(EepromChange { offset, value })]
            );
            let OsdAction::EepromChanged(change) = actions[0] else {
                unreachable!()
            };
            change.apply(&mut image).unwrap();
        }
        press(&mut menu, "ArrowDown");
    }
}

#[test]
fn practice_stage_actions_do_not_need_an_extra_enable_switch() {
    let mut menu = OsdMenu::default();
    for (index, stage) in [1, 3, 7, 11, 15, 19, 23].into_iter().enumerate() {
        page(&mut menu, 6, MenuPage::Practice);
        for _ in 0..index {
            press(&mut menu, "ArrowDown");
        }
        assert_eq!(
            press(&mut menu, "Enter"),
            vec![OsdAction::SelectStage(stage)]
        );
        assert!(!menu.is_open());
    }
}

#[test]
fn frontend_without_crt_omits_only_that_video_control() {
    let mut menu = OsdMenu::default();
    menu.set_crt_available(false);
    page(&mut menu, 2, MenuPage::Video);
    for _ in 0..3 {
        press(&mut menu, "ArrowDown");
    }
    assert_eq!(
        press(&mut menu, "ArrowRight"),
        vec![OsdAction::SettingChanged {
            setting: Setting::VSync,
            value: 0
        }]
    );
    press(&mut menu, "ArrowDown");
    assert_eq!(
        press(&mut menu, "ArrowRight"),
        vec![OsdAction::SettingChanged {
            setting: Setting::Aspect,
            value: 1
        }]
    );
    assert_eq!(menu.settings.get(Setting::Crt), 0);
}

#[test]
fn run_ahead_is_optional_in_enhancements() {
    let mut menu = OsdMenu::default();
    page(&mut menu, 2, MenuPage::Video);
    for _ in 0..5 {
        press(&mut menu, "ArrowDown");
    }
    assert_eq!(menu.selected(), 0, "VIDEO has no Run-Ahead row");
    page(&mut menu, 5, MenuPage::Enhancements);
    for _ in 0..3 {
        press(&mut menu, "ArrowDown");
    }
    assert_eq!(menu.settings.get(Setting::RunAhead), 0);
    for value in [1, 0] {
        assert_eq!(
            press(&mut menu, "Enter"),
            vec![OsdAction::SettingChanged {
                setting: Setting::RunAhead,
                value
            }]
        );
        assert_eq!(menu.settings.get(Setting::RunAhead), value);
    }
    press(&mut menu, "ArrowDown");
    assert_eq!(menu.selected(), 0);
    assert_eq!(
        press(&mut menu, "Enter"),
        vec![OsdAction::SettingChanged {
            setting: Setting::FixGhostNames,
            value: 0
        }]
    );
}
