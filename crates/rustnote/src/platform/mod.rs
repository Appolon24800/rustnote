//! Operating-system services behind one trait.
//!
//! The data layer and the UI only use [`Services`]. Each platform provides an
//! implementation; tests use [`Services`] over in-memory stores.
//!
//! Calls run on the calling thread and return at once, except the ones that
//! wait for the user: [`Services::scan_qr_code`] and
//! [`Services::open_in_app_browser`] hand their result to a callback on the
//! UI thread.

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

/// Result of a QR scan: the decoded text, or why there is none (cancelled,
/// permission refused).
pub type ScanCallback = Box<dyn FnOnce(Result<String, String>) + Send>;

/// A page reached in the in-app browser and the cookies the site set for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserSession {
    /// Address of the first page loaded under the stop prefix.
    pub url: String,
    /// Value of the `Cookie` header for `url`, in the browser's cookie jar.
    /// Empty when the site set none.
    pub cookies: String,
}

/// Result of an in-app browser session: the session, or why there is none
/// (closed by the user).
pub type BrowserCallback = Box<dyn FnOnce(Result<BrowserSession, String>) + Send>;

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

    /// Opens the camera on a QR code and gives its text to `on_result`, on
    /// the UI thread. A platform without a camera calls `on_result` with the
    /// reason.
    fn scan_qr_code(&self, on_result: ScanCallback) {
        on_result(Err("qr scan: no camera on this platform".to_owned()));
    }

    /// Opens `url` in the app's own browser, used for ENT logins, until a
    /// page whose address starts with `stop_prefix` loads. `on_result` then
    /// receives that page and its cookies, on the UI thread.
    fn open_in_app_browser(&self, _url: &str, _stop_prefix: &str, on_result: BrowserCallback) {
        on_result(Err("browser: not available on this platform".to_owned()));
    }

    /// Takes the deep link the app was asked to open and has not read yet,
    /// as a URL (`rustnote://grades`). The launcher activity queues them.
    fn take_deep_link(&self) -> Option<String> {
        None
    }

    /// User agent of the in-app browser. HTTP requests send the same one so
    /// that an ENT accepts the session it opened in the browser.
    /// `None` when the platform has no in-app browser.
    fn web_user_agent(&self) -> Option<String> {
        None
    }

    /// Schedules the periodic background sync. Called after a successful
    /// login; platforms without background work do nothing.
    fn schedule_background_sync(&self) -> ServiceResult {
        Ok(())
    }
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
