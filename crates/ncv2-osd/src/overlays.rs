use crate::{Rect, RomFont, Surface};
use ncv2_input::{Action, CabinetInputs};
use std::{collections::VecDeque, time::Duration};

#[derive(Debug, Clone)]
struct Toast {
    text: String,
    remaining: Duration,
}
/// Bounded FIFO: only the visible toast's lifetime advances. New messages
/// do not shorten the visible message. The corner defaults to top right.
#[derive(Debug, Clone, Default)]
pub struct ToastQueue {
    queue: VecDeque<Toast>,
}
impl ToastQueue {
    pub fn push(&mut self, text: impl Into<String>, lifetime: Duration) {
        if lifetime.is_zero() {
            return;
        }
        if self.queue.len() == 8 {
            self.queue.pop_back();
        }
        self.queue.push_back(Toast {
            text: text.into().chars().take(80).collect(),
            remaining: lifetime,
        });
    }
    pub fn current(&self) -> Option<&str> {
        self.queue.front().map(|t| t.text.as_str())
    }
    pub fn len(&self) -> usize {
        self.queue.len()
    }
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
    pub fn update(&mut self, mut elapsed: Duration) {
        while let Some(toast) = self.queue.front_mut() {
            if elapsed < toast.remaining {
                toast.remaining -= elapsed;
                break;
            }
            elapsed -= toast.remaining;
            self.queue.pop_front();
        }
    }
    pub fn render(&self, surface: &mut Surface<'_>, font: &RomFont) {
        let Some(toast) = self.queue.front() else {
            return;
        };
        let width = (toast.text.chars().count() * 8 + 12).min(surface.width) as u32;
        let x = surface
            .width
            .saturating_sub(width as usize)
            .saturating_sub(4)
            .min(i32::MAX as usize) as i32;
        let alpha = (toast.remaining.as_millis().min(250) * 224 / 250) as u32;
        surface.panel(
            Rect {
                x,
                y: 4,
                width,
                height: 20,
            },
            (alpha << 24) | 0x101028,
            (alpha << 24) | 0x7070d0,
        );
        // Text fades with the panel, without an opaque shadow at the end.
        font.text(
            surface,
            x.saturating_add(6),
            10,
            &toast.text,
            ((alpha * 255 / 224) << 24) | 0xffffff,
            false,
        );
    }
}

/// Values supplied by the game/host; this crate knows no game RAM addresses.
/// Ranked targets are ordered [#1, #2, #3]. Equal score needs one more point.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HudSnapshot {
    pub world: u16,
    pub round: u16,
    pub inputs: CabinetInputs,
    pub bonus: Option<String>,
    pub score: u32,
    pub ranked_scores: [u32; 3],
    /// Absolute score threshold, None when no further extra life is available.
    pub next_extra_life: Option<u32>,
}

/// Rectangles in final display coordinates; the caller supplies empty margins
/// beside its game viewport. TATE is explicit because rotation alone doesn't
/// tell whether the user's display is in portrait orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SidePanels {
    pub left: Rect,
    pub right: Rect,
    pub enabled: bool,
    pub tate: bool,
}
impl SidePanels {
    pub fn render(&self, surface: &mut Surface<'_>, font: &RomFont, hud: &HudSnapshot) {
        if !self.enabled || self.tate {
            return;
        }
        for (rect, is_left) in [(self.left, true), (self.right, false)] {
            // Text is truncated to complete cells inside each margin.
            self.panel(surface, font, hud, rect, is_left);
        }
    }
    fn panel(
        &self,
        surface: &mut Surface<'_>,
        font: &RomFont,
        hud: &HudSnapshot,
        rect: Rect,
        left: bool,
    ) {
        if rect.width < 16 || rect.height < 16 {
            return;
        }
        surface.panel(rect, 0xc0101028, 0xff404078);
        let mut lines = if left {
            vec![
                "1P ARCADE".into(),
                format!("WORLD {}", hud.world),
                format!("ROUND {}", hud.round),
                String::new(),
                "INPUT".into(),
            ]
        } else {
            let next = hud
                .ranked_scores
                .iter()
                .enumerate()
                .rev()
                .find(|(_, score)| **score >= hud.score);
            let mut rows = vec!["SCORE".into(), format!("{:08}", hud.score), String::new()];
            if let Some((rank, target)) = next {
                rows.push(format!("NEXT #{}", rank + 1));
                rows.push(format!(
                    "{} TO GO",
                    u64::from(*target) + 1 - u64::from(hud.score)
                ));
            } else {
                rows.push("TOP SCORE!".into());
            }
            rows.push(String::new());
            rows.push("1UP IN".into());
            rows.push(hud.next_extra_life.map_or_else(
                || "--".into(),
                |score| score.saturating_sub(hud.score).to_string(),
            ));
            rows
        };
        if left {
            let c = hud.inputs.without_opposing_directions();
            // Geometric 4-way gate with individually lit directions and buttons.
            let lit = |action| if c.is_down(action) { '@' } else { '.' };
            lines.extend([
                format!("  {}", lit(Action::P1Up)),
                format!(" {}+{}", lit(Action::P1Left), lit(Action::P1Right)),
                format!("  {}", lit(Action::P1Down)),
                format!(
                    "{} {} {}",
                    lit(Action::P1Button1),
                    lit(Action::P1Button2),
                    lit(Action::P1Button3)
                ),
                String::new(),
                "BONUS".into(),
                hud.bonus.as_deref().unwrap_or("--").into(),
            ]);
        }
        let max_chars = rect.width.saturating_sub(12) as usize / 8;
        let max_lines = rect.height.saturating_sub(12) as usize / 12;
        for (i, line) in lines.iter().take(max_lines).enumerate() {
            let clipped: String = line.chars().take(max_chars).collect();
            font.text(
                surface,
                rect.x.saturating_add(6),
                rect.y.saturating_add(6).saturating_add(i as i32 * 12),
                &clipped,
                0xffe0e0ff,
                false,
            );
        }
    }
}
