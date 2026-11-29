//! Opt-in timing and PCM counters. No filesystem work while disabled.
use ncv2_audio::playback::PlaybackStats;
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Sample {
    pub steps: u32,
    pub output_wait: Duration,
    pub step: Duration,
    pub upload: Duration,
    pub present: Duration,
    pub frame: Duration,
    pub interval: Duration,
    pub late: u32,
    pub audio: PlaybackStats,
}
pub(crate) struct Diagnostics {
    file: BufWriter<File>,
    start: Instant,
    since: Instant,
    count: u32,
    sums: Sample,
    max_frame: Duration,
    max_interval: Duration,
    size: (u32, u32),
    vsync: bool,
    game_hz: f64,
}
impl Diagnostics {
    pub fn open(
        path: &Path,
        renderer: &str,
        vsync: bool,
        game_hz: f64,
        audio: &str,
    ) -> std::io::Result<Self> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let mut file = BufWriter::new(File::create(path)?);
        let profile = if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        };
        let audio_enabled = audio != "disabled";
        writeln!(
            file,
            "# build={}, profile={profile}, renderer={renderer}, vsync={vsync}, game_hz={game_hz:.5}, audio={audio_enabled}, audio_backend={audio}",
            option_env!("GITHUB_SHA").unwrap_or("local")
        )?;
        writeln!(
            file,
            "elapsed_s,width,height,presents,game_steps,step_ms,render_upload_ms,present_ms,frame_ms,max_frame_ms,sample_s,vsync,frame_interval_ms,max_interval_ms,late_frames,audio_queue_ms,audio_underruns,audio_drops,audio_input_peak,audio_output_peak,audio_input_fullscale,audio_output_fullscale,output_wait_ms"
        )?;
        file.flush()?;
        let now = Instant::now();
        Ok(Self {
            file,
            start: now,
            since: now,
            count: 0,
            sums: Sample::default(),
            max_frame: Duration::ZERO,
            max_interval: Duration::ZERO,
            size: (0, 0),
            vsync,
            game_hz,
        })
    }
    pub fn change_game_rate(&mut self, game_hz: f64) -> std::io::Result<()> {
        if (game_hz - self.game_hz).abs() < 0.0001 {
            return Ok(());
        }
        let now = Instant::now();
        self.flush(now)?;
        writeln!(
            self.file,
            "# game_hz={game_hz:.5} at elapsed_s={:.3}",
            now.duration_since(self.start).as_secs_f64()
        )?;
        self.file.flush()?;
        self.game_hz = game_hz;
        Ok(())
    }
    pub fn change_vsync(&mut self, vsync: bool) -> std::io::Result<()> {
        let now = Instant::now();
        self.flush(now)?;
        writeln!(
            self.file,
            "# vsync={} at elapsed_s={:.3}",
            u8::from(vsync),
            now.duration_since(self.start).as_secs_f64()
        )?;
        self.file.flush()?;
        self.vsync = vsync;
        self.since = now;
        Ok(())
    }
    pub fn record(
        &mut self,
        now: Instant,
        size: (u32, u32),
        sample: Sample,
    ) -> std::io::Result<()> {
        self.count += 1;
        self.size = size;
        self.sums.steps += sample.steps;
        self.sums.output_wait += sample.output_wait;
        self.sums.step += sample.step;
        self.sums.upload += sample.upload;
        self.sums.present += sample.present;
        self.sums.frame += sample.frame;
        self.sums.interval += sample.interval;
        self.sums.late += sample.late;
        self.sums.audio = sample.audio;
        self.max_frame = self.max_frame.max(sample.frame);
        self.max_interval = self.max_interval.max(sample.interval);
        if now.duration_since(self.since) >= Duration::from_secs(2) {
            self.flush(now)?;
        }
        Ok(())
    }
    pub fn flush(&mut self, now: Instant) -> std::io::Result<()> {
        if self.count == 0 {
            return Ok(());
        }
        let ms = |d: Duration| d.as_secs_f64() * 1000.0 / f64::from(self.count);
        let a = self.sums.audio;
        writeln!(
            self.file,
            "{:.3},{},{},{},{},{:.4},{:.4},{:.4},{:.4},{:.4},{:.6},{},{:.4},{:.4},{},{:.3},{},{},{},{},{},{},{:.4}",
            now.saturating_duration_since(self.start).as_secs_f64(),
            self.size.0,
            self.size.1,
            self.count,
            self.sums.steps,
            ms(self.sums.step),
            ms(self.sums.upload),
            ms(self.sums.present),
            ms(self.sums.frame),
            self.max_frame.as_secs_f64() * 1000.0,
            now.saturating_duration_since(self.since).as_secs_f64(),
            u8::from(self.vsync),
            ms(self.sums.interval),
            self.max_interval.as_secs_f64() * 1000.0,
            self.sums.late,
            a.queued_frames as f64 / 85_333.0 * 1000.0,
            a.underruns,
            a.dropped_frames,
            a.input_peak,
            a.output_peak,
            a.input_full_scale_samples,
            a.output_full_scale_samples,
            ms(self.sums.output_wait)
        )?;
        self.file.flush()?;
        self.since = now;
        self.count = 0;
        self.sums = Sample::default();
        self.max_frame = Duration::ZERO;
        self.max_interval = Duration::ZERO;
        Ok(())
    }
}
impl Drop for Diagnostics {
    fn drop(&mut self) {
        let _ = self.flush(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn short_modes_and_final_partial_interval_are_saved() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("ncv2-perf-{}-{stamp}.csv", std::process::id()));
        let mut log = Diagnostics::open(&path, "test", true, 60.0, "disabled").unwrap();
        log.record(
            Instant::now(),
            (672, 864),
            Sample {
                steps: 1,
                output_wait: Duration::from_millis(3),
                ..Sample::default()
            },
        )
        .unwrap();
        log.change_vsync(false).unwrap();
        log.record(
            Instant::now(),
            (1470, 891),
            Sample {
                steps: 2,
                ..Sample::default()
            },
        )
        .unwrap();
        drop(log);
        let contents = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let mut lines = contents.lines().filter(|s| !s.starts_with('#'));
        let header: Vec<_> = lines.next().unwrap().split(',').collect();
        let mode = header.iter().position(|&s| s == "vsync").unwrap();
        let steps = header.iter().position(|&s| s == "game_steps").unwrap();
        let rows: Vec<Vec<_>> = lines.map(|s| s.split(',').collect()).collect();
        assert_eq!(rows.len(), 2);
        let wait = header.iter().position(|&s| s == "output_wait_ms").unwrap();
        assert_eq!(rows[0][wait], "3.0000");
        assert_eq!(rows[1][wait], "0.0000");
        assert_eq!((rows[0][mode], rows[0][steps]), ("1", "1"));
        assert_eq!((rows[1][mode], rows[1][steps]), ("0", "2"));
    }
}
