//! Opt-in, deterministic gameplay soak. Writes private failures outside the repo.
//! Only cabinet input, validated operator settings and real host reset/practice
//! actions change state. Agents read RAM but never teleport or grant invincibility.
use super::*;
use ncv2_core::system::{Complete, Machine, tasks};
use ncv2_testkit::Rng;
use std::collections::{BTreeSet, HashMap};

const STAGES: [u16; 8] = [0, 1, 3, 7, 11, 15, 19, 23];

fn number(name: &str, default: u64) -> u64 {
    std::env::var(name).map_or(default, |s| s.parse().expect(name))
}

struct Trace {
    game: Complete<pacman_arrangement::Game>,
    counts: Vec<u64>,
    last: (u32, u32),
    captured: (u32, u32),
    probe: Option<u32>,
    before: Option<Machine>,
}
impl Tasks for Trace {
    fn run(&mut self, m: &mut Machine, h: u32, t: u32) {
        self.last = (h, t);
        if self.probe == Some(h) {
            self.before = Some(m.clone());
            self.captured = (h, t);
        }
        if let Some(count) = self.counts.get_mut((h / 2) as usize) {
            *count += 1;
        }
        self.game.run(m, h, t);
    }
    fn hook(&mut self, m: &mut Machine, h: u32) {
        self.game.hook(m, h);
    }
}

#[derive(Clone, Copy)]
struct Case {
    id: u64,
    seed: u64,
    frames: u64,
    render_every: u64,
    reset_every: u64,
    all_rounds: bool,
    replay: bool,
}
impl Case {
    fn stage_count(self) -> u64 {
        if self.all_rounds { 23 } else { 8 }
    }
    fn stage(self) -> u16 {
        self.stage_at(self.id)
    }
    fn stage_at(self, index: u64) -> u16 {
        if self.all_rounds {
            (index % 23 + 1) as u16
        } else {
            STAGES[index as usize % STAGES.len()]
        }
    }
    fn players(self) -> usize {
        1 + ((self.id / self.stage_count()) & 1) as usize
    }
    fn ahead(self) -> bool {
        (self.id / (self.stage_count() * 2)) & 1 != 0
    }
    fn realtime(self) -> bool {
        (self.id / (self.stage_count() * 4)) & 1 != 0
    }
    fn policy(self) -> u64 {
        self.id / (self.stage_count() * 8) % 4
    }
    fn save(self, dir: &Path) -> Result<()> {
        fs::write(
            dir.join("case.txt"),
            format!(
                "{} {} {} {} {} {}\n",
                self.id,
                self.seed,
                self.frames,
                self.render_every,
                self.reset_every,
                u8::from(self.all_rounds)
            ),
        )?;
        Ok(())
    }
    fn load(dir: &Path) -> Result<Self> {
        let text = fs::read_to_string(dir.join("case.txt"))?;
        let n: Vec<u64> = text
            .split_whitespace()
            .map(str::parse)
            .collect::<std::result::Result<_, _>>()?;
        ensure!((4..=6).contains(&n.len()), "invalid case metadata");
        Ok(Self {
            id: n[0],
            seed: n[1],
            frames: n[2],
            render_every: n[3],
            reset_every: n.get(4).copied().unwrap_or(6000),
            all_rounds: n.get(5).copied().unwrap_or(0) != 0,
            replay: true,
        })
    }
}

