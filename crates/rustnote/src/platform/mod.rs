//! Operating-system services behind one trait.
//!
//! The data layer and the UI only use [`Services`]. Each platform provides an
//! implementation; tests use [`Services`] over in-memory stores.

use std::sync::Arc;

use pronote_store::SecretStore;

/// A notification shown to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Stable id, so that a newer notification replaces an older one.
    pub id: i32,
    pub title: String,
    pub body: String,
    /// Channel id. Channels group notifications in the system settings.
    pub channel: String,
    /// Page to open when the notification is tapped.
    pub page: Option<String>,
}

pub type ServiceResult = Result<(), String>;

pub trait Services: Send + Sync {
    fn secret_store(&self) -> Arc<dyn SecretStore>;
    fn notify(&self, notification: Notification) -> ServiceResult;
    fn open_url(&self, url: &str) -> ServiceResult;
    /// System text share sheet.
    fn share_text(&self, text: &str) -> ServiceResult;
    /// Launcher badge with the number of unread items.
    fn set_badge(&self, count: u32) -> ServiceResult;
    /// Wallpaper accent colour as ARGB when the system provides one
    /// (Material You). `None` keeps the built-in palette.
    fn accent_color_argb(&self) -> Option<u32>;
    fn is_dark_mode(&self) -> bool;
    /// System language as a BCP 47 tag.
    fn system_locale(&self) -> String;
    fn app_version(&self) -> String;
}

#[cfg(target_os = "android")]
pub mod android;
pub mod desktop;

/// Process-wide services, valid after [`init`].
pub fn services() -> Arc<dyn Services> {
    std::sync::OnceLock::get_or_init(&SERVICES, || default_services()).clone()
}

/// Installs the platform services. Called once at start.
pub fn init(services: Arc<dyn Services>) {
    let _ = SERVICES.set(services);
}

static SERVICES: std::sync::OnceLock<Arc<dyn Services>> = std::sync::OnceLock::new();

fn default_services() -> Arc<dyn Services> {
    #[cfg(target_os = "android")]
    {
        Arc::new(android::AndroidServices::new())
    }
    #[cfg(not(target_os = "android"))]
    {
        Arc::new(desktop::DesktopServices::new())
    }
}
