//! Services on Android, reached from Rust through JNI.
//!
//! `AndroidServices` holds nothing that needs the Java VM. Each call attaches
//! the calling thread, makes a few JNI calls with the handles of [`jni`] and
//! returns. The two calls that wait for the user, the QR scan and the
//! in-app browser, hand their result to a callback on the Slint thread.
//!
//! Kotlin reaches Rust through [`attach`] and the report functions below,
//! which `crate::android` exports as native methods.

mod java;
mod notifications;
#[cfg(debug_assertions)]
mod probe;
mod secrets;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use std::sync::{LazyLock, Mutex, OnceLock};

use jni::objects::JObject;
use jni::sys::jint;
use jni::{jni_sig, jni_str, Env, JValue};
use slint::android::AndroidApp;

use self::java::{call, object, static_call};
pub(crate) use self::java::{JavaError, JavaResult};
use super::{BrowserCallback, BrowserSession, Notification, ScanCallback, ServiceResult, Services};

/// `Build.VERSION_CODES.S`: Material You palettes and their resources.
const ANDROID_12: jint = 31;
/// `Configuration.UI_MODE_NIGHT_MASK` and `UI_MODE_NIGHT_YES`.
const NIGHT_MASK: jint = 0x30;
const NIGHT_YES: jint = 0x20;
/// `Intent.FLAG_ACTIVITY_NEW_TASK`: needed when starting from the application context.
const NEW_TASK: jint = 0x1000_0000;

const MAIN_ACTIVITY: &str = "dev.appolon.rustnote.MainActivity";
const BROWSER_ACTIVITY: &str = "dev.appolon.rustnote.BrowserActivity";
const SYNC_WORKER: &str = "dev.appolon.rustnote.SyncWorker";

const SCAN_CANCELLED: &str = "QR scan cancelled";
const BROWSER_CLOSED: &str = "browser closed before the sign-in page loaded";

/// Services on Android. Each call reads the process-wide handles of [`jni`].
pub struct AndroidServices;

impl AndroidServices {
    pub fn new() -> Self {
        Self
    }
}

/// Waits for Java to report. One entry per request in flight.
enum Pending {
    Scan(ScanCallback),
    Browser(BrowserCallback),
}

static PENDING: LazyLock<Mutex<Vec<(i32, Pending)>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static NEXT_REQUEST: AtomicI32 = AtomicI32::new(1);
/// Links the activity received and the app has not read yet.
static DEEP_LINKS: LazyLock<Mutex<VecDeque<String>>> =
    LazyLock::new(|| Mutex::new(VecDeque::new()));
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
            Pending::Browser(_) => complete_browser(id, Err("the app window closed".to_owned())),
        }
    }
}

/// Starts a service probe on a native thread. Debug builds only.
#[cfg(debug_assertions)]
pub(crate) fn start_probe(spec: String) -> String {
    probe::start(spec)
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

/// Hands the outcome of the in-app browser to the app. `None` for `url` is a
/// browser closed before reaching the stop address.
pub(crate) fn browser_result(id: i32, url: Option<String>, cookies: Option<String>) {
    let result = match url {
        Some(url) => Ok(BrowserSession {
            url,
            cookies: cookies.unwrap_or_default(),
        }),
        None => Err(BROWSER_CLOSED.to_owned()),
    };
    complete_browser(id, result);
}

/// Queues a link the activity was asked to open.
pub(crate) fn deep_link(url: String) {
    if let Ok(mut links) = DEEP_LINKS.lock() {
        links.push_back(url);
    }
}

/// Runs one background sync for WorkManager. There is nothing to refresh
/// until the data layer exists, so it only records the run.
pub fn background_sync() -> ServiceResult {
    log::info!("background sync: nothing to refresh yet");
    Ok(())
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

fn complete_browser(id: i32, result: Result<BrowserSession, String>) {
    if let Some(Pending::Browser(callback)) = take_pending(id) {
        run_on_ui(move || callback(result));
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

impl Services for AndroidServices {
    fn secret_store(&self) -> Arc<dyn pronote_store::SecretStore> {
        Arc::new(secrets::KeystoreSecretStore)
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
            let title = notifications::resource_string(env, context, "share_title")?;
            let title = env.new_string(&title)?;
            let chooser = static_call(
                env,
                jni_str!("android/content/Intent"),
                jni_str!("createChooser"),
                jni_sig!(
                    "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;"
                ),
                &[JValue::Object(&send), JValue::Object(&title)],
            )?
            .l()?;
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
            let resources = object(
                env,
                context,
                jni_str!("getResources"),
                jni_sig!("()Landroid/content/res/Resources;"),
                &[],
            )?;
            // The system palette is not a public API: its entries are named
            // resources of the framework.
            let (name, kind, package) = (
                env.new_string("system_accent1_500")?,
                env.new_string("color")?,
                env.new_string("android")?,
            );
            let id = call(
                env,
                &resources,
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
                &resources,
                jni_str!("getColor"),
                jni_sig!("(ILandroid/content/res/Resources$Theme;)I"),
                &[id.into(), JValue::Object(&JObject::null())],
            )?
            .i()?;
            Ok(Some(color as u32))
        });
        match accent {
            Ok(accent) => accent,
            Err(error) => {
                log::warn!("accent colour: {error}");
                None
            }
        }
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
            // `android.os.LocaleList.getDefault` follows the user's language
            // list; the first entry is the language of the interface. Its
            // `java.util` twin is the framework's own class, outside the SDK.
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

    fn open_in_app_browser(&self, url: &str, stop_prefix: &str, on_result: BrowserCallback) {
        let id = register(Pending::Browser(on_result));
        let (url, stop_prefix) = (url.to_owned(), stop_prefix.to_owned());
        let posted = java::post_to_main(move |env, activity| {
            let class = java::app_class(env, activity, BROWSER_ACTIVITY)?;
            let url = env.new_string(&url)?;
            let stop_prefix = env.new_string(&stop_prefix)?;
            env.call_static_method(
                &class,
                jni_str!("open"),
                jni_sig!("(Landroid/content/Context;ILjava/lang/String;Ljava/lang/String;)V"),
                &[
                    JValue::Object(activity),
                    id.into(),
                    JValue::Object(&url),
                    JValue::Object(&stop_prefix),
                ],
            )?;
            Ok(())
        });
        if let Err(error) = posted {
            complete_browser(id, Err(error.to_string()));
        }
    }

    fn take_deep_link(&self) -> Option<String> {
        DEEP_LINKS.lock().ok()?.pop_front()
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

    fn schedule_background_sync(&self) -> ServiceResult {
        context_call(|env, context| {
            let class = java::app_class(env, context, SYNC_WORKER)?;
            env.call_static_method(
                &class,
                jni_str!("schedule"),
                jni_sig!("(Landroid/content/Context;)V"),
                &[JValue::Object(context)],
            )?;
            Ok(())
        })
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