#[derive(Default)]
struct Agent {
    direction: usize,
    until: u64,
    last: (u16, u16),
    stuck: u32,
    visits: HashMap<(u16, u16), u16>,
}
impl Agent {
    fn input(&mut self, m: &Machine, player: usize, at: u64, policy: u64, rng: &mut Rng) -> u8 {
        let t = m.ram.l(0x406e78 + 4 * player as u32);
        if !(tasks::BLOCKS..tasks::BLOCKS + tasks::BLOCK_SIZE * tasks::BLOCK_COUNT).contains(&t) {
            return 0;
        }
        let y = m.ram.w(t + 32);
        let x = m.ram.w(t + 36);
        let cell = (y / 8, x / 8);
        self.stuck = if self.last == (y, x) {
            self.stuck + 1
        } else {
            0
        };
        self.last = (y, x);
        if at >= self.until || self.stuck > 12 {
            self.until = at + 6 + rng.below(35);
            let seen = self.visits.entry(cell).or_default();
            *seen = seen.saturating_add(1);
            self.direction = rng.below(4) as usize;
            if policy == 1 {
                // Prefer fresh neighbouring cells. Non-zero maze codes indicate
                // mapped terrain, but game collision logic alone decides passage.
                let mut candidates = Vec::new();
                for (direction, (dy, dx)) in [(8i16, 0i16), (-8, 0), (0, -8), (0, 8)]
                    .into_iter()
                    .enumerate()
                {
                    let ny = y.wrapping_add_signed(dy);
                    let nx = x.wrapping_add_signed(dx);
                    let index = (-i32::from(nx as i16) & !7) * 4 + i32::from((ny >> 3) & 31);
                    let mapped =
                        (0..1216).contains(&index) && m.ram.b(0x407012 + index as u32) != 0;
                    let visits = self.visits.get(&(ny / 8, nx / 8)).copied().unwrap_or(0);
                    candidates.push((
                        u32::from(visits) * 16 + u32::from(!mapped) * 10000 + rng.below(12) as u32,
                        direction,
                    ));
                }
                self.direction = candidates.into_iter().min().unwrap().1;
            } else if policy == 2 {
                let ghost = m.ram.l(0x406e88);
                if (tasks::BLOCKS..tasks::BLOCKS + tasks::BLOCK_SIZE * tasks::BLOCK_COUNT)
                    .contains(&ghost)
                {
                    let dy = m.ram.w(ghost + 32).wrapping_sub(y) as i16;
                    let dx = m.ram.w(ghost + 36).wrapping_sub(x) as i16;
                    self.direction = if dy.unsigned_abs() > dx.unsigned_abs() {
                        if dy > 0 { 0 } else { 1 }
                    } else if dx > 0 {
                        3
                    } else {
                        2
                    };
                }
            }
        }
        let direction = if policy == 3 && at % 600 < 240 {
            0
        } else {
            [1, 2, 4, 8][self.direction]
        };
        // Pulse all three game buttons, including short and long holds.
        direction
            | if at % 89 < 13 { 16 } else { 0 }
            | if at % 127 < 23 { 32 } else { 0 }
            | if at % 251 < 3 { 64 } else { 0 }
    }
}

#[derive(Default)]
struct Totals {
    frames: u64,
    rendered: u64,
    speculative: u64,
    active: [u64; 2],
    positions: BTreeSet<(u16, u16, u16)>,
    rounds: BTreeSet<u16>,
    phases: BTreeSet<u16>,
    transitions: u64,
    deaths: u64,
    reset_actions: u64,
    max_tasks: u16,
    handlers: BTreeSet<u32>,
}
impl Totals {
    fn text(&self) -> String {
        format!(
            "frames={} rendered={} speculative={} active={:?} cells={} rounds={:?} phases={:?} phase_changes={} death_entries={} host_resets={} max_tasks={} handlers={}\n",
            self.frames,
            self.rendered,
            self.speculative,
            self.active,
            self.positions.len(),
            self.rounds,
            self.phases,
            self.transitions,
            self.deaths,
            self.reset_actions,
            self.max_tasks,
            self.handlers.len()
        )
    }
    fn merge(&mut self, other: Self) {
        self.frames += other.frames;
        self.rendered += other.rendered;
        self.speculative += other.speculative;
        for i in 0..2 {
            self.active[i] += other.active[i];
        }
        self.positions.extend(other.positions);
        self.rounds.extend(other.rounds);
        self.phases.extend(other.phases);
        self.transitions += other.transitions;
        self.deaths += other.deaths;
        self.reset_actions += other.reset_actions;
        self.max_tasks = self.max_tasks.max(other.max_tasks);
        self.handlers.extend(other.handlers);
    }
}

