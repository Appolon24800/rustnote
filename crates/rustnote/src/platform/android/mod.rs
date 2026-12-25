//! Services on Android, reached from Rust through JNI.
//!
//! `AndroidServices` holds nothing that needs the Java VM. Each call attaches
//! the calling thread, makes a few JNI calls with the handles of [`jni`] and
//! returns. The two calls that wait for the user, the QR scan and the
//! portal sign-in in the in-app browser, hand their result to a callback on
//! the Slint thread.
//!
//! Kotlin reaches Rust through [`attach`] and the report functions below,
//! which `crate::android` exports as native methods.

mod files;
mod java;
mod motion;
mod notifications;
#[cfg(debug_assertions)]
mod probe;
mod secrets;

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU32, Ordering};
use std::sync::Arc;
use std::sync::{LazyLock, Mutex, OnceLock, RwLock};
use std::time::Duration;

use jni::objects::JObject;
use jni::sys::{jint, jlong};
use jni::{jni_sig, jni_str, Env, JValue};
use pronote_store::{Cache, SqliteCache, StoreError};
use slint::android::AndroidApp;

use self::java::{call, object, static_call};
pub(crate) use self::java::{JavaError, JavaResult};
use super::{
    portal, LookChangeHandler, MotionChangeHandler, Notification, PortalCallback, PortalFailure,
    PortalSignIn, Route, SafeAreaChangeHandler, ScanCallback, ServiceResult, Services,
};

/// `Build.VERSION_CODES.S`: Material You palettes and their resources.
const ANDROID_12: jint = 31;
/// `Build.VERSION_CODES.UPSIDE_DOWN_CAKE`: the Material roles as resources.
const ANDROID_14: jint = 34;
/// `Configuration.UI_MODE_NIGHT_MASK` and `UI_MODE_NIGHT_YES`.
const NIGHT_MASK: jint = 0x30;
const NIGHT_YES: jint = 0x20;
/// `Intent.FLAG_ACTIVITY_NEW_TASK`: needed when starting from the application context.
const NEW_TASK: jint = 0x1000_0000;
/// `Intent.FLAG_GRANT_READ_URI_PERMISSION`.
const GRANT_READ: jint = 0x1;
/// Cache file, under the app's private files directory next to the secrets.
const CACHE_FILE: &str = "rustnote/cache.sqlite3";
/// Android chooses the actual refresh rate based on display and power policy.
const FRAME_RATE: f32 = 120.0;
/// `ANATIVEWINDOW_FRAME_RATE_COMPATIBILITY_DEFAULT`.
const FRAME_RATE_DEFAULT: i8 = 0;
/// Frames the interface draws before the splash of the system goes. The
/// first one is long on its way to the screen, so the splash waits for two
/// more.
const DRAWN_FRAMES: u32 = 3;
/// The surface the window has, as its Java thread last told. Null while the
/// window has none.
static WINDOW_SURFACE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
/// The surface the renderer was set up for, and the frames it drew since.
static RENDERER_SURFACE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static DRAWN_FRAMES_COUNT: AtomicU32 = AtomicU32::new(0);

const MAIN_ACTIVITY: &str = "dev.appolon.rustnote.MainActivity";
const BROWSER_ACTIVITY: &str = "dev.appolon.rustnote.BrowserActivity";
const SYNC_WORKER: &str = "dev.appolon.rustnote.SyncWorker";

const SCAN_CANCELLED: &str = "QR scan cancelled";

/// Services on Android. Each call reads the process-wide handles of [`jni`].
pub struct AndroidServices;

impl AndroidServices {
    pub fn new() -> Self {
        Self
    }
}

impl Default for AndroidServices {
    fn default() -> Self {
        Self::new()
    }
}

/// Waits for Java to report. One entry per request in flight.
enum Pending {
    Scan(ScanCallback),
    /// A portal sign-in in flight: its transaction, which the report of the
    /// browser is checked against, and who waits for the outcome.
    Portal {
        request: PortalSignIn,
        on_result: PortalCallback,
    },
}

static PENDING: LazyLock<Mutex<Vec<(i32, Pending)>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static NEXT_REQUEST: AtomicI32 = AtomicI32::new(1);
/// The page the app was last asked to open and has not read yet.
static DEEP_LINK: Mutex<Option<Route>> = Mutex::new(None);
/// A handler of the UI that the services keep for the rest of the process.
type Handler = Arc<dyn Fn() + Send + Sync>;

