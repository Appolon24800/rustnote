//! Operating-system services behind one trait.
//!
//! The data layer and the UI only use [`Services`]. Each platform provides an
//! implementation; tests use [`Services`] over in-memory stores.
//!
//! Calls run on the calling thread and return at once, except the ones that
//! wait for the user: [`Services::scan_qr_code`] and
//! [`Services::open_in_app_browser`] hand their result to a callback on the
//! UI thread.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use pronote_store::{Cache, SecretStore, StoreError};

use crate::app::provider::NotificationTarget;

/// A page of the app that a link or a notification opens. The identifiers are
/// the ones the navigation uses, so `rustnote://grades` opens the grades.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Home,
    Timetable,
    Homework,
    Grades,
    Skills,
    Reports,
    Attendance,
    Messages,
    News,
    Menus,
    Teachers,
    Identity,
    Settings,
    /// A page or record in a specific account and child scope.
    Scoped(NotificationTarget),
}

impl Route {
    /// The page in a `rustnote://` link.
    pub fn id(&self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Timetable => "timetable",
            Self::Homework => "homework",
            Self::Grades => "grades",
            Self::Skills => "skills",
            Self::Reports => "reports",
            Self::Attendance => "attendance",
            Self::Messages => "messages",
            Self::News => "news",
            Self::Menus => "menus",
            Self::Teachers => "teachers",
            Self::Identity => "identity",
            Self::Settings => "settings",
            Self::Scoped(_) => "notification",
        }
    }

    /// Encodes the route as a link for the activity to open.
    pub fn link(&self) -> Result<String, serde_json::Error> {
        let page = match self {
            Self::Scoped(target) => target.page()?,
            route => route.id().to_owned(),
        };
        Ok(format!("rustnote://{page}"))
    }

    /// Decodes a page or scoped notification link.
    pub fn from_link(link: &str) -> Option<Self> {
        if let Some(target) = NotificationTarget::from_link(link) {
            return Some(Self::Scoped(target));
        }
        let page = link
            .strip_prefix("rustnote://")?
            .split(['/', '?', '#'])
            .find(|part| !part.is_empty())?;
        [
            Self::Home,
            Self::Timetable,
            Self::Homework,
            Self::Grades,
            Self::Skills,
            Self::Reports,
            Self::Attendance,
            Self::Messages,
            Self::News,
            Self::Menus,
            Self::Teachers,
            Self::Identity,
            Self::Settings,
        ]
        .into_iter()
        .find(|route| route.id() == page)
    }
}

/// The channel a notification goes to. Each one is a group in the system
/// settings, where the user turns it off or changes its sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Grades,
    Homework,
    Attendance,
    Timetable,
    News,
    Messages,
    /// Problems of the background sync itself, such as an account to sign in
    /// to again.
    Sync,
}

impl Channel {
    /// The identifier the system stores the channel under.
    pub fn id(self) -> &'static str {
        match self {
            Self::Grades => "grades",
            Self::Homework => "homework",
            Self::Attendance => "attendance",
            Self::Timetable => "timetable",
            Self::News => "news",
            Self::Messages => "messages",
            Self::Sync => "sync",
        }
    }
}

/// Shortest interval the background sync accepts: Android runs periodic work
/// no more often. [`Services::schedule_background_sync`] raises a shorter one.
pub const MIN_SYNC_INTERVAL: Duration = Duration::from_secs(15 * 60);
/// Longest interval the background sync accepts. A longer one gives a daily
/// run.
pub const MAX_SYNC_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// A notification shown to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Stable identifier: a newer notification with the same id replaces the
    /// older one.
    pub id: i32,
    pub title: String,
    pub body: String,
    /// Line the system shows above the title, for the child of a parent
    /// account when one notification could otherwise be mistaken for another.
    pub subtext: Option<String>,
    pub channel: Channel,
    /// Page that opens when the notification is tapped.
    pub route: Route,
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

/// Called on the UI thread each time the system look changed: dark mode
/// switched, or the wallpaper colours on Android 12 and newer. The UI reads
/// [`Services::accent_color_argb`] and [`Services::is_dark_mode`] again in it.
///
/// Shared, because the service keeps it until the process ends and calls it
/// without holding a lock.
pub type LookChangeHandler = Arc<dyn Fn() + Send + Sync>;

/// Called on the UI thread each time the safe area changed: a system bar or
/// the display cutout now covers another part of the window. The UI reads
/// [`Services::safe_area_top`] and [`Services::safe_area_bottom`] again in
/// it. Shared for the same reason as [`LookChangeHandler`].
pub type SafeAreaChangeHandler = Arc<dyn Fn() + Send + Sync>;

