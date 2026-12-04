//! Rustnote application crate.
//!
//! * [`ui`] holds the Slint-generated types, compiled from `ui/app.slint`.
//! * [`app`] is the application state and the glue between Slint and the data
//!   layer.
//! * [`platform`] exposes operating-system services behind the `Services`
//!   trait, with one implementation per platform.
//! * [`preview`] renders the UI without a window, for screenshots and tests.

pub mod app;
#[cfg(not(target_os = "android"))]
pub mod desktop;
pub mod platform;
pub mod preview;
pub mod ui;

#[cfg(target_os = "android")]
mod android;

use slint::ComponentHandle;

/// Builds the UI, wires the application state and runs the event loop on the
/// calling thread.
pub fn launch() -> Result<(), Box<dyn std::error::Error>> {
    let ui = ui::App::new()?;
    app::boot(&ui)?;
    ui.run()?;
    Ok(())
}