/// The handler of the UI for a change of the system look.
static LOOK: RwLock<Option<Handler>> = RwLock::new(None);
/// Set while a look change waits on the Slint thread, so that a burst of
/// changes wakes the handler once.
static LOOK_PENDING: AtomicBool = AtomicBool::new(false);
/// The handler of the UI for a change of the safe area.
static SAFE_AREA: RwLock<Option<Handler>> = RwLock::new(None);
static SAFE_AREA_PENDING: AtomicBool = AtomicBool::new(false);
/// What the window insets cover, in physical pixels: the status bar at the
/// top, the navigation bar at the bottom. Kotlin reports both at each
/// change of the insets.
static SAFE_AREA_TOP: AtomicU32 = AtomicU32::new(0);
static SAFE_AREA_BOTTOM: AtomicU32 = AtomicU32::new(0);
/// The cache, opened once per process.
static CACHE: OnceLock<Result<Arc<dyn Cache>, StoreError>> = OnceLock::new();
static USER_AGENT: OnceLock<Option<String>> = OnceLock::new();

/// Gives the services the activity that `android_main` runs for. Called
/// before Slint takes the activity.
pub fn start(app: AndroidApp) {
    ensure_logging();
    java::set_activity(app);
}

/// Ends the services of the activity, once `android_main` has returned. Calls
/// waiting on the activity fail.
pub fn stop() {
    java::clear_activity();
    let Ok(mut pending) = PENDING.lock() else {
        return;
    };
    // Dropped before the loop: each completion takes the lock again.
    let waiting: Vec<_> = pending.drain(..).collect();
    drop(pending);
    for (id, request) in waiting {
        match request {
            Pending::Scan(_) => complete_scan(id, Err("the app window closed".to_owned())),
            Pending::Portal { .. } => {
                fail_portal(id, PortalFailure::Failed("the app window closed".into()))
            }
        }
    }
}

/// Starts a service probe on a native thread. Debug builds only.
#[cfg(debug_assertions)]
pub(crate) fn start_probe(spec: String) {
    probe::start(spec);
}

/// Saves an account for the background sync, as the interface does after a
/// sign-in. Debug builds only.
#[cfg(debug_assertions)]
pub(crate) fn add_account(address: &str, space: &str, login: &str, password: &str) -> String {
    probe::add_account(address, space, login, password)
}

/// Keeps the application context that Kotlin gives at process start.
pub(crate) fn attach(env: &mut Env<'_>, context: &JObject<'_>) -> JavaResult<()> {
    ensure_logging();
    java::attach(env, context)?;
    secrets::init(env)
}

/// Hands Java's scan result to the app. `None` is a cancelled or refused scan.
pub(crate) fn qr_result(id: i32, content: Option<String>) {
    complete_scan(id, content.ok_or_else(|| SCAN_CANCELLED.to_owned()));
}

/// Hands the outcome of a portal sign-in to the app. `code` is one of the
/// codes of [`portal`]; a success carries its page, its cookies and its
/// handoff, a failure carries nothing. The page is checked against the
/// transaction the app made before anything reaches it.
pub(crate) fn portal_result(
    id: i32,
    code: i32,
    url: Option<String>,
    cookies: Option<String>,
    handoff: Option<String>,
    reason: Option<String>,
) {
    // A request the app gave up on already, or never made, reports to nobody.
    if let Some((request, on_result)) = take_portal(id) {
        let result = portal::outcome(&request, code, url, cookies, handoff, reason);
        run_on_ui(move || on_result(result));
    }
}

/// Keeps the page of a link the activity was asked to open, until the app
/// reads it. A link to anything else changes nothing; the latest page wins.
pub(crate) fn deep_link(link: String) {
    let Some(route) = Route::from_link(&link) else {
        return;
    };
    if let Ok(mut pending) = DEEP_LINK.lock() {
        *pending = Some(route);
    }
}

/// Wakes the handler of the UI on the Slint thread: the system switched dark
/// mode, or the colours it draws from the wallpaper changed.
pub(crate) fn look_changed() {
    wake_ui(&LOOK, &LOOK_PENDING, "look");
}

