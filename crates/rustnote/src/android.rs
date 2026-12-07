//! Entry points the JVM loads from `librustnote.so`.
//!
//! [`android_main`] is the application: Slint owns the activity's event loop
//! and the rest is shared with the desktop build through [`crate::launch`].
//!
//! The other functions are the `external` methods of Kotlin's `NativeBridge`
//! object, and of its `NativeDebug` object in a debug build. They run on the
//! thread Kotlin calls them from, mostly the Java main thread, and only
//! forward to [`crate::platform::android`]. A failure there is logged and
//! gives Kotlin the default value, so that a lost report never takes the
//! interface down.

use jni::errors::LogErrorAndDefault;
use jni::objects::{JObject, JString};
use jni::sys::{jboolean, jint};
use jni::EnvUnowned;

use crate::platform::android::{self, JavaResult};

/// What Kotlin does when the work cannot run because the call into the
/// library failed: try again later.
const SYNC_RETRY: jint = 1;

// The Rust ABI is the one `android-activity` calls this entry point with.
#[unsafe(no_mangle)]
pub fn android_main(app: slint::android::AndroidApp) {
    android::start(app.clone());
    slint::android::init(app).expect("Slint Android initialisation");
    if let Err(e) = crate::launch() {
        log::error!("rustnote stopped: {e:#}");
    }
    android::stop();
}

/// Kotlin calls it once per process with the application context, before any
/// other native method.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_appolon_rustnote_NativeBridge_attach<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    context: JObject<'caller>,
) {
    unowned
        .with_env(|env| android::attach(env, &context))
        .resolve::<LogErrorAndDefault>();
}

/// One background sync, started by WorkManager. Returns the code of
/// `Outcome`: `0` is done, `1` asks for another run later, `2` cannot
/// succeed before the user acts.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_appolon_rustnote_NativeBridge_nativeSync<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
) -> jint {
    unowned
        .with_env(|_| -> JavaResult<Option<jint>> { Ok(Some(android::background_sync().code())) })
        .resolve::<LogErrorAndDefault>()
        .unwrap_or(SYNC_RETRY)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_appolon_rustnote_NativeBridge_onQrResult<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    id: jint,
    content: JString<'caller>,
) {
    unowned
        .with_env(|env| -> JavaResult<()> {
            android::qr_result(id, text(env, &content)?);
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
}

/// Kotlin reports the outcome of a portal sign-in: `code` is one of the
/// `PORTAL_*` constants of `NativeBridge`. A success carries the page the
/// handoff was read on, its cookies and the handoff; the other codes carry
/// nothing.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_appolon_rustnote_NativeBridge_onPortalResult<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    id: jint,
    code: jint,
    url: JString<'caller>,
    cookies: JString<'caller>,
    handoff: JString<'caller>,
    reason: JString<'caller>,
) {
    unowned
        .with_env(|env| -> JavaResult<()> {
            android::portal_result(
                id,
                code,
                text(env, &url)?,
                text(env, &cookies)?,
                text(env, &handoff)?,
                text(env, &reason)?,
            );
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_appolon_rustnote_NativeBridge_onDeepLink<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    url: JString<'caller>,
) {
    unowned
        .with_env(|env| -> JavaResult<()> {
            if let Some(url) = text(env, &url)? {
                android::deep_link(url);
            }
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
}

/// The system changed its look or its language while the activity is up.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_appolon_rustnote_NativeBridge_onConfigurationChanged<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
) {
    unowned
        .with_env(|_| -> JavaResult<()> {
            android::look_changed();
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
}

/// The activity read the window insets: `top` pixels of status bar and
/// `bottom` pixels of navigation bar cover the window.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_appolon_rustnote_NativeBridge_onSafeAreaChanged<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    top: jint,
    bottom: jint,
) {
    unowned
        .with_env(|_| -> JavaResult<()> {
            android::safe_area_changed(top.max(0) as u32, bottom.max(0) as u32);
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
}

/// The window of the activity got the surface the interface draws in.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_appolon_rustnote_NativeBridge_onSurfaceCreated<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    surface: JObject<'caller>,
) {
    unowned
        .with_env(|env| android::surface_created(env, &surface))
        .resolve::<LogErrorAndDefault>();
}

/// The window of the activity lost its surface.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_appolon_rustnote_NativeBridge_onSurfaceDestroyed<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
) {
    unowned
        .with_env(|_| -> JavaResult<()> {
            android::surface_destroyed();
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
}

/// Whether the interface drew its frames on the surface the window has:
/// `JNI_TRUE` or `JNI_FALSE`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_appolon_rustnote_NativeBridge_framesDrawn<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
) -> jboolean {
    unowned
        .with_env(|_| -> JavaResult<jboolean> { Ok(android::frames_drawn().into()) })
        .resolve::<LogErrorAndDefault>()
}

/// The system changed its animator duration scale or its recommended
/// accessibility timeouts while the activity is up.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_appolon_rustnote_NativeBridge_onMotionSettingChanged<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
) {
    unowned
        .with_env(|_| -> JavaResult<()> {
            android::motion_setting_changed();
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
}

/// Debug builds only: starts a service probe. See `platform::android::probe`.
#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_appolon_rustnote_NativeDebug_probe<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    spec: JString<'caller>,
) {
    unowned
        .with_env(|env| -> JavaResult<()> {
            if let Some(spec) = text(env, &spec)? {
                android::start_probe(spec);
            }
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
}

/// Debug builds only: saves an account for the background sync. Returns
/// what was saved, or why nothing was.
#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_appolon_rustnote_NativeDebug_addAccount<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    address: JString<'caller>,
    space: JString<'caller>,
    login: JString<'caller>,
    password: JString<'caller>,
) -> JString<'caller> {
    unowned
        .with_env(|env| -> JavaResult<JString<'caller>> {
            let read = |value: &JString<'caller>| text(env, value).map(Option::unwrap_or_default);
            let saved = android::add_account(
                &read(&address)?,
                &read(&space)?,
                &read(&login)?,
                &read(&password)?,
            );
            Ok(env.new_string(saved)?)
        })
        .resolve::<LogErrorAndDefault>()
}

/// Reads a Java string that may be `null`.
fn text(env: &jni::Env<'_>, value: &JString<'_>) -> JavaResult<Option<String>> {
    if value.as_raw().is_null() {
        return Ok(None);
    }
    Ok(Some(value.try_to_string(env)?))
}
