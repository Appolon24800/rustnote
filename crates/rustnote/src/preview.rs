//! Rendering without a window, for screenshots and regression tests.
//!
//! A custom Slint platform drives one window over the software renderer with
//! a clock the caller controls. Animations advance by virtual time, so
//! captures do not depend on the machine's speed.

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use slint::platform::software_renderer::{Rgb565Pixel, SoftwareRenderer};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint::{ComponentHandle, PhysicalSize};

use crate::ui::App;

/// One captured frame.
#[derive(Debug, Clone)]
pub struct Shot {
    /// File name without extension.
    pub name: String,
    /// Virtual time in milliseconds to let animations finish first.
    pub settle_ms: u64,
    /// Logical window size.
    pub width: u32,
    pub height: u32,
}

impl Shot {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            settle_ms: 400,
            width: 412,
            height: 915,
        }
    }
}

struct HeadlessPlatform {
    window: Rc<slint::Window>,
    now: Rc<Cell<Duration>>,
}

impl Platform for HeadlessPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.now.get()
    }
}

/// A UI instance rendered in memory.
pub struct Headless {
    ui: App,
    window: Rc<slint::Window>,
    renderer: Rc<RefCell<SoftwareRenderer>>,
    now: Rc<Cell<Duration>>,
    scale_factor: f32,
}

impl Headless {
    /// `scale_factor` 2 gives 824 x 1830 pixels for a 412 x 915 window.
    pub fn new(scale_factor: f32) -> Result<Self, PlatformError> {
        let window = Rc::new(slint::Window::new());
        let renderer = Rc::new(RefCell::new(SoftwareRenderer::new()));
        let now = Rc::new(Cell::new(Duration::ZERO));
        slint::platform::set_platform(Box::new(HeadlessPlatform {
            window: window.clone(),
            now: now.clone(),
        }))?;
        let ui = App::new()?;
        window.set_scale_factor(scale_factor);
        ui.show()?;
        Ok(Self {
            ui,
            window,
            renderer,
            now,
            scale_factor,
        })
    }

    pub fn ui(&self) -> &App {
        &self.ui
    }

    /// Runs virtual time forward by `ms`, drawing every 16 ms so that
    /// animations progress and timers fire.
    pub fn advance(&self, ms: u64) -> Result<Vec<u8>, PlatformError> {
        let steps = (ms / 16).max(1);
        let mut frame = Vec::new();
        for _ in 0..steps {
            self.now.set(self.now.get() + Duration::from_millis(16));
            slint::platform::update_timers_and_animations();
            slint::platform::run_event_loop_until_stalled()?;
            frame = self.draw()?;
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(frame)
    }

    fn draw(&self) -> Result<Vec<u8>, PlatformError> {
        self.window.request_redraw();
        let size = self.window.size();
        let mut buffer = vec![Rgb565Pixel::default(); (size.width * size.height) as usize];
        self.window.draw_if_needed(|_| {
            self.renderer
                .borrow_mut()
                .render(&mut buffer, size.width as usize);
        })?;
        Ok(SoftwareRenderer::as_rgb8_pixels(&mut buffer).to_vec())
    }

    /// Resizes to the shot's logical size, settles, and writes `<dir>/<name>.png`.
    pub fn capture(&self, dir: &Path, shot: &Shot) -> Result<(), Box<dyn std::error::Error>> {
        let physical = |v: u32| (v as f32 * self.scale_factor).round() as u32;
        self.window
            .set_size(PhysicalSize::new(physical(shot.width), physical(shot.height)));
        self.advance(shot.settle_ms)?;
        std::thread::sleep(Duration::from_millis(4));
        let frame = self.draw()?;
        let path = dir.join(format!("{}.png", shot.name));
        write_png(&path, &frame, physical(shot.width), physical(shot.height))?;
        Ok(())
    }
}

/// Renders every shot. `prepare` switches the UI to a page before each one.
pub fn screenshot_all(
    dir: &Path,
    shots: &[Shot],
    prepare: impl Fn(&App, &str),
) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let scale: f32 = std::env::var("RUSTNOTE_PREVIEW_SCALE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2.0);
    let only = std::env::var("RUSTNOTE_PREVIEW_ONLY").ok();
    let headless = Headless::new(scale)?;
    for shot in shots {
        if only.as_deref().is_some_and(|names| !names.split(',').any(|n| n == shot.name)) {
            continue;
        }
        prepare(headless.ui(), &shot.name);
        headless.capture(dir, shot)?;
        log::info!("wrote {}", dir.join(format!("{}.png", shot.name)).display());
    }
    Ok(())
}

fn write_png(path: &Path, rgb: &[u8], width: u32, height: u32) -> Result<(), Box<dyn std::error::Error>> {
    let file = File::create(path)?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(rgb)?;
    Ok(())
}
