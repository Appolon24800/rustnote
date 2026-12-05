//! What the system asks of the interface: no animation, or more time to act.
//!
//! Slint animates on its own and the system scales nothing of it, so the app
//! reads the setting that removes the animations of the system, and the
//! timeout the accessibility settings recommend. Kotlin reports each change
//! of either.

use std::sync::atomic::AtomicBool;
use std::sync::RwLock;

use jni::sys::jint;
use jni::{jni_sig, jni_str, Env, JValue};

use super::java::{self, call, object, static_call, JavaError, JavaResult};
use super::Handler;
use crate::platform::DEFAULT_SNACKBAR_TIMEOUT_MS;

/// `Build.VERSION_CODES.Q`: the accessibility settings recommend a timeout
/// from there on.
const ANDROID_10: jint = 29;
/// `AccessibilityManager.FLAG_CONTENT_TEXT | FLAG_CONTENT_CONTROLS`: what a
/// snackbar shows, a line and its action.
const SNACKBAR_CONTENT: jint = 0x2 | 0x4;

/// The handler of the UI for a change of the motion setting.
static MOTION: RwLock<Option<Handler>> = RwLock::new(None);
/// Set while a motion change waits on the Slint thread, so that a burst of
/// changes wakes the handler once.
static MOTION_PENDING: AtomicBool = AtomicBool::new(false);

/// Keeps `handler` for the rest of the process.
pub(crate) fn set_handler(handler: Handler) {
    *MOTION.write().unwrap_or_else(|e| e.into_inner()) = Some(handler);
}

/// A setting of motion or of the recommended timeout changed: the system
/// may now remove its animations or no longer does, and a snackbar may
/// have to stay longer. The UI is woken and reads both again.
pub(crate) fn setting_changed() {
    super::wake_ui(&MOTION, &MOTION_PENDING, "motion setting");
}

/// [`super::Services::reduced_motion`].
pub(crate) fn reduced() -> bool {
    let scale = super::context_call(|env, _| animator_scale(env));
    match scale {
        // The scale is 1.0 unless the user changed it, and 0.0 without
        // animations.
        Ok(scale) => scale == 0.0,
        Err(error) => {
            log::warn!("animator duration scale, keeping motion: {error}");
            false
        }
    }
}

/// [`super::Services::snackbar_timeout_ms`].
pub(crate) fn snackbar_timeout_ms() -> u64 {
    let default = DEFAULT_SNACKBAR_TIMEOUT_MS;
    let timeout = super::context_call(|env, context| {
        if super::sdk_int(env)? < ANDROID_10 {
            return Ok(None);
        }
        // `Context.ACCESSIBILITY_SERVICE`
        let service = env.new_string("accessibility")?;
        let manager = object(
            env,
            context,
            jni_str!("getSystemService"),
            jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
            &[JValue::Object(&service)],
        )?;
        if java::is_null(&manager) {
            return Ok(None);
        }
        let millis = call(
            env,
            &manager,
            jni_str!("getRecommendedTimeoutMillis"),
            jni_sig!("(II)I"),
            &[(default as jint).into(), SNACKBAR_CONTENT.into()],
        )?
        .i()?;
        // A negative answer is not a timeout. The system gives at least the
        // duration it is asked about.
        Ok(u64::try_from(millis).ok())
    });
    match timeout {
        Ok(Some(millis)) => millis,
        Ok(None) => default,
        Err(error) => {
            log::warn!("snackbar timeout, keeping the default: {error}");
            default
        }
    }
}

/// The animator duration scale of the system settings: the factor the
/// system applies to the duration of each of its animations.
fn animator_scale(env: &mut Env<'_>) -> JavaResult<f32> {
    let resolver = java::content_resolver(env)?;
    // `Settings.Global.ANIMATOR_DURATION_SCALE`, read from the class so that
    // the key cannot differ from the one the system writes.
    let key = env
        .get_static_field(
            jni_str!("android/provider/Settings$Global"),
            jni_str!("ANIMATOR_DURATION_SCALE"),
            jni_sig!("Ljava/lang/String;"),
        )?
        .l()?;
    let key = java::string(env, key)?.ok_or(JavaError::Unavailable(
        "the animator duration scale setting",
    ))?;
    let key = env.new_string(key)?;
    Ok(static_call(
        env,
        jni_str!("android/provider/Settings$Global"),
        jni_str!("getFloat"),
        jni_sig!("(Landroid/content/ContentResolver;Ljava/lang/String;F)F"),
        &[
            JValue::Object(&resolver),
            JValue::Object(&key),
            1.0f32.into(),
        ],
    )?
    .f()?)
}
