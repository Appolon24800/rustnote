//! Rendering without a window, for screenshots and regression tests.
//!
//! A custom Slint platform drives one `MinimalSoftwareWindow` over the
//! software renderer with a clock the caller controls. Animations advance by
//! virtual time, so captures do not depend on the machine's speed. Events
//! posted from other threads with `invoke_from_event_loop` queue up here and
//! run on the next step.

use std::cell::Cell;
use std::fs::File;
use std::io::{BufWriter, Write as _};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Context as _;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{EventLoopProxy, Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, PhysicalSize};

use crate::ui::{App, Backend, Session};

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

type Event = Box<dyn FnOnce() + Send>;
type EventQueue = Arc<Mutex<Vec<Event>>>;

struct HeadlessPlatform {
    window: Rc<MinimalSoftwareWindow>,
    now: Rc<Cell<Duration>>,
    events: EventQueue,
}

impl Platform for HeadlessPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.now.get()
    }

    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(QueueProxy(self.events.clone())))
    }
}

struct QueueProxy(EventQueue);

impl EventLoopProxy for QueueProxy {
    fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> {
        Ok(())
    }

    fn invoke_from_event_loop(&self, event: Event) -> Result<(), slint::EventLoopError> {
        self.0.lock().unwrap().push(event);
        Ok(())
    }
}

/// A UI instance rendered in memory.
pub struct Headless {
    ui: App,
    window: Rc<MinimalSoftwareWindow>,
    now: Rc<Cell<Duration>>,
    events: EventQueue,
    scale_factor: f32,
}