/// Records what the window insets cover, as Kotlin read them: the status
/// bar over `top` pixels and the navigation bar over `bottom` pixels. The
/// UI is woken when either changed.
pub(crate) fn safe_area_changed(top: u32, bottom: u32) {
    // Both are stored even when only one changed.
    let top_changed = SAFE_AREA_TOP.swap(top, Ordering::AcqRel) != top;
    let bottom_changed = SAFE_AREA_BOTTOM.swap(bottom, Ordering::AcqRel) != bottom;
    if top_changed || bottom_changed {
        wake_ui(&SAFE_AREA, &SAFE_AREA_PENDING, "safe area");
    }
}

/// The system changed its animator duration scale or the timeouts its
/// accessibility settings recommend. The UI is woken and reads both again.
pub(crate) fn motion_setting_changed() {
    motion::setting_changed();
}

/// Records the surface the window just got, behind the Java `surface`. A
/// new surface holds nothing: the splash of the system waits again, see
/// [`frames_drawn`].
pub(crate) fn surface_created(env: &mut Env<'_>, surface: &JObject<'_>) -> JavaResult<()> {
    use slint::android::android_activity::ndk::native_window::NativeWindow;
    // SAFETY: `env` is the Java environment of the thread Kotlin calls from,
    // and `surface` is the `android.view.Surface` Kotlin passes. The window
    // is released again when `window` is dropped; the surface holds the
    // reference that keeps it alive. The pointers are cast between two
    // versions of the bindings of the JNI, which describe the same types.
    let window =
        unsafe { NativeWindow::from_surface(env.get_raw().cast(), surface.as_raw().cast()) }
            .ok_or_else(|| JavaError::Unavailable("the surface of the window"))?;
    WINDOW_SURFACE.store(window.ptr().as_ptr().cast(), Ordering::SeqCst);
    Ok(())
}

/// Records that the window lost its surface.
pub(crate) fn surface_destroyed() {
    WINDOW_SURFACE.store(std::ptr::null_mut(), Ordering::SeqCst);
}

/// Whether the interface drew its [`DRAWN_FRAMES`] frames on the surface the
/// window has now.
///
/// The Java thread asks this at each pass of its view tree while it holds
/// the report of the first draw of the window back, which keeps the splash
/// of the system on screen. The surface is what tells the frames of one
/// start from those of the one before: a renderer that draws on a surface
/// the window no longer has counts for nothing.
pub(crate) fn frames_drawn() -> bool {
    let renderer = RENDERER_SURFACE.load(Ordering::SeqCst);
    !renderer.is_null()
        && renderer == WINDOW_SURFACE.load(Ordering::SeqCst)
        && DRAWN_FRAMES_COUNT.load(Ordering::SeqCst) >= DRAWN_FRAMES
}

/// Wakes `handler` on the Slint thread. Changes come in bursts, one per
/// inset and configuration flag, so a change that arrives while one waits
/// is dropped: the handler reads the current state when it runs.
fn wake_ui(
    handler: &'static RwLock<Option<Handler>>,
    pending: &'static AtomicBool,
    change: &'static str,
) {
    if pending.swap(true, Ordering::AcqRel) {
        return;
    }
    let posted = slint::invoke_from_event_loop(Box::new(move || {
        pending.store(false, Ordering::Release);
        // The copy is taken under the lock and called outside it, so that
        // the handler may register its successor.
        let handler = handler
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(Arc::clone);
        if let Some(handler) = handler {
            handler();
        }
    }));
    if let Err(error) = posted {
        pending.store(false, Ordering::Release);
        log::warn!("a {change} change could not reach the app: {error}");
    }
}

