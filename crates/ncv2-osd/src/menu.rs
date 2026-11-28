use crate::{DipOptions, EepromChange, Rect, RomFont, Surface};
use ncv2_input::{Action, CabinetInputs};
use std::time::Duration;

/// Host-independent held controls; keyboard adapters may use `set_key`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MenuInputs {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub confirm: bool,
    pub back: bool,
}
impl From<CabinetInputs> for MenuInputs {
    fn from(c: CabinetInputs) -> Self {
        Self {
            up: c.is_down(Action::P1Up),
            down: c.is_down(Action::P1Down),
            left: c.is_down(Action::P1Left),
            right: c.is_down(Action::P1Right),
            confirm: c.is_down(Action::P1Button1) || c.is_down(Action::P1Start),
            back: c.is_down(Action::P1Button2),
        }
    }
}
impl MenuInputs {
    /// Physical key names, independent of any window library. Feed both presses
    /// and releases; OS repeat events merely keep the held bit true.
    pub fn set_key(&mut self, key: &str, down: bool) {
        match key {
            "ArrowUp" => self.up = down,
            "ArrowDown" => self.down = down,
            "ArrowLeft" => self.left = down,
            "ArrowRight" => self.right = down,
            "Enter" | "Space" => self.confirm = down,
            "Escape" | "Backspace" => self.back = down,
            _ => {}
        }
    }
}