impl Headless {
    /// `scale_factor` 2 gives 824 x 1830 pixels for a 412 x 915 window.
    pub fn new(scale_factor: f32) -> anyhow::Result<Self> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        let now = Rc::new(Cell::new(Duration::ZERO));
        let events: EventQueue = Arc::default();
        slint::platform::set_platform(Box::new(HeadlessPlatform {
            window: window.clone(),
            now: now.clone(),
            events: events.clone(),
        }))
        .context("a Slint platform is already active")?;
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor });
        let ui = App::new()?;
        ui.show()?;
        Ok(Self {
            ui,
            window,
            now,
            events,
            scale_factor,
        })
    }

    pub fn ui(&self) -> &App {
        &self.ui
    }

    /// Runs queued events, including those the callbacks post.
    pub fn flush_events(&self) {
        loop {
            let next = self.events.lock().unwrap().pop();
            match next {
                Some(event) => event(),
                None => break,
            }
        }
    }

    /// Runs virtual time forward by `ms` in 16 ms steps, so that timers fire
    /// and animations progress. Draws after every step.
    pub fn advance(&self, ms: u64) {
        let steps = (ms / 16).max(1);
        for _ in 0..steps {
            self.now.set(self.now.get() + Duration::from_millis(16));
            slint::platform::update_timers_and_animations();
            self.flush_events();
            self.render();
            // Let background threads post their results before the next step.
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Resizes to a logical size. Call it before the first frame when no
    /// `Shot` is captured, because a window without size cannot be drawn.
    pub fn resize(&self, width: u32, height: u32) {
        let physical = |v: u32| (v as f32 * self.scale_factor).round().max(1.0) as u32;
        self.window
            .set_size(PhysicalSize::new(physical(width), physical(height)));
    }

    fn render(&self) -> (PhysicalSize, Vec<u8>) {
        let size = self.window.size();
        if size.width == 0 || size.height == 0 {
            return (size, Vec::new());
        }
        let count = (size.width as usize) * (size.height as usize);
        let mut buffer = vec![Rgb565Pixel::from_rgb(0, 0, 0); count];
        self.window.draw_if_needed(|renderer| {
            renderer.render(&mut buffer, size.width as usize);
        });
        let mut rgb = Vec::with_capacity(count * 3);
        for pixel in &buffer {
            rgb.extend_from_slice(&[pixel.red(), pixel.green(), pixel.blue()]);
        }
        (size, rgb)
    }

    /// Renders even when the window is not marked dirty.
    fn render_now(&self) -> (PhysicalSize, Vec<u8>) {
        self.window.request_redraw();
        self.render()
    }

    /// Resizes to the shot's logical size, settles, and writes `<dir>/<name>.png`.
    pub fn capture(&self, dir: &Path, shot: &Shot) -> anyhow::Result<()> {
        self.resize(shot.width, shot.height);
        self.advance(shot.settle_ms);
        std::thread::sleep(Duration::from_millis(4));
        self.flush_events();
        let (size, rgb) = self.render_now();
        let path = dir.join(format!("{}.png", shot.name));
        write_png(&path, &rgb, size.width, size.height)?;
        Ok(())
    }
}

/// Renders every shot. `prepare` switches the UI to a page before each one.
pub fn screenshot_all(
    dir: &Path,
    shots: &[Shot],
    prepare: impl Fn(&App, &str),
) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    let scale: f32 = std::env::var("RUSTNOTE_PREVIEW_SCALE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2.0);
    let only = std::env::var("RUSTNOTE_PREVIEW_ONLY").ok();
    let headless = Headless::new(scale)?;
    for shot in shots {
        if only
            .as_deref()
            .is_some_and(|names| !names.split(',').any(|n| n == shot.name))
        {
            continue;
        }
        prepare(headless.ui(), &shot.name);
        headless.capture(dir, shot)?;
        log::info!("wrote {}", dir.join(format!("{}.png", shot.name)).display());
    }
    Ok(())
}

/// Pages of the live capture. The first seven are the pages of the bottom
/// navigation and its first drawer entries; the others are captured in the
/// same sign-in once those are on disk.
const LIVE_PAGES: [&str; 11] = [
    "home",
    "timetable",
    "homework",
    "grades",
    "attendance",
    "messages",
    "menus",
    "skills",
    "reports",
    "teachers",
    "identity",
];

/// Captures public demo data loaded by the production controller. Each page
/// is written as soon as its data settled, so a page the instance refuses
/// costs its own capture and not the ones after it.
pub fn screenshot_live(dir: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    let scale = std::env::var("RUSTNOTE_PREVIEW_SCALE")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(2.0);
    let only = std::env::var("RUSTNOTE_PREVIEW_ONLY").ok();
    let headless = Headless::new(scale)?;
    let ui = headless.ui();
    // Size the window before the controller projects restored data, so the
    // first frames have the geometry of the captures.
    let frame = Shot::new("home-live");
    headless.resize(frame.width, frame.height);
    crate::app::boot(ui)?;
    let mut failed = Vec::new();
    for page in LIVE_PAGES {
        let shot = Shot::new(&format!("{page}-live"));
        if only
            .as_deref()
            .is_some_and(|names| !names.split(',').any(|name| name == shot.name))
        {
            continue;
        }
        if let Err(error) = capture_live_page(&headless, dir, &shot, page) {
            log::error!("{}: {error:#}", shot.name);
            failed.push(shot.name);
        }
    }
    anyhow::ensure!(failed.is_empty(), "not captured: {}", failed.join(", "));
    Ok(())
}

/// Waits for the sign-in and for the data of one page, then writes its capture.
fn capture_live_page(
    headless: &Headless,
    dir: &Path,
    shot: &Shot,
    page: &str,
) -> anyhow::Result<()> {
    let ui = headless.ui();
    let session = ui.global::<Session>();
    let deadline = Instant::now() + Duration::from_secs(30);
    headless.wait_until(deadline, || {
        anyhow::ensure!(
            session.get_setup_error().is_empty(),
            "{}",
            session.get_setup_error()
        );
        Ok(session.get_setup().is_empty() && !session.get_name().is_empty())
    })?;
    ui.global::<Backend>().invoke_finish_navigation(page.into());
    headless.wait_until(deadline, || {
        if session.get_destination() != page || session.get_loading() || session.get_refreshing() {
            return Ok(false);
        }
        anyhow::ensure!(
            session.get_error().is_empty(),
            "{page}: {}",
            session.get_error()
        );
        Ok(true)
    })?;
    headless.capture(dir, shot)?;
    log::info!("wrote {}", dir.join(format!("{}.png", shot.name)).display());
    Ok(())
}

impl Headless {
    /// Pumps event-loop work until the UI reports that its requested data is ready.
    pub(crate) fn wait_until(
        &self,
        deadline: Instant,
        mut loaded: impl FnMut() -> anyhow::Result<bool>,
    ) -> anyhow::Result<()> {
        loop {
            self.advance(16);
            if loaded()? {
                return Ok(());
            }
            anyhow::ensure!(Instant::now() < deadline, "timed out waiting for the UI");
            std::thread::sleep(Duration::from_millis(8));
        }
    }
}

fn write_png(path: &Path, rgb: &[u8], width: u32, height: u32) -> anyhow::Result<()> {
    let file = File::create(path)?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(rgb)?;
    Ok(())
}

const CLIP_FPS: u64 = 120;

struct ClipRecorder {
    child: Child,
    path: std::path::PathBuf,
}

impl ClipRecorder {
    fn start(path: &Path, width: u32, height: u32) -> anyhow::Result<Self> {
        let size = format!("{width}x{height}");
        let child = Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "rawvideo",
                "-pixel_format",
                "rgb24",
                "-video_size",
                &size,
                "-framerate",
                &CLIP_FPS.to_string(),
                "-i",
                "-",
                "-vf",
                "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
                "-crf",
                "20",
            ])
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("start ffmpeg to encode animation clip")?;
        Ok(Self {
            child,
            path: path.to_path_buf(),
        })
    }

    fn record_ms(&mut self, headless: &Headless, ms: u64) -> anyhow::Result<()> {
        let steps = ((ms * CLIP_FPS + 500) / 1000).max(1);
        let frame_time = Duration::from_secs_f64(1.0 / CLIP_FPS as f64);
        let stdin = self
            .child
            .stdin
            .as_mut()
            .context("ffmpeg stdin unavailable")?;
        for _ in 0..steps {
            headless.now.set(headless.now.get() + frame_time);
            slint::platform::update_timers_and_animations();
            headless.flush_events();
            let (_, rgb) = headless.render_now();
            stdin.write_all(&rgb)?;
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }

    fn finish(mut self) -> anyhow::Result<()> {
        drop(self.child.stdin.take());
        let status = self.child.wait()?;
        anyhow::ensure!(
            status.success(),
            "ffmpeg failed encoding {} with {status}",
            self.path.display()
        );
        log::info!("wrote {}", self.path.display());
        Ok(())
    }
}

