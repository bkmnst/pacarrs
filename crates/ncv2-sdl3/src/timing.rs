//! Host presentation can run slower or faster than the game's frame clock.
use std::time::{Duration, Instant};

const MAX_CATCH_UP: u32 = 4;

#[derive(Debug)]
pub(crate) struct FrameClock {
    next: Instant,
    period: Duration,
}
impl FrameClock {
    pub fn new(now: Instant) -> Self {
        Self {
            next: now,
            // Bootstrap only; the first completed step supplies board timing.
            period: Duration::from_secs_f64(1.0 / 60.0),
        }
    }
    /// Replace the time provisionally reserved by `steps_due` with the
    /// completed board time, including every step in a catch-up batch.
    pub fn complete_steps(&mut self, elapsed: Duration, steps: u32) {
        assert!(steps > 0 && !elapsed.is_zero());
        let reserved = self.period * steps;
        if elapsed >= reserved {
            self.next += elapsed - reserved;
        } else {
            self.next -= reserved - elapsed;
        }
        self.period = elapsed / steps;
    }
    pub fn rate(&self) -> f64 {
        1.0 / self.period.as_secs_f64()
    }
    pub fn reset(&mut self, now: Instant) {
        self.next = now;
    }
    pub fn pause(&mut self, now: Instant) {
        self.next = now + self.period;
    }
    pub fn steps_due(&mut self, now: Instant) -> u32 {
        // Nanosecond rounding and host wake-up jitter must not turn an
        // on-time refresh into a skipped update. Keep this far below a frame.
        let threshold = now + Duration::from_micros(50);
        if threshold < self.next {
            return 0;
        }
        let steps = ((threshold - self.next).as_nanos() / self.period.as_nanos() + 1)
            .min(u128::from(MAX_CATCH_UP)) as u32;
        self.next += self.period * steps;
        // Do not replay seconds of stale host time after a modal OS operation
        // or sleep. Every scheduled game step itself still runs in full.
        if self.next <= now {
            self.next = now + self.period;
        }
        steps
    }
    /// VSync owns pacing while the visible game runs. In particular, an
    /// early iteration with zero game steps must still present the old frame
    /// instead of adding a second host timer before the next refresh.
    pub fn sleep_delay(&self, vsync: bool, paused: bool, now: Instant) -> Option<Duration> {
        if vsync && !paused {
            return None;
        }
        let delay = self.delay(now);
        (!delay.is_zero()).then_some(delay)
    }
    /// Coarse sleep followed by a short precise tail only for active,
    /// non-VSync playback. Paused windows do not need to burn CPU spinning.
    pub fn wait(&self, vsync: bool, paused: bool) {
        let Some(delay) = self.sleep_delay(vsync, paused, Instant::now()) else {
            return;
        };
        if paused {
            std::thread::sleep(delay);
            return;
        }
        std::thread::sleep(delay.saturating_sub(Duration::from_micros(200)));
        while Instant::now() < self.next {
            std::hint::spin_loop();
        }
    }
    pub fn delay(&self, now: Instant) -> Duration {
        self.next.saturating_duration_since(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn early_vsync_frame_has_no_host_sleep_but_off_and_paused_frames_do() {
        let start = Instant::now();
        let mut clock = FrameClock::new(start);
        assert_eq!(clock.steps_due(start), 1);
        let early = start + Duration::from_millis(1);
        assert_eq!(clock.steps_due(early), 0);
        assert_eq!(clock.sleep_delay(true, false, early), None);
        assert!(clock.sleep_delay(false, false, early).unwrap() > Duration::ZERO);
        assert!(clock.sleep_delay(true, true, early).unwrap() > Duration::ZERO);
    }
    #[test]
    fn thirty_sixty_and_one_twenty_hz_presents_keep_game_speed() {
        let start = Instant::now();
        for hz in [30, 60, 120] {
            let mut clock = FrameClock::new(start);
            clock.steps_due(start); // Initial frame, before the timed interval.
            let mut steps = 0;
            for present in 1..=hz * 10 {
                steps += clock
                    .steps_due(start + Duration::from_secs_f64(f64::from(present) / f64::from(hz)));
            }
            assert_eq!(steps, 600, "presentation rate {hz}");
        }
    }
    #[test]
    fn pause_and_long_stalls_do_not_cause_catch_up_storms() {
        let start = Instant::now();
        let mut clock = FrameClock::new(start);
        assert_eq!(clock.steps_due(start), 1);
        let later = start + Duration::from_secs(5);
        assert_eq!(clock.steps_due(later), MAX_CATCH_UP);
        assert_eq!(clock.steps_due(later), 0);
        clock.pause(later);
        assert_eq!(clock.steps_due(later), 0);
        clock.reset(later);
        assert_eq!(clock.steps_due(later), 1);
    }
    #[test]
    fn board_duration_replaces_bootstrap_and_accounts_for_catch_up() {
        let start = Instant::now();
        let period = Duration::from_secs_f64(384.0 * 264.0 / 6_144_000.0);
        for hz in [30, 60, 120] {
            let mut clock = FrameClock::new(start);
            let mut total = 0;
            for present in 0..=hz * 60 {
                let now = start + Duration::from_secs_f64(f64::from(present) / f64::from(hz));
                let steps = clock.steps_due(now);
                if steps > 0 {
                    clock.complete_steps(period * steps, steps);
                    total += steps;
                }
            }
            let expected = 60.0 / period.as_secs_f64();
            assert!((f64::from(total) - expected).abs() <= 1.0, "{hz}: {total}");
            assert!((clock.rate() - 1.0 / period.as_secs_f64()).abs() < 0.00001);
            assert!(clock.delay(start + Duration::from_secs(60)) <= period);
        }
    }
}