/// Settings are choice indices, except percentages (0..=100). The host maps
/// them to its renderer/audio policy; OSD never implements those policies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Setting {
    Aspect,
    Scaling,
    Rotation,
    Scanlines,
    VSync,
    RunAhead,
    SidePanels,
    Volume,
    Mute,
    Pitch,
    FixGhostNames,
    SkipIntro,
    Rumble,
    WorldSelect,
}
impl Setting {
    pub const ALL: [Self; 14] = [
        Self::Aspect,
        Self::Scaling,
        Self::Rotation,
        Self::Scanlines,
        Self::VSync,
        Self::RunAhead,
        Self::SidePanels,
        Self::Volume,
        Self::Mute,
        Self::Pitch,
        Self::FixGhostNames,
        Self::SkipIntro,
        Self::Rumble,
        Self::WorldSelect,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Aspect => "ASPECT",
            Self::Scaling => "SCALING",
            Self::Rotation => "ROTATION",
            Self::Scanlines => "SCANLINES",
            Self::VSync => "VSYNC",
            Self::RunAhead => "RUN-AHEAD",
            Self::SidePanels => "SIDE PANELS",
            Self::Volume => "VOLUME",
            Self::Mute => "MUTE",
            Self::Pitch => "PITCH",
            Self::FixGhostNames => "FIX GHOST NAMES",
            Self::SkipIntro => "SKIP INTRO",
            Self::Rumble => "RUMBLE",
            Self::WorldSelect => "WORLD SELECT",
        }
    }
    fn count(self) -> u16 {
        match self {
            Self::Scanlines | Self::Volume => 101,
            Self::Rotation => 4,
            _ => 2,
        }
    }
    pub fn label(self, value: u16) -> String {
        let value = value.min(self.count() - 1);
        match self {
            Self::Scanlines | Self::Volume => format!("{value}%"),
            Self::Rotation => (value * 90).to_string(),
            _ => {
                let choices = match self {
                    Self::Aspect => ["CRT 3:4", "PIXEL 7:9"],
                    Self::Scaling => ["INTEGER", "SMOOTH"],
                    Self::RunAhead => ["ARCADE", "FAST -1F"],
                    Self::Pitch => ["ARCADE", "GBA +1 ST"],
                    _ => ["OFF", "ON"],
                };
                choices[usize::from(value)].into()
            }
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    values: [u16; 14],
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            values: [0, 0, 0, 0, 1, 0, 1, 100, 0, 0, 0, 0, 1, 0],
        }
    }
}
impl Settings {
    pub fn get(&self, setting: Setting) -> u16 {
        self.values[setting as usize]
    }
    pub fn set(&mut self, setting: Setting, value: u16) {
        self.values[setting as usize] = value.min(setting.count() - 1);
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MenuPage {
    #[default]
    Main,
    Video,
    Audio,
    ArcadeDips,
    Jukebox,
    Enhancements,
    StageSelect,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OsdAction {
    Resume,
    Restart,
    Quit,
    SettingChanged { setting: Setting, value: u16 },
    EepromChanged(EepromChange),
    PlayTrack(u16),
    StopSounds,
    SelectStage(u16),
}

#[derive(Debug, Clone, Default)]
struct Repeat {
    held: bool,
    elapsed: Duration,
    next: Duration,
}
impl Repeat {
    fn tick(&mut self, down: bool, dt: Duration, repeat: bool) -> bool {
        if !down {
            *self = Self::default();
            return false;
        }
        if !self.held {
            self.held = true;
            self.next = Duration::from_millis(350);
            return true;
        }
        self.elapsed = self.elapsed.saturating_add(dt);
        if repeat && self.elapsed >= self.next {
            // One step per update; stalls don't create a burst of navigation.
            self.next = self.elapsed.saturating_add(Duration::from_millis(80));
            true
        } else {
            false
        }
    }
}

/// Stateful pause menu. Opening/submenu transitions retain held-edge state,
/// so a held confirm cannot enter a page and activate its first item.
#[derive(Debug, Clone)]
pub struct OsdMenu {
    pub settings: Settings,
    page: MenuPage,
    selected: usize,
    repeats: [Repeat; 6],
    dips: DipOptions,
    dip_values: Vec<u16>,
    track: u16,
    track_count: u16,
    open: bool,
}
impl Default for OsdMenu {
    fn default() -> Self {
        Self::new(Settings::default())
    }
}
impl OsdMenu {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            page: MenuPage::Main,
            selected: 0,
            repeats: std::array::from_fn(|_| Repeat::default()),
            dips: DipOptions::default(),
            dip_values: Vec::new(),
            track: 0,
            track_count: 0,
            open: false,
        }
    }
    /// Set the playable sound IDs supplied by the host as a contiguous range
    /// 0..count. Zero disables playback; no unverified track catalog is baked in.
    pub fn set_track_count(&mut self, count: u16) {
        self.track_count = count;
        self.track = self.track.min(count.saturating_sub(1));
    }
    pub fn set_dips(&mut self, options: DipOptions, image: &[u8; 0x800]) {
        self.dip_values = options
            .0
            .iter()
            .map(|o| {
                u16::from_be_bytes([image[o.offset], image[o.offset + 1]])
                    .min(o.choices.len() as u16 - 1)
            })
            .collect();
        self.dips = options;
    }
    /// Seed current held controls on opening to suppress the opening key.
    pub fn open(&mut self, held: MenuInputs) {
        self.open = true;
        self.page = MenuPage::Main;
        self.selected = 0;
        self.repeats = std::array::from_fn(|_| Repeat::default());
        self.edges(held, Duration::ZERO);
    }
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn page(&self) -> MenuPage {
        self.page
    }
    pub fn selected(&self) -> usize {
        self.selected
    }
    fn edges(&mut self, input: MenuInputs, dt: Duration) -> [bool; 6] {
        let held = [
            input.up && !input.down,
            input.down && !input.up,
            input.left && !input.right,
            input.right && !input.left,
            input.confirm,
            input.back,
        ];
        std::array::from_fn(|i| self.repeats[i].tick(held[i], dt, i < 4))
    }
    fn count(&self) -> usize {
        match self.page {
            MenuPage::Main => 7,
            MenuPage::Video => 6,
            MenuPage::Audio => 4,
            MenuPage::ArcadeDips => self.dips.0.len().max(1),
            MenuPage::Jukebox => 2,
            MenuPage::Enhancements => 5,
            MenuPage::StageSelect => 7,
        }
    }
    fn enter(&mut self, page: MenuPage) {
        self.page = page;
        self.selected = 0;
    }
    pub fn update(&mut self, input: impl Into<MenuInputs>, elapsed: Duration) -> Vec<OsdAction> {
        if !self.open {
            return Vec::new();
        }
        let [up, down, left, right, confirm, back] = self.edges(input.into(), elapsed);
        if back {
            match self.page {
                MenuPage::Main => {
                    self.open = false;
                    return vec![OsdAction::Resume];
                }
                MenuPage::StageSelect => self.enter(MenuPage::Enhancements),
                MenuPage::Jukebox => {
                    self.enter(MenuPage::Audio);
                    self.selected = 3;
                }
                _ => {
                    let selected = match self.page {
                        MenuPage::Video => 2,
                        MenuPage::Audio => 3,
                        _ => 4,
                    };
                    self.enter(MenuPage::Main);
                    self.selected = selected;
                }
            }
            return Vec::new();
        }
        if up {
            self.selected = (self.selected + self.count() - 1) % self.count();
        }
        if down {
            self.selected = (self.selected + 1) % self.count();
        }
        if self.page == MenuPage::Main {
            if confirm {
                match self.selected {
                    0 => {
                        self.open = false;
                        return vec![OsdAction::Resume];
                    }
                    1 => {
                        self.open = false;
                        return vec![OsdAction::Restart];
                    }
                    2 => self.enter(MenuPage::Video),
                    3 => self.enter(MenuPage::Audio),
                    4 => self.enter(MenuPage::ArcadeDips),
                    5 => self.enter(MenuPage::Enhancements),
                    _ => {
                        self.open = false;
                        return vec![OsdAction::Quit];
                    }
                }
            }
            return Vec::new();
        }
        if self.page == MenuPage::Audio && self.selected == 3 {
            if confirm {
                self.enter(MenuPage::Jukebox);
            }
            return Vec::new();
        }
        if self.page == MenuPage::Enhancements && self.selected == 4 {
            if confirm && self.settings.get(Setting::WorldSelect) != 0 {
                self.enter(MenuPage::StageSelect);
            }
            return Vec::new();
        }
        if self.page == MenuPage::StageSelect {
            if confirm {
                self.open = false;
                return vec![OsdAction::SelectStage(if self.selected == 6 {
                    23
                } else {
                    [1, 3, 7, 11, 15, 19][self.selected]
                })];
            }
            return Vec::new();
        }
        if self.page == MenuPage::Jukebox {
            if self.selected == 1 {
                return if confirm {
                    vec![OsdAction::StopSounds]
                } else {
                    Vec::new()
                };
            }
            if self.track_count > 0 {
                if left {
                    self.track = (u32::from(self.track) + u32::from(self.track_count) - 1)
                        .rem_euclid(u32::from(self.track_count))
                        as u16;
                }
                if right {
                    self.track = ((u32::from(self.track) + 1) % u32::from(self.track_count)) as u16;
                }
                if confirm {
                    return vec![OsdAction::PlayTrack(self.track)];
                }
            }
            return Vec::new();
        }
        if !left && !right && !confirm {
            return Vec::new();
        }
        let advance = |value: u16, count: u16| -> u16 {
            if left {
                (value + count - 1) % count
            } else {
                (value + 1) % count
            }
        };
        if self.page == MenuPage::ArcadeDips {
            if let Some(option) = self.dips.0.get(self.selected) {
                let value = advance(self.dip_values[self.selected], option.choices.len() as u16);
                self.dip_values[self.selected] = value;
                return vec![OsdAction::EepromChanged(EepromChange {
                    offset: option.offset,
                    value,
                })];
            }
        } else {
            let index = if self.page == MenuPage::Enhancements {
                10 + self.selected
            } else if self.page == MenuPage::Audio {
                7 + self.selected
            } else {
                self.selected
            };
            let setting = Setting::ALL[index];
            let old = self.settings.get(setting);
            let value = if matches!(setting, Setting::Scanlines | Setting::Volume) {
                if left {
                    old.saturating_sub(5)
                } else {
                    (old + 5).min(100)
                }
            } else {
                advance(old, setting.count())
            };
            self.settings.set(setting, value);
            if old != value {
                return vec![OsdAction::SettingChanged { setting, value }];
            }
        }
        Vec::new()
    }

    pub fn render(&self, surface: &mut Surface<'_>, font: &RomFont) {
        if !self.open {
            return;
        }
        let width = surface.width.min(320) as u32;
        let row_height = if self.page == MenuPage::ArcadeDips {
            24
        } else {
            12
        };
        let height = surface.height.min(self.count() * row_height + 36);
        let x = (surface.width.saturating_sub(width as usize) / 2).min(i32::MAX as usize) as i32;
        let y = (surface.height.saturating_sub(height) / 2).min(i32::MAX as usize) as i32;
        surface.panel(
            Rect {
                x,
                y,
                width,
                height: height as u32,
            },
            0xe0101028,
            0xff7070d0,
        );
        let title = match self.page {
            MenuPage::Main => "PAUSED",
            MenuPage::Video => "VIDEO",
            MenuPage::Audio => "AUDIO",
            MenuPage::ArcadeDips => "ARCADE DIPS - RESTART TO APPLY",
            MenuPage::Jukebox => "JUKEBOX",
            MenuPage::Enhancements => "ENHANCEMENTS / PRACTICE",
            MenuPage::StageSelect => "STAGE SELECT - PRACTICE",
        };
        font.text(
            surface,
            x.saturating_add(8),
            y.saturating_add(6),
            title,
            0xff70d8ff,
            true,
        );
        for i in 0..self.count() {
            let label = match self.page {
                MenuPage::Main => [
                    "RESUME",
                    "RESTART",
                    "VIDEO",
                    "AUDIO",
                    "ARCADE DIPS",
                    "ENHANCEMENTS",
                    "QUIT",
                ][i]
                    .into(),
                MenuPage::Video | MenuPage::Audio => {
                    if self.page == MenuPage::Audio && i == 3 {
                        "JUKEBOX".into()
                    } else {
                        let setting = Setting::ALL[if self.page == MenuPage::Audio {
                            i + 7
                        } else {
                            i
                        }];
                        format!(
                            "{}: {}",
                            setting.name(),
                            setting.label(self.settings.get(setting))
                        )
                    }
                }
                MenuPage::ArcadeDips => self.dips.0.get(i).map_or_else(
                    || "ROM REQUIRED".into(),
                    |o| format!("{}: {}", o.name, o.choices[usize::from(self.dip_values[i])]),
                ),
                MenuPage::Enhancements => {
                    if i == 4 {
                        "STAGE SELECT".into()
                    } else {
                        let setting = Setting::ALL[10 + i];
                        format!(
                            "{}: {}",
                            setting.name(),
                            setting.label(self.settings.get(setting))
                        )
                    }
                }
                MenuPage::StageSelect => {
                    if i == 6 {
                        "ROBOT GHOST".into()
                    } else {
                        format!("WORLD {i}")
                    }
                }
                MenuPage::Jukebox => {
                    if i == 1 {
                        "STOP".into()
                    } else if self.track_count == 0 {
                        "NO TRACKS".into()
                    } else {
                        format!("TRACK {:03}  CONFIRM TO PLAY", self.track)
                    }
                }
            };
            let row_y = y.saturating_add(22 + (i * row_height) as i32);
            if i == self.selected {
                font.cursor(surface, x.saturating_add(6), row_y, 0xffffff40);
            }
            let columns = width.saturating_sub(28) as usize / 8;
            if columns == 0 {
                continue;
            }
            let chars: Vec<char> = label.chars().collect();
            for (line, chunk) in chars.chunks(columns).take(row_height / 12).enumerate() {
                font.text(
                    surface,
                    x.saturating_add(20),
                    row_y.saturating_add(line as i32 * 12),
                    &chunk.iter().collect::<String>(),
                    if i == self.selected {
                        0xffffff40
                    } else {
                        0xffe0e0ff
                    },
                    true,
                );
            }
        }
    }
}