/// Runs one background sync for WorkManager, on the thread Kotlin called it
/// from, and says whether the work is done, should be tried again later, or
/// cannot succeed before the user acts.
pub fn background_sync() -> super::sync::Outcome {
    let services = super::services();
    if !java::has_activity() {
        // No window set the language of the interface in this process: the
        // notifications follow the system.
        pronote_i18n::set_locale(pronote_i18n::pick_locale(&services.system_locale()).id);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build();
    let report = match runtime {
        Ok(runtime) => runtime.block_on(super::sync::run(&services)),
        Err(error) => {
            log::error!("background sync: no runtime: {error}");
            return super::sync::Outcome::Failed;
        }
    };
    log::info!("background sync: {report}");
    report.outcome
}

/// Sends the log records to logcat. `android_main` and the first native call
/// race for it, and either may come first.
fn ensure_logging() {
    android_logger::init_once(
        android_logger::Config::default()
            .with_tag("rustnote")
            .with_max_level(log::LevelFilter::Info),
    );
}

/// Runs `f` with the application context and reduces a failure to its text.
fn context_call<T>(
    f: impl FnOnce(&mut Env<'_>, &JObject<'_>) -> JavaResult<T>,
) -> Result<T, String> {
    java::with_context(f).map_err(|e| e.to_string())
}

fn register(request: Pending) -> i32 {
    let id = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
    PENDING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((id, request));
    id
}

fn take_pending(id: i32) -> Option<Pending> {
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    let index = pending.iter().position(|(request, _)| *request == id)?;
    Some(pending.swap_remove(index).1)
}

fn complete_scan(id: i32, result: Result<String, String>) {
    if let Some(Pending::Scan(callback)) = take_pending(id) {
        run_on_ui(move || callback(result));
    }
}

/// Takes the portal sign-in `id` while it still waits for its outcome.
fn take_portal(id: i32) -> Option<(PortalSignIn, PortalCallback)> {
    match take_pending(id) {
        Some(Pending::Portal { request, on_result }) => Some((request, on_result)),
        _ => None,
    }
}

/// Ends the portal sign-in `id` with `failure` when it still waits.
fn fail_portal(id: i32, failure: PortalFailure) {
    if let Some((_, on_result)) = take_portal(id) {
        run_on_ui(move || on_result(Err(failure)));
    }
}

/// Runs `event` on the Slint thread, where the app touches its state.
fn run_on_ui(event: impl FnOnce() + Send + 'static) {
    if let Err(error) = slint::invoke_from_event_loop(Box::new(event)) {
        log::error!("a result could not reach the app: {error}");
    }
}

fn sdk_int(env: &mut Env<'_>) -> JavaResult<jint> {
    Ok(env
        .get_static_field(
            jni_str!("android/os/Build$VERSION"),
            jni_str!("SDK_INT"),
            jni_sig!("I"),
        )?
        .i()?)
}

fn resources<'local>(env: &mut Env<'local>, context: &JObject<'_>) -> JavaResult<JObject<'local>> {
    object(
        env,
        context,
        jni_str!("getResources"),
        jni_sig!("()Landroid/content/res/Resources;"),
        &[],
    )
}

/// The value of an `android.R.color`, or `None` where this version of Android
/// lacks it. It is looked up by name because newer names are absent from
/// older systems.
fn system_color(env: &mut Env<'_>, resources: &JObject<'_>, name: &str) -> JavaResult<Option<u32>> {
    let (name, kind, package) = (
        env.new_string(name)?,
        env.new_string("color")?,
        env.new_string("android")?,
    );
    let id = call(
        env,
        resources,
        jni_str!("getIdentifier"),
        jni_sig!("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I"),
        &[
            JValue::Object(&name),
            JValue::Object(&kind),
            JValue::Object(&package),
        ],
    )?
    .i()?;
    if id == 0 {
        return Ok(None);
    }
    let color = call(
        env,
        resources,
        jni_str!("getColor"),
        jni_sig!("(ILandroid/content/res/Resources$Theme;)I"),
        &[id.into(), JValue::Object(&JObject::null())],
    )?
    .i()?;
    Ok(Some(color as u32))
}

/// Opens the cache database of the app, the same for the interface and the
/// background sync. The first open result is shared by both callers.
fn cache() -> Result<Arc<dyn Cache>, StoreError> {
    CACHE
        .get_or_init(|| {
            let dir = java::with_context(|env, _| java::files_dir(env))
                .map_err(|error| StoreError::Unavailable(error.to_string()))?;
            let dir = Path::new(&dir).join(CACHE_FILE);
            std::fs::create_dir_all(dir.parent().unwrap_or(&dir))?;
            Ok(Arc::new(SqliteCache::open(dir)?))
        })
        .as_ref()
        .cloned()
        .map_err(|error| StoreError::Unavailable(error.to_string()))
}

/// Request the target rate on each new surface, including after resume.
/// Resolve the Android 11 API at runtime so older devices can load the app.
fn request_frame_rate() {
    use std::ffi::{c_char, c_int, c_void, CStr};
    #[link(name = "dl")]
    extern "C" {
        fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }
    // `RTLD_NOW`: the library is bound where it opens, so that a library
    // that lacks what it needs fails here and not later.
    const RTLD_NOW: c_int = 2;
    type SetFrameRate = unsafe extern "C" fn(*mut c_void, f32, i8) -> i32;
    let Some(surface) = java::surface() else {
        log::warn!("frame rate, keeping that of the display: no surface");
        return;
    };
    // SAFETY: both names are literals with their null byte. The window
    // library is one of the NDK, which every app may open.
    let symbol = unsafe {
        let library = dlopen(
            CStr::from_bytes_with_nul(b"libnativewindow.so\0")
                .expect("a literal")
                .as_ptr(),
            RTLD_NOW,
        );
        let symbol = if library.is_null() {
            std::ptr::null_mut()
        } else {
            dlsym(
                library,
                CStr::from_bytes_with_nul(b"ANativeWindow_setFrameRate\0")
                    .expect("a literal")
                    .as_ptr(),
            )
        };
        symbol
    };
    if symbol.is_null() {
        log::warn!("frame rate, keeping that of the display: no symbol");
        return;
    }
    // SAFETY: the symbol is the function of that name in the NDK, with this
    // signature, and the surface is a window of the interface.
    let set: SetFrameRate = unsafe { std::mem::transmute(symbol) };
    let status = unsafe {
        set(
            surface.ptr().as_ptr().cast(),
            FRAME_RATE,
            FRAME_RATE_DEFAULT,
        )
    };
    if status != 0 {
        log::warn!("frame rate, keeping that of the display: status {status}");
    }
}

/// Asks for the right to notify, once, when a window can show the question.
fn ask_to_notify() {
    if let Err(error) = java::post_to_main(|env, activity| {
        let class = env.get_object_class(activity)?;
        env.call_static_method(
            &class,
            jni_str!("requestNotificationPermission"),
            jni_sig!("(Landroid/app/Activity;)V"),
            &[JValue::Object(activity)],
        )?;
        Ok(())
    }) {
        log::debug!("the right to notify is asked for when a window is open: {error}");
    }
}

impl Services for AndroidServices {
    fn rendering(&self, state: slint::RenderingState) -> bool {
        match state {
            slint::RenderingState::RenderingSetup => {
                DRAWN_FRAMES_COUNT.store(0, Ordering::SeqCst);
                RENDERER_SURFACE.store(java::surface_ptr(), Ordering::SeqCst);
                request_frame_rate();
            }
            slint::RenderingState::AfterRendering => {
                // Nothing on the screen changes by itself after the first
                // frame, and the splash waits for more: each is asked for.
                let drawn = DRAWN_FRAMES_COUNT.fetch_add(1, Ordering::SeqCst) + 1;
                return drawn < DRAWN_FRAMES;
            }
            _ => {}
        }
        false
    }

    fn secret_store(&self) -> Arc<dyn pronote_store::SecretStore> {
        Arc::new(secrets::KeystoreSecretStore)
    }

    fn cache(&self) -> Result<Arc<dyn Cache>, StoreError> {
        cache()
    }

    fn notify(&self, notification: Notification) -> ServiceResult {
        notifications::post(notification)
    }

    fn open_url(&self, url: &str) -> ServiceResult {
        context_call(|env, context| {
            let address = env.new_string(url)?;
            let uri = static_call(
                env,
                jni_str!("android/net/Uri"),
                jni_str!("parse"),
                jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                &[JValue::Object(&address)],
            )?
            .l()?;
            let action = env.new_string("android.intent.action.VIEW")?;
            let intent = env.new_object(
                jni_str!("android/content/Intent"),
                jni_sig!("(Ljava/lang/String;Landroid/net/Uri;)V"),
                &[JValue::Object(&action), JValue::Object(&uri)],
            )?;
            // A document of the app reaches another app as a `content:`
            // link. The other app may read that link only through this
            // grant, and picks its type from the MIME type: the one the
            // provider of the link gives.
            let scheme = object(
                env,
                &uri,
                jni_str!("getScheme"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?;
            let scheme = java::string(env, scheme)?.unwrap_or_default();
            if scheme == "content" {
                call(
                    env,
                    &intent,
                    jni_str!("addFlags"),
                    jni_sig!("(I)Landroid/content/Intent;"),
                    &[GRANT_READ.into()],
                )?;
                let resolver = object(
                    env,
                    context,
                    jni_str!("getContentResolver"),
                    jni_sig!("()Landroid/content/ContentResolver;"),
                    &[],
                )?;
                let kind = object(
                    env,
                    &resolver,
                    jni_str!("getType"),
                    jni_sig!("(Landroid/net/Uri;)Ljava/lang/String;"),
                    &[JValue::Object(&uri)],
                )?;
                let kind = java::string(env, kind)?.unwrap_or_else(|| "*/*".to_owned());
                let kind = env.new_string(&kind)?;
                call(
                    env,
                    &intent,
                    jni_str!("setDataAndType"),
                    jni_sig!("(Landroid/net/Uri;Ljava/lang/String;)Landroid/content/Intent;"),
                    &[JValue::Object(&uri), JValue::Object(&kind)],
                )?;
            }
            start_from_context(env, context, &intent)
        })
    }

    fn share_text(&self, text: &str) -> ServiceResult {
        context_call(|env, context| {
            let action = env.new_string("android.intent.action.SEND")?;
            let send = env.new_object(
                jni_str!("android/content/Intent"),
                jni_sig!("(Ljava/lang/String;)V"),
                &[JValue::Object(&action)],
            )?;
            let kind = env.new_string("text/plain")?;
            call(
                env,
                &send,
                jni_str!("setType"),
                jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
                &[JValue::Object(&kind)],
            )?;
            extra(env, &send, "android.intent.extra.TEXT", text)?;
            let chooser = files::chooser(env, context, &send)?;
            start_from_context(env, context, &chooser)
        })
    }

    fn set_badge(&self, count: u32) -> ServiceResult {
        // Android has no badge API. Launchers that show a number derive it
        // from the app's notifications; Samsung's up to One UI 5 also took
        // this broadcast. Sending it elsewhere does nothing.
        let _ = context_call(|env, context| {
            let package = object(
                env,
                context,
                jni_str!("getPackageName"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?;
            let package = java::string(env, package)?.unwrap_or_default();
            let action = env.new_string("android.intent.action.BADGE_COUNT_UPDATE")?;
            let intent = env.new_object(
                jni_str!("android/content/Intent"),
                jni_sig!("(Ljava/lang/String;)V"),
                &[JValue::Object(&action)],
            )?;
            let name = env.new_string("badge_count")?;
            call(
                env,
                &intent,
                jni_str!("putExtra"),
                jni_sig!("(Ljava/lang/String;I)Landroid/content/Intent;"),
                &[JValue::Object(&name), (count as i32).into()],
            )?;
            extra(env, &intent, "badge_count_package_name", &package)?;
            extra(env, &intent, "badge_count_class_name", MAIN_ACTIVITY)?;
            call(
                env,
                context,
                jni_str!("sendBroadcast"),
                jni_sig!("(Landroid/content/Intent;)V"),
                &[JValue::Object(&intent)],
            )?;
            Ok(())
        });
        Ok(())
    }

    fn accent_color_argb(&self) -> Option<u32> {
        let accent = context_call(|env, context| {
            if sdk_int(env)? < ANDROID_12 {
                return Ok(None);
            }
            let resources = resources(env, context)?;
            // A public colour of the system palette since Android 12.
            system_color(env, &resources, "system_accent1_500")
        });
        match accent {
            Ok(accent) => accent,
            Err(error) => {
                log::warn!("accent colour: {error}");
                None
            }
        }
    }

    fn system_colors(&self, roles: &[&str], dark: bool) -> Option<Vec<Option<u32>>> {
        let colors = context_call(|env, context| {
            if sdk_int(env)? < ANDROID_14 {
                return Ok(None);
            }
            let resources = resources(env, context)?;
            let mode = if dark { "dark" } else { "light" };
            roles
                .iter()
                .map(|role| {
                    env.with_local_frame(8, |env| {
                        system_color(env, &resources, &format!("system_{role}_{mode}"))
                    })
                })
                .collect::<JavaResult<Vec<_>>>()
                .map(Some)
        });
        colors.unwrap_or_else(|error| {
            log::warn!("system colours: {error}");
            None
        })
    }

    fn is_dark_mode(&self) -> bool {
        let mode = context_call(|env, context| {
            let resources = object(
                env,
                context,
                jni_str!("getResources"),
                jni_sig!("()Landroid/content/res/Resources;"),
                &[],
            )?;
            let configuration = object(
                env,
                &resources,
                jni_str!("getConfiguration"),
                jni_sig!("()Landroid/content/res/Configuration;"),
                &[],
            )?;
            Ok(env
                .get_field(&configuration, jni_str!("uiMode"), jni_sig!("I"))?
                .i()?)
        });
        match mode {
            Ok(mode) => mode & NIGHT_MASK == NIGHT_YES,
            Err(error) => {
                log::warn!("night mode, keeping light: {error}");
                false
            }
        }
    }

    fn system_locale(&self) -> String {
        let locale = context_call(|env, _| {
            // The first language of the user's list is the one the system
            // shows interfaces in. `Locale.getDefault()` gives the same.
            let list = static_call(
                env,
                jni_str!("android/os/LocaleList"),
                jni_str!("getDefault"),
                jni_sig!("()Landroid/os/LocaleList;"),
                &[],
            )?
            .l()?;
            let first = object(
                env,
                &list,
                jni_str!("get"),
                jni_sig!("(I)Ljava/util/Locale;"),
                &[0.into()],
            )?;
            let tag = object(
                env,
                &first,
                jni_str!("toLanguageTag"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?;
            java::string(env, tag)?.ok_or(JavaError::Unavailable("the system language"))
        });
        locale.unwrap_or_else(|error| {
            log::warn!("system locale, keeping French: {error}");
            pronote_i18n::DEFAULT_LOCALE.to_owned()
        })
    }

    fn app_version(&self) -> String {
        let version = context_call(|env, context| {
            let package = object(
                env,
                context,
                jni_str!("getPackageName"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?;
            let manager = object(
                env,
                context,
                jni_str!("getPackageManager"),
                jni_sig!("()Landroid/content/pm/PackageManager;"),
                &[],
            )?;
            let info = object(
                env,
                &manager,
                jni_str!("getPackageInfo"),
                jni_sig!("(Ljava/lang/String;I)Landroid/content/pm/PackageInfo;"),
                &[JValue::Object(&package), 0.into()],
            )?;
            let name = env
                .get_field(
                    &info,
                    jni_str!("versionName"),
                    jni_sig!("Ljava/lang/String;"),
                )?
                .l()?;
            java::string(env, name)?.ok_or(JavaError::Unavailable("the app version"))
        });
        version.unwrap_or_else(|error| {
            log::warn!("app version, keeping the Cargo one: {error}");
            env!("CARGO_PKG_VERSION").to_owned()
        })
    }

    fn scan_qr_code(&self, on_result: ScanCallback) {
        let id = register(Pending::Scan(on_result));
        let posted = java::post_to_main(move |env, activity| {
            let class = env.get_object_class(activity)?;
            env.call_static_method(
                &class,
                jni_str!("scanQrCode"),
                jni_sig!("(Landroid/app/Activity;I)V"),
                &[JValue::Object(activity), id.into()],
            )?;
            Ok(())
        });
        if let Err(error) = posted {
            complete_scan(id, Err(error.to_string()));
        }
    }

    fn open_portal(&self, request: PortalSignIn, on_result: PortalCallback) {
        // A request the platform refuses ends before any window opens.
        let spec = match portal::spec(&request) {
            Ok(spec) => spec,
            Err(failure) => return run_on_ui(move || on_result(Err(failure))),
        };
        let id = register(Pending::Portal { request, on_result });
        let posted = java::post_to_main(move |env, activity| {
            let class = java::app_class(env, activity, BROWSER_ACTIVITY)?;
            let spec = env.new_string(&spec)?;
            env.call_static_method(
                &class,
                jni_str!("open"),
                jni_sig!("(Landroid/content/Context;ILjava/lang/String;)V"),
                &[JValue::Object(activity), id.into(), JValue::Object(&spec)],
            )?;
            Ok(())
        });
        if let Err(error) = posted {
            // The text of the Java error names the call that failed, never
            // the request: the spec stays out of it.
            log::warn!("portal sign-in: the browser did not open: {error}");
            fail_portal(id, PortalFailure::Unavailable);
        }
    }

    fn take_deep_link(&self) -> Option<Route> {
        DEEP_LINK.lock().ok()?.take()
    }

    fn web_user_agent(&self) -> Option<String> {
        // Loading the WebView provider takes a moment, the first time only.
        USER_AGENT
            .get_or_init(|| {
                context_call(|env, context| {
                    let agent = static_call(
                        env,
                        jni_str!("android/webkit/WebSettings"),
                        jni_str!("getDefaultUserAgent"),
                        jni_sig!("(Landroid/content/Context;)Ljava/lang/String;"),
                        &[JValue::Object(context)],
                    )?
                    .l()?;
                    java::string(env, agent)?.ok_or(JavaError::Unavailable("the WebView"))
                })
                .ok()
            })
            .clone()
    }

    fn schedule_background_sync(&self, interval: Duration) -> ServiceResult {
        let interval = interval.clamp(super::MIN_SYNC_INTERVAL, super::MAX_SYNC_INTERVAL);
        let millis: jlong = interval.as_millis().min(i64::MAX as u128) as jlong;
        let scheduled = context_call(|env, context| {
            let class = java::app_class(env, context, SYNC_WORKER)?;
            env.call_static_method(
                &class,
                jni_str!("schedule"),
                jni_sig!("(Landroid/content/Context;J)V"),
                &[JValue::Object(context), millis.into()],
            )?;
            Ok(())
        });
        scheduled?;
        ask_to_notify();
        Ok(())
    }

    fn cancel_background_sync(&self) -> ServiceResult {
        context_call(|env, context| {
            let class = java::app_class(env, context, SYNC_WORKER)?;
            env.call_static_method(
                &class,
                jni_str!("cancel"),
                jni_sig!("(Landroid/content/Context;)V"),
                &[JValue::Object(context)],
            )?;
            Ok(())
        })
    }

    fn on_look_changed(&self, handler: LookChangeHandler) {
        *LOOK.write().unwrap_or_else(|e| e.into_inner()) = Some(handler);
    }

    fn safe_area_top(&self) -> u32 {
        SAFE_AREA_TOP.load(Ordering::Acquire)
    }

    fn safe_area_bottom(&self) -> u32 {
        SAFE_AREA_BOTTOM.load(Ordering::Acquire)
    }

    fn on_safe_area_changed(&self, handler: SafeAreaChangeHandler) {
        *SAFE_AREA.write().unwrap_or_else(|e| e.into_inner()) = Some(handler);
    }

    fn cache_file_path(&self, name: &str) -> PathBuf {
        files::cache_file_path(name)
    }

    fn open_file(&self, path: &Path, mime_type: &str) -> ServiceResult {
        files::open(path, mime_type)
    }

    fn share_file(&self, path: &Path, mime_type: &str) -> ServiceResult {
        files::share(path, mime_type)
    }

    fn reduced_motion(&self) -> bool {
        motion::reduced()
    }

    fn snackbar_timeout_ms(&self) -> u64 {
        motion::snackbar_timeout_ms()
    }

    fn on_motion_setting_changed(&self, handler: MotionChangeHandler) {
        motion::set_handler(handler);
    }
}

/// Adds a string extra to `intent`.
fn extra(env: &mut Env<'_>, intent: &JObject<'_>, name: &str, value: &str) -> JavaResult<()> {
    let name = env.new_string(name)?;
    let value = env.new_string(value)?;
    call(
        env,
        intent,
        jni_str!("putExtra"),
        jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;"),
        &[JValue::Object(&name), JValue::Object(&value)],
    )?;
    Ok(())
}

/// Starts `intent` from the application context.
fn start_from_context(
    env: &mut Env<'_>,
    context: &JObject<'_>,
    intent: &JObject<'_>,
) -> JavaResult<()> {
    call(
        env,
        intent,
        jni_str!("addFlags"),
        jni_sig!("(I)Landroid/content/Intent;"),
        &[NEW_TASK.into()],
    )?;
    call(
        env,
        context,
        jni_str!("startActivity"),
        jni_sig!("(Landroid/content/Intent;)V"),
        &[JValue::Object(intent)],
    )?;
    Ok(())
}