/// Called on the UI thread each time the system's motion setting or its
/// recommended timeout changed: it now removes animations or no longer
/// does, or asks for a longer time to act. The UI reads
/// [`Services::reduced_motion`] and [`Services::snackbar_timeout_ms`] again
/// in it. Shared for the same reason as [`LookChangeHandler`].
pub type MotionChangeHandler = Arc<dyn Fn() + Send + Sync>;

/// Directory of the cache where the downloads go. Android declares its
/// `FileProvider` over it, in `res/xml/file_paths.xml` of the Android
/// project: the two must name the same directory.
const DOWNLOADS_DIR: &str = "downloads";

/// Start of the message of [`Services::open_file`] when no installed app
/// opens the file. The interface shows its own message for that case.
pub const NO_APP_FOR_FILE: &str = "no app can open";

/// The duration of a snackbar in Material Design, and the recommendation
/// when the system gives none. On Android 10 and later it is the duration
/// the system adjusts. The interface keeps a snackbar longer than that when
/// it carries the confirmation of a write.
const DEFAULT_SNACKBAR_TIMEOUT_MS: u64 = 4_000;

pub trait Services: Send + Sync {
    fn secret_store(&self) -> Arc<dyn SecretStore>;
    /// The cache database of the app. The UI and the background sync open the
    /// same one, so the data either of them saves is what the other reads.
    fn cache(&self) -> Result<Arc<dyn Cache>, StoreError>;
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

    /// Takes the page the app was asked to open and has not read yet: a
    /// `rustnote://` link, or a notification the user tapped. The latest one
    /// wins when several arrive before the UI reads it.
    fn take_deep_link(&self) -> Option<Route> {
        None
    }

    /// User agent of the in-app browser. HTTP requests send the same one so
    /// that an ENT accepts the session it opened in the browser.
    /// `None` when the platform has no in-app browser.
    fn web_user_agent(&self) -> Option<String> {
        None
    }

    /// Schedules the periodic background sync, at best every `interval`.
    /// Called after a successful login and when the user changes the
    /// interval; platforms without background work do nothing.
    fn schedule_background_sync(&self, _interval: Duration) -> ServiceResult {
        Ok(())
    }

    /// Stops the periodic background sync. Called when the last account is
    /// removed.
    fn cancel_background_sync(&self) -> ServiceResult {
        Ok(())
    }

    /// Keeps `handler` for the rest of the process and calls it on the UI
    /// thread after each look change.
    fn on_look_changed(&self, _handler: LookChangeHandler) {}

    /// Height, in physical pixels, of the system bars and display cutout
    /// that cover the top of the window: the status bar. The interface keeps
    /// its content below it. `0` where nothing covers the window.
    fn safe_area_top(&self) -> u32 {
        0
    }

    /// Height, in physical pixels, of the system bars and display cutout
    /// that cover the bottom of the window: the navigation bar. `0` where
    /// nothing covers the window.
    fn safe_area_bottom(&self) -> u32 {
        0
    }

    /// Keeps `handler` for the rest of the process and calls it on the UI
    /// thread after each change of the safe area.
    fn on_safe_area_changed(&self, _handler: SafeAreaChangeHandler) {}

    /// Where a download named `name` goes: a file in a private directory of
    /// the app's cache, which [`Services::open_file`] and
    /// [`Services::share_file`] serve to other apps. The data layer writes
    /// lesson attachments and report PDFs there. The directory is created
    /// when it does not exist, and the system may empty it for storage
    /// space. Only the last component of `name` is kept, so that a name
    /// from outside cannot reach another directory; `download` when nothing
    /// is left.
    fn cache_file_path(&self, name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("rustnote").join(DOWNLOADS_DIR);
        // The name of a download comes from the instance. On a desktop the
        // directory is under a temporary directory other users can read, so
        // it is made private, and made private again when it exists from an
        // earlier version that created it with the default rights.
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        if let Err(error) = builder.create(&dir) {
            log::warn!("download directory {}: {error}", dir.display());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Err(error) =
                std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
            {
                log::warn!("download directory {}: {error}", dir.display());
            }
        }
        dir.join(download_name(name))
    }

    /// Opens a downloaded file in another app: the one the system picks for
    /// `mime_type`, or a chooser when several can. The file must be under
    /// the directory of [`Services::cache_file_path`]: the other app reads
    /// it through a link that lends it the file for that one opening, and
    /// never sees the private directory. An empty `mime_type` lets the
    /// system read the type from the file name. Fails when the file is
    /// missing or when no app can open that type.
    fn open_file(&self, path: &Path, mime_type: &str) -> ServiceResult {
        let _ = (path, mime_type);
        Err("opening files: not available on this platform".to_owned())
    }

