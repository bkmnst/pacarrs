//! Host-only visibility policy. Board initialization and sound still run normally.
use ncv2_core::system::{Machine, global, tasks};
#[derive(Debug)]
pub struct Presentation {
    booting: bool,
    round: bool,
    ready: bool,
}
impl Default for Presentation {
    fn default() -> Self {
        Self {
            booting: true,
            round: false,
            ready: false,
        }
    }
}
impl Presentation {
    #[cfg(feature = "sdl3")]
    pub fn wait_for_round(&mut self) {
        self.round = true;
        self.ready = false;
    }
    pub fn ready(&self) -> bool {
        self.ready
    }
    pub fn update(&mut self, m: &Machine, skip_intro: bool, hidden_intro: bool, round_ready: bool) {
        let was_waiting = self.booting || self.round;
        let instructions = skip_intro
            && (hidden_intro
                || (0..tasks::BLOCK_COUNT).any(|i| {
                    let t = tasks::BLOCKS + i * tasks::BLOCK_SIZE;
                    m.ram.w(t + 2) != 0 && matches!(m.ram.l(t + 28), 0x3e396 | 0x3e960)
                }));
        if instructions {
            self.round = true;
        } else if round_ready {
            self.round = false;
        }
        let visible = m.ram.w(global(44)) != 0;
        if visible && (m.ram.w(0x406ee2) as i16) >= -2 {
            self.booting = false;
        }
        // Frame::run uploads video at VBlank before the scene handlers run.
        // Hold one more board frame after setup so the new palette/shadow,
        // rather than reset-time video state, reaches the display.
        self.ready = visible && !self.booting && !self.round && !instructions && !was_waiting;
    }
}
