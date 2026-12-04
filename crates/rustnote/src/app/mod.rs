//! Application state and the glue between Slint and the data layer.
//!
//! `boot` is called once per process, after the window exists. Everything
//! that touches widgets runs on the UI thread; network and storage work runs
//! on the Tokio runtime and posts results back with
//! `slint::invoke_from_event_loop`.

use slint::ComponentHandle;

use crate::platform;
use crate::preview::Shot;
use crate::ui::{App, Backend};

/// Wires callbacks and loads settings and cached data.
pub fn boot(ui: &App) -> anyhow::Result<()> {
    pronote_i18n::set_locale(&platform::services().system_locale());
    let backend = ui.global::<Backend>();
    backend.set_app_title(pronote_i18n::tr("app-name").into());
    backend.set_status(pronote_i18n::tr("tab-home").into());

    let weak = ui.as_weak();
    backend.on_boot(move || {
        let _ = weak.upgrade_in_event_loop(|ui| {
            log::info!("ui ready: {}", ui.global::<Backend>().get_app_title());
        });
    });
    Ok(())
}

/// Pages captured by `rustnote --screenshot <dir>`.
pub fn preview_pages() -> Vec<Shot> {
    vec![Shot::new("start")]
}

/// Switches the UI to a page before a capture.
pub fn prepare_preview(ui: &App, page: &str) {
    ui.global::<Backend>().set_status(page.into());
}
