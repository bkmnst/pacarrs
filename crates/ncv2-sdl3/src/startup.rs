//! Desktop setup and fatal diagnostics, available before a game exists.
use anyhow::{Result, anyhow};
use sdl3::{event::Event, keyboard::Scancode, pixels::Color};
use std::path::PathBuf;

/// Wait for a dropped file; validation failures remain visible until retry.
pub fn request_rom<T>(
    title: &str,
    mut validate: impl FnMut(PathBuf) -> Result<T>,
) -> Result<Option<T>> {
    let sdl = sdl3::init().map_err(|e| anyhow!("{e}"))?;
    let video = sdl.video().map_err(|e| anyhow!("{e}"))?;
    let window = video.window(title, 720, 420).position_centered().build()?;
    let mut canvas = sdl3::render::create_renderer(window, None)?;
    let mut events = sdl.event_pump().map_err(|e| anyhow!("{e}"))?;
    let mut error = String::new();
    loop {
        for event in events.poll_iter() {
            match event {
                Event::Quit { .. }
                | Event::KeyDown {
                    scancode: Some(Scancode::Q | Scancode::Escape),
                    ..
                } => return Ok(None),
                Event::DropFile { filename, .. } => match validate(filename.into()) {
                    Ok(value) => return Ok(Some(value)),
                    Err(reason) => error = format!("{reason:#}"),
                },
                _ => {}
            }
        }
        canvas.set_draw_color(Color::RGB(16, 20, 32));
        canvas.clear();
        canvas.set_draw_color(Color::RGB(255, 220, 70));
        canvas.draw_debug_text("PAC-MAN ARRANGEMENT", (32.0, 40.0))?;
        canvas.set_draw_color(Color::RGB(235, 238, 245));
        canvas.draw_debug_text("DROP ncv2.zip HERE (or press Q/Esc to quit)", (32.0, 88.0))?;
        canvas.draw_debug_text(
            "Use your own Namco Classic Collection Vol. 2 ROM set.",
            (32.0, 120.0),
        )?;
        canvas.set_draw_color(Color::RGB(255, 150, 140));
        // Debug text is ASCII; wrap long validation reports inside the window.
        let text: String = error
            .chars()
            .map(|c| if c.is_ascii_graphic() { c } else { ' ' })
            .collect();
        for (row, chunk) in text.as_bytes().chunks(80).take(22).enumerate() {
            canvas.draw_debug_text(
                std::str::from_utf8(chunk)?,
                (32.0, 160.0 + row as f32 * 10.0),
            )?;
        }
        canvas.present();
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
}

/// Keep fatal errors visible when launched without a terminal.
pub fn show_fatal(title: &str, message: &str) {
    if let Err(error) = sdl3::messagebox::show_simple_message_box(
        sdl3::messagebox::MessageBoxFlag::ERROR,
        title,
        message,
        None,
    ) {
        eprintln!("cannot display error dialog: {error}");
    }
}