    /// Sends a downloaded file to another app through the system share
    /// sheet, as `mime_type`. The file must be under the directory of
    /// [`Services::cache_file_path`]; the app the user picks receives the
    /// right to read it for as long as it holds the share. An empty
    /// `mime_type` lets the system read the type from the file name. Fails
    /// when the file is missing.
    fn share_file(&self, path: &Path, mime_type: &str) -> ServiceResult {
        let _ = (path, mime_type);
        Err("sharing files: not available on this platform".to_owned())
    }

    /// Whether the system removes its animations, because the user asked for
    /// none: the accessibility option that removes animations, or an
    /// animator duration scale of zero. The interface then shows the end
    /// state of its animations at once. `false` where the system has no
    /// such setting.
    fn reduced_motion(&self) -> bool {
        false
    }

    /// How long a snackbar stays, in milliseconds: the time the
    /// accessibility settings recommend for text with a control when the
    /// user asked for more time to act, else the 4 seconds of Material
    /// Design. Read it at start and in
    /// [`Services::on_motion_setting_changed`]. A platform may report no
    /// change of the timeout; reading it when a snackbar is shown keeps it
    /// right there.
    fn snackbar_timeout_ms(&self) -> u64 {
        DEFAULT_SNACKBAR_TIMEOUT_MS
    }

    /// Keeps `handler` for the rest of the process and calls it on the UI
    /// thread after each change of the motion setting, and of the
    /// accessibility timeout behind [`Services::snackbar_timeout_ms`].
    fn on_motion_setting_changed(&self, _handler: MotionChangeHandler) {}
}

/// The file name a download goes under. See [`Services::cache_file_path`].
pub(crate) fn download_name(name: &str) -> &str {
    Path::new(name)
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("download")
}

#[cfg(target_os = "android")]
pub mod android;
#[cfg(not(target_os = "android"))]
pub mod desktop;
/// The background sync. Its session opening is checked by the replays of the
/// live provider, which have the pages of an instance.
pub(crate) mod sync;

/// The background sync over the platform services.
pub use sync::{run, Outcome, Report, REQUEST_BUDGET};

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_name_a_page() {
        assert_eq!(Route::from_link("rustnote://grades"), Some(Route::Grades));
        assert_eq!(Route::from_link("rustnote://home/"), Some(Route::Home));
        assert_eq!(
            Route::from_link("rustnote:///messages?x=1#y"),
            Some(Route::Messages)
        );
        for other in [
            "https://example.invalid/grades",
            "rustnote://",
            "rustnote://report",
            "RUSTNOTE://grades",
            "",
        ] {
            assert_eq!(Route::from_link(other), None, "{other}");
        }
        for route in [
            Route::Home,
            Route::Timetable,
            Route::Homework,
            Route::Grades,
            Route::Skills,
            Route::Reports,
            Route::Attendance,
            Route::Messages,
            Route::News,
            Route::Menus,
            Route::Teachers,
            Route::Identity,
            Route::Settings,
        ] {
            let link = format!("rustnote://{}", route.id());
            assert_eq!(Route::from_link(&link), Some(route), "{link}");
        }
    }

    #[test]
    fn downloads_stay_in_their_directory() {
        for (name, kept) in [
            ("bulletin.pdf", "bulletin.pdf"),
            ("élève/notes.txt", "notes.txt"),
            ("../../etc/passwd", "passwd"),
            ("/absolute/path.pdf", "path.pdf"),
            ("dir/", "dir"),
            ("a/./b.txt", "b.txt"),
            ("", "download"),
            (".", "download"),
            ("..", "download"),
            ("a/..", "download"),
            ("/", "download"),
        ] {
            assert_eq!(download_name(name), kept, "{name:?}");
        }
    }

    #[test]
    #[cfg(unix)]
    fn the_download_directory_is_private_to_the_user() {
        use std::os::unix::fs::PermissionsExt;

        let services = desktop::DesktopServices::new();
        let file = services.cache_file_path("probe.pdf");
        let dir = file.parent().unwrap();
        // A directory an earlier version left open is made private again.
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).unwrap();

        services.cache_file_path("probe.pdf");

        let mode = std::fs::metadata(dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
    }

    #[test]
    fn other_platforms_refuse_to_hand_files_over() {
        let services = desktop::DesktopServices::new();
        let file = Path::new("/tmp/x.pdf");

        let opened = services.open_file(file, "application/pdf").unwrap_err();
        assert!(opened.contains("not available"), "{opened}");
        let shared = services.share_file(file, "application/pdf").unwrap_err();
        assert!(shared.contains("not available"), "{shared}");
        assert!(!services.reduced_motion());
        assert_eq!(services.snackbar_timeout_ms(), DEFAULT_SNACKBAR_TIMEOUT_MS);
    }
}
