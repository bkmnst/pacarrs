use ncv2_core::system::{Complete, frame};
use ncv2_graphics::{Frame, PixelFormat, render_screen};
use ncv2_input::{Action, CabinetInputs};
use pacman_arrangement::{Game, PacmanArrangementCore, boot, core_api::input::InputMailbox};

#[test]
fn core_preserves_legacy_frame_video_eeprom_and_raw_pcm() {
    let Some(roms) = ncv2_testkit::roms() else {
        return;
    };
    let mut legacy = boot::boot_with_sound(&roms, None).unwrap();
    legacy.set_sound_strict(false);
    let mut core = PacmanArrangementCore::new(&roms, None, None).unwrap();
    let mut tasks = Complete(Game::new(&roms).unwrap());
    let mut mailbox = InputMailbox::default();
    let mut pixels = vec![0; 288 * 224];
    for at in 0..120 {
        let mut inputs = CabinetInputs::default();
        inputs.set(Action::Coin1, at == 10);
        inputs.set(Action::P1Start, at == 20);
        inputs.set(Action::P1Left, at > 30);
        mailbox.controls = inputs.into();
        frame::run(&mut legacy, &mut tasks, &mut mailbox).unwrap();
        boot::resume_attract(&mut legacy, &roms).unwrap();
        let step = core.step(inputs, &roms).unwrap();
        assert_eq!(step.pixel_clocks, frame::pixel_clocks(&legacy));
        assert_eq!(step.halt, legacy.halt);
        assert_eq!(core.eeprom(), &*legacy.eeprom);
        assert_eq!(
            core.drain_audio(),
            legacy.drain_audio(),
            "PCM at frame {at}"
        );
        core.render_native(&roms, PixelFormat::Xrgb8888, &mut pixels);
        let native = Frame {
            width: 288,
            height: 224,
            pixels: pixels.clone(),
        };
        let state = legacy.vdp.display_state(legacy.gfx_bank);
        assert_eq!(
            native.rotate_cw(),
            render_screen(&state, &roms.graphics).0,
            "video at frame {at}"
        );
    }
}

#[test]
fn realtime_audio_keeps_running_during_video_stalls_and_keeps_boot_phase() {
    use ncv2_audio::{ND1_SAMPLE_RATE, shared};
    let Some(roms) = ncv2_testkit::roms() else {
        return;
    };
    let mut core = PacmanArrangementCore::new(&roms, None, None).unwrap();
    // The default synchronous boot has completed its reset exchanges.
    assert_eq!(core.machine().ram.w(0x400000 + u32::from(shared::RESET)), 0);
    let mut engine = core.take_realtime_audio(48_000.0).unwrap();
    let control = engine.control();
    assert!(core.machine().sound.is_none());
    assert!(core.machine().realtime_sound.is_some());
    assert!(core.take_realtime_audio(48_000.0).is_none());
    let mut out = [0; 1600];
    // Host runs at 60 Hz; omit all video steps for a full second out of every
    // two. Audio still generates exactly one second of PCM per 48,000 frames.
    for host_frame in 0..3600 {
        if host_frame % 120 < 60 {
            core.step(CabinetInputs::default(), &roms).unwrap();
            assert!(core.drain_audio().is_empty());
        }
        engine.fill_interleaved(&mut out);
    }
    let expected = 60.0 * ND1_SAMPLE_RATE;
    assert!((control.generated_frames() as f64 - expected).abs() < 3.0);
    let stats = control.stats();
    assert_eq!(stats.underruns, 0);
    assert_eq!(stats.dropped_frames, 0);
    assert_eq!(stats.queued_frames, 0);
    // Real native reset path queues a barrier; only the audio device clears it.
    ncv2_core::system::credits::reset_machine_sound(core.machine_mut());
    assert_eq!(
        core.machine().ram.w(0x400000 + u32::from(shared::RESET)),
        shared::RESET_REQUEST
    );
    core.machine_mut().exchange_realtime_sound();
    engine.fill_interleaved(&mut out);
    core.machine_mut().exchange_realtime_sound();
    assert_eq!(core.machine().ram.w(0x400000 + u32::from(shared::RESET)), 0);
}