/// Records deterministic 120 fps MP4 clips of key UI animations and student flows.
pub fn record_clips(dir: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    let scale: f32 = std::env::var("RUSTNOTE_PREVIEW_SCALE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.0);
    let headless = Headless::new(scale)?;
    headless.resize(412, 915);
    let size = headless.window.size();
    let ui = headless.ui();
    let backend = ui.global::<Backend>();

    // Clip 1: Bottom navigation pill slide, top-level switching, and grouped drawer.
    crate::app::prepare_preview(ui, "home");
    headless.advance(450);
    let mut rec = ClipRecorder::start(&dir.join("nav-and-drawer.mp4"), size.width, size.height)?;
    rec.record_ms(&headless, 700)?;
    backend.invoke_navigate("timetable".into());
    rec.record_ms(&headless, 900)?;
    backend.invoke_navigate("homework".into());
    rec.record_ms(&headless, 900)?;
    backend.invoke_navigate("grades".into());
    rec.record_ms(&headless, 900)?;
    backend.invoke_action("drawer".into(), "".into());
    rec.record_ms(&headless, 950)?;
    let _ = backend.invoke_back();
    rec.record_ms(&headless, 700)?;
    rec.finish()?;

    // Clip 2: Lesson detail sheet with linked homework, pinned action, and snackbar.
    backend.invoke_capture("home".into());
    headless.advance(450);
    let mut rec = ClipRecorder::start(
        &dir.join("sheets-and-homework.mp4"),
        size.width,
        size.height,
    )?;
    rec.record_ms(&headless, 600)?;
    backend.invoke_action("lesson".into(), "l0-3-0".into());
    rec.record_ms(&headless, 1000)?;
    backend.invoke_action("detail-row".into(), "homework/h1".into());
    rec.record_ms(&headless, 950)?;
    backend.invoke_action("detail-primary".into(), "".into());
    rec.record_ms(&headless, 1100)?;
    let _ = backend.invoke_back();
    rec.record_ms(&headless, 550)?;
    let _ = backend.invoke_back();
    rec.record_ms(&headless, 650)?;
    rec.finish()?;

    // Clip 3: Timetable grid-to-day toggle, day stepping, Grades filter, and simulator presets.
    backend.invoke_capture("timetable".into());
    headless.advance(450);
    let mut rec = ClipRecorder::start(
        &dir.join("timetable-and-grade-sim.mp4"),
        size.width,
        size.height,
    )?;
    rec.record_ms(&headless, 700)?;
    backend.invoke_action("week-mode".into(), "".into());
    rec.record_ms(&headless, 1000)?;
    backend.invoke_action("step-day".into(), "1".into());
    rec.record_ms(&headless, 900)?;
    backend.invoke_action("week-today".into(), "".into());
    rec.record_ms(&headless, 700)?;
    backend.invoke_navigate("grades".into());
    rec.record_ms(&headless, 800)?;
    backend.invoke_select(1);
    rec.record_ms(&headless, 900)?;
    backend.invoke_select(0);
    rec.record_ms(&headless, 600)?;
    backend.invoke_action("row".into(), "p1/s0".into());
    rec.record_ms(&headless, 900)?;
    backend.invoke_action("toggle-sim".into(), "".into());
    rec.record_ms(&headless, 650)?;
    backend.invoke_action("sim-preset".into(), "18".into());
    rec.record_ms(&headless, 900)?;
    backend.invoke_action("sim-preset".into(), "20".into());
    rec.record_ms(&headless, 900)?;
    backend.invoke_action("sim-reset".into(), "".into());
    rec.record_ms(&headless, 700)?;
    let _ = backend.invoke_back();
    rec.record_ms(&headless, 650)?;
    rec.finish()?;

    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "manual frame timing on the desktop software renderer"]
fn long_grade_list_frame_times() {
    use crate::ui::PageData;
    use slint::{LogicalPosition, Model, ModelRc};

    let preview = Headless::new(1.0).unwrap();
    preview.resize(412, 915);
    crate::app::prepare_preview(preview.ui(), "grades");
    preview.advance(400);
    let page = preview.ui().global::<PageData>();
    let rows = page.get_rows();
    assert!(rows.row_count() > 0);
    let many = (0..500)
        .map(|i| rows.row_data(i % rows.row_count()).unwrap())
        .collect::<Vec<_>>();
    let mut buffer = vec![Rgb565Pixel::from_rgb(0, 0, 0); 412 * 915];
    let mut draw = || {
        preview.window.request_redraw();
        preview.window.draw_if_needed(|renderer| {
            renderer.render(&mut buffer, 412);
        });
    };
    let start = Instant::now();
    page.set_rows(ModelRc::from(many.as_slice()));
    draw();
    let first = start.elapsed();
    let mut times = Vec::new();
    for _ in 0..240 {
        let start = Instant::now();
        preview
            .now
            .set(preview.now.get() + Duration::from_secs_f64(1.0 / 120.0));
        slint::platform::update_timers_and_animations();
        preview.window.dispatch_event(WindowEvent::PointerScrolled {
            position: LogicalPosition::new(200.0, 500.0),
            delta_x: 0.0,
            delta_y: -12.0,
        });
        draw();
        times.push(start.elapsed());
    }
    assert!(preview.ui().global::<Session>().get_scrolled());
    times.sort_unstable();
    eprintln!(
        "First frame {first:?}, median {:?}, p95 {:?}, worst {:?}, {} over budget",
        times[120],
        times[227],
        times[239],
        times
            .iter()
            .filter(|t| t.as_secs_f64() > 1.0 / 120.0)
            .count()
    );
}