fn reset(s: &mut Session, roms: &RomSet, stage: u16) -> Result<()> {
    if stage != 0 {
        s.practice = true;
    }
    s.restart(roms)?;
    if stage != 0 {
        s.enhancements.stage = Some(stage);
        s.presentation.wait_for_round();
    }
    Ok(())
}
fn save_probe(dir: &Path, trace: &Trace) -> Result<()> {
    if let Some(m) = &trace.before {
        fs::write(dir.join("probe.ram"), m.ram.image())?;
        fs::write(dir.join("probe.vdp"), m.vdp.snapshot())?;
        fs::write(dir.join("probe.eeprom"), m.eeprom.as_slice())?;
        let mut registers = Vec::new();
        for value in m.residue.d.into_iter().chain(m.residue.a) {
            registers.extend_from_slice(&value.to_le_bytes());
        }
        registers.push(m.gfx_bank);
        fs::write(dir.join("probe.regs"), registers)?;
        fs::write(
            dir.join("probe.txt"),
            format!(
                "{:x} {:x}\n{:?}\n",
                trace.captured.0,
                trace.captured.1,
                &m.ram.image()[(trace.captured.1 - 0x400000) as usize
                    ..(trace.captured.1 - 0x400000 + 128) as usize]
            ),
        )?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Action {
    Stage(u16),
    RunAhead(bool),
}
impl Action {
    fn scheduled(case: Case, at: u64) -> Vec<Self> {
        let mut actions = Vec::new();
        if case.reset_every > 0 && at % case.reset_every == 1 && at > 1 {
            actions.push(Self::Stage(if (at / case.reset_every) % 2 == 0 {
                case.stage_at(case.id + case.stage_count() / 2)
            } else {
                0
            }));
        }
        if at % 5000 == 0 {
            actions.push(Self::RunAhead(case.ahead() ^ ((at / 5000) % 2 != 0)));
        }
        actions
    }
    fn text(self, at: u64) -> String {
        match self {
            Self::Stage(stage) => format!("{at} stage {stage}\n"),
            Self::RunAhead(on) => format!("{at} run_ahead {on}\n"),
        }
    }
    fn load(dir: &Path) -> Result<std::collections::BTreeMap<u64, Vec<Self>>> {
        let mut actions = std::collections::BTreeMap::<_, Vec<_>>::new();
        for line in fs::read_to_string(dir.join("actions.txt"))?.lines() {
            let fields: Vec<_> = line.split_whitespace().collect();
            ensure!(fields.len() == 3, "invalid action: {line}");
            let at = fields[0].parse::<u64>()?;
            let action = match fields[1] {
                "stage" => Self::Stage(fields[2].parse()?),
                "run_ahead" => Self::RunAhead(fields[2].parse()?),
                _ => bail!("invalid action: {line}"),
            };
            actions.entry(at).or_default().push(action);
        }
        Ok(actions)
    }
}

fn run_case(roms: &RomSet, case: Case, dir: &Path) -> Result<Totals> {
    fs::create_dir_all(dir)?;
    let replay = if case.replay {
        Some(read_script(&dir.join("crash.inputs"), case.frames)?)
    } else {
        None
    };
    let initial = if case.replay {
        Some(read_eeprom(&dir.join("crash.inputs.eeprom"))?.context("replay EEPROM missing")?)
    } else {
        None
    };
    let mut s = super::enhancement_tests::session(roms);
    // Operator DIP values are validated and expanded by the real reset path.
    if let Some(image) = initial {
        // The recorded image precedes reset(). Do not boot it twice: boot
        // updates EEPROM bookkeeping as well as rebuilding the machine.
        *s.core.machine_mut().eeprom = image;
    } else {
        for (offset, value) in [
            (0x4c, (case.id % 3) as u16),
            (0x4e, (case.id % 5) as u16),
            (0x50, ((case.id / 3) % 3) as u16),
        ] {
            ncv2_osd::EepromChange { offset, value }
                .apply(s.core.machine_mut().eeprom.as_mut())
                .map_err(|e| anyhow!("DIP: {e:?}"))?;
        }
        s.restart(roms)?;
    }
    s.boot_eeprom = *s.core.eeprom();
    s.committed_eeprom = *s.core.eeprom();
    s.settings.run_ahead = case.ahead();
    s.settings.fix_ghost_names = case.id % 3 != 0;
    s.settings.skip_intro = case.id % 2 == 0;
    s.settings.audio_pitch = if case.id % 2 == 0 {
        ncv2_audio::AudioPitch::Arcade
    } else {
        ncv2_audio::AudioPitch::ConsoleGba
    };
    s.crash_directory = dir.to_owned();
    reset(&mut s, roms, case.stage())?;
    let probe = std::env::var("NCV2_SOAK_PROBE")
        .ok()
        .map(|v| u32::from_str_radix(v.trim_start_matches("0x"), 16).unwrap());
    let mut trace = Trace {
        game: Complete(pacman_arrangement::Game::new(roms)?),
        counts: vec![0; 0x80000],
        last: (0, 0),
        captured: (0, 0),
        probe,
        before: None,
    };
    let mut engine = if case.realtime() {
        s.core.take_realtime_audio(48000.0)
    } else {
        None
    };
    let mut audio_phase = 0u64;
    let mut audio = vec![0; 2048];
    let mut rng = Rng(case.seed);
    let mut agents = [Agent::default(), Agent::default()];
    let mut held = Controls::default();
    let mut totals = Totals::default();
    let mut previous_phase = 0;
    let replay_actions = case.replay.then(|| Action::load(dir)).transpose()?;
    let mut actions = String::new();
    let mut practice_image = s.practice.then_some(s.committed_eeprom);
    let mut pixels = vec![0u32; 288 * 224];
    for at in 1..=case.frames {
        let scheduled = if let Some(recorded) = &replay_actions {
            recorded.get(&at).cloned().unwrap_or_default()
        } else {
            Action::scheduled(case, at)
        };
        for action in scheduled {
            actions.push_str(&action.text(at));
            match action {
                Action::Stage(stage) => {
                    if stage != 0 && practice_image.is_none() {
                        practice_image = Some(s.committed_eeprom);
                    }
                    reset(&mut s, roms, stage)?;
                    engine = if case.realtime() {
                        s.core.take_realtime_audio(48000.0)
                    } else {
                        None
                    };
                    agents = [Agent::default(), Agent::default()];
                    totals.reset_actions += 1;
                }
                Action::RunAhead(on) => s.settings.run_ahead = on,
            }
        }
        let before = &s.core.machine().ram;
        let stage = before.w(0x406ee4);
        let phase = before.w(0x406ee2);
        let mut controls = Controls::default();
        if let Some(rows) = &replay {
            if let Some(c) = rows.get(&at) {
                held = *c;
            }
            controls = held;
        } else {
            for player in 0..case.players() {
                controls.held[player] =
                    agents[player].input(s.core.machine(), player, at, case.policy(), &mut rng);
                let active = before.b(0x406eec + player as u32) != 0;
                if !active && at % 30 == 0 {
                    controls.held[player] |= 128;
                }
                if !active && at % 40 == 0 {
                    controls.coins |= 1 << player;
                }
            }
        }
        let result = panic::catch_unwind(AssertUnwindSafe(|| -> Result<()> {
            let clocks = s.step(&mut trace, controls, roms)?;
            if let Some(engine) = &mut engine {
                audio_phase += clocks * 48000;
                let samples = (audio_phase / 6_144_000) as usize * 2;
                audio_phase %= 6_144_000;
                audio.resize(samples, 0);
                engine.fill_interleaved(&mut audio);
            } else {
                drop(s.core.drain_audio());
            }
            if at % case.render_every == 0 {
                let options = s.live_enhancements.then_some(&s.enhancements);
                s.core.render_native_with_policy(
                    roms,
                    ncv2_graphics::PixelFormat::Argb8888,
                    &mut pixels,
                    s.settings.run_ahead,
                    options,
                )?;
                totals.rendered += 1;
                totals.speculative += u64::from(s.settings.run_ahead);
            }
            Ok(())
        }))
        .map_err(|p| anyhow!("{}", panic_message(&*p).unwrap_or("unknown panic")))
        .and_then(|r| r);
        if let Err(error) = result {
            Case { frames: at, ..case }.save(dir)?;
            fs::write(dir.join("actions.txt"), actions)?;
            fs::write(
                dir.join("failure.txt"),
                format!(
                    "case={} at={at} stage={stage} phase={phase} handler={:x} task={:x}\n{error:#}\n",
                    case.id, trace.last.0, trace.last.1
                ),
            )?;
            s.save_crash(&error)?;
            save_probe(dir, &trace)?;
            return Err(anyhow!(
                "case {} frame {at}, handler {:x}: {error:#}; report {}",
                case.id,
                trace.last.0,
                dir.display()
            ));
        }
        totals.frames += 1;
        totals.rounds.insert(stage);
        totals.phases.insert(phase);
        totals.transitions += u64::from(phase != previous_phase);
        previous_phase = phase;
        let ram = &s.core.machine().ram;
        totals.max_tasks = totals.max_tasks.max(ram.w(tasks::vars::LIVE));
        for player in 0..case.players() {
            let t = ram.l(0x406e78 + player as u32 * 4);
            if (tasks::BLOCKS..tasks::BLOCKS + tasks::BLOCK_SIZE * tasks::BLOCK_COUNT).contains(&t)
            {
                totals.active[player] += 1;
                totals
                    .positions
                    .insert((stage, ram.w(t + 32) / 8, ram.w(t + 36) / 8));
            }
        }
    }
    ensure!(totals.active[0] > 0, "case {} never played", case.id);
    if let Some(image) = practice_image {
        ensure!(s.committed_eeprom == image, "practice changed saved EEPROM");
    }
    totals.deaths = trace.counts[0x93a26 / 2];
    for (i, &count) in trace.counts.iter().enumerate() {
        if count > 0 {
            totals.handlers.insert(i as u32 * 2);
        }
    }
    save_probe(dir, &trace)?;
    fs::write(dir.join("passed.txt"), totals.text())?;
    fs::write(
        dir.join("handlers.txt"),
        totals
            .handlers
            .iter()
            .map(|h| format!("{h:x}\n"))
            .collect::<String>(),
    )?;
    Ok(totals)
}

#[test]
fn recorded_gameplay_soak() -> Result<()> {
    if std::env::var_os("NCV2_SOAK").is_none() {
        return Ok(());
    }
    let roms = ncv2_testkit::roms().context("soak requires local ROMs")?;
    if let Some(replay) = std::env::var_os("NCV2_SOAK_REPLAY") {
        let dir = PathBuf::from(replay);
        let case = Case::load(&dir)?;
        let totals = run_case(&roms, case, &dir)?;
        eprintln!("replay PASS {}", totals.text());
        return Ok(());
    }
    let root = std::env::var_os("NCV2_SOAK_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("pacarrs-soak"));
    fs::create_dir_all(&root)?;
    let frames = number("NCV2_SOAK_FRAMES", 12000);
    let all_rounds = std::env::var_os("NCV2_SOAK_ALL_ROUNDS").is_some();
    let cases = number("NCV2_SOAK_CASES", if all_rounds { 736 } else { 256 });
    let shard = number("NCV2_SOAK_SHARD", 0);
    let shards = number("NCV2_SOAK_SHARDS", 1);
    let stride = number("NCV2_SOAK_RENDER_EVERY", 16);
    let reset_every = number("NCV2_SOAK_RESET_EVERY", 6000);
    ensure!(
        stride > 0 && shards > 0 && shard < shards,
        "invalid soak parameters"
    );
    let only = std::env::var("NCV2_SOAK_CASE")
        .ok()
        .map(|s| s.parse::<u64>().unwrap());
    let mut totals = Totals::default();
    let mut failures = Vec::new();
    let started = std::time::Instant::now();
    ensure!(
        only.is_none_or(|id| id < cases),
        "case outside configured matrix"
    );
    ensure!(frames > 0 && cases > 0, "empty soak");
    for id in 0..cases {
        if only.is_some_and(|v| v != id) || id % shards != shard {
            continue;
        }
        let case = Case {
            id,
            seed: 0x70616361727273u64.wrapping_add(id * 7919),
            frames,
            render_every: stride,
            reset_every,
            all_rounds,
            replay: false,
        };
        let dir = root.join(format!("case-{id:04}"));
        match run_case(&roms, case, &dir) {
            Ok(result) => {
                eprintln!(
                    "PASS case={id} stage={} players={} policy={} rt={} {:.1}s {}",
                    case.stage(),
                    case.players(),
                    case.policy(),
                    case.realtime(),
                    started.elapsed().as_secs_f64(),
                    result.text().trim()
                );
                totals.merge(result);
            }
            Err(error) => {
                eprintln!("FAIL {error:#}");
                failures.push(format!("{error:#}"));
            }
        }
        fs::write(
            root.join(format!("summary-{shard}.txt")),
            format!(
                "{}failures={}\n{}\n",
                totals.text(),
                failures.len(),
                failures.join("\n")
            ),
        )?;
        if failures.len() >= 8 {
            break;
        }
    }
    ensure!(
        failures.is_empty(),
        "{} soak failures; reports at {}",
        failures.len(),
        root.display()
    );
    Ok(())
}
