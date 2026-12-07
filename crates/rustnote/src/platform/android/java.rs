//! Access to Java from the service calls.
//!
//! Every call attaches the calling thread for its duration, takes the handle
//! it needs and returns values that hold no Java reference. The handles are
//! two:
//!
//! * the application context, given once per process by Kotlin through
//!   `NativeBridge.attach`. It stays valid when a background sync runs and
//!   the process has no activity;
//! * the Slint activity, stored at each `android_main`, for the few calls
//!   that need a window.

use std::sync::{OnceLock, RwLock};

use jni::objects::{Global, JClass, JClassLoader, JObject, JString};
use jni::refs::LoaderContext;
use jni::signature::MethodSignature;
use jni::strings::{JNIStr, JNIString};
use jni::sys::jobject;
use jni::{jni_sig, jni_str, Env, JValue, JValueOwned, JavaVM};
use slint::android::AndroidApp;

/// Why a call into Java failed.
#[derive(Debug)]
pub(crate) enum JavaError {
    /// A JNI function failed, or Java threw an exception.
    Jni(jni::errors::Error),
    /// The process has not received what the call needs.
    Unavailable(&'static str),
    /// Java took the call and refused it.
    Refused(String),
}

impl From<jni::errors::Error> for JavaError {
    fn from(error: jni::errors::Error) -> Self {
        Self::Jni(error)
    }
}

impl std::fmt::Display for JavaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            // The caught exception carries a stack trace. The exception alone
            // tells the user what went wrong.
            Self::Jni(jni::errors::Error::CaughtJavaException { name, msg, .. }) => {
                write!(f, "{name}: {msg}")
            }
            Self::Jni(error) => write!(f, "{error}"),
            Self::Unavailable(what) => write!(f, "{what} is not available yet"),
            Self::Refused(reason) => write!(f, "{reason}"),
        }
    }
}

// Kotlin reports through the jni crate's error policies, which want the
// standard error type.
impl std::error::Error for JavaError {}

pub(crate) type JavaResult<T> = Result<T, JavaError>;

/// Calls a method of `object`. `sig` comes from `jni_sig!`.
pub(crate) fn call<'e, 'o, N, S>(
    env: &mut Env<'e>,
    object: &JObject<'o>,
    name: N,
    sig: S,
    args: &[JValue],
) -> JavaResult<JValueOwned<'e>>
where
    N: AsRef<JNIStr>,
    S: AsRef<MethodSignature<'static, 'static>>,
{
    Ok(env.call_method(object, name, sig, args)?)
}

/// Calls a method of `object` that returns an object.
pub(crate) fn object<'e, 'o, N, S>(
    env: &mut Env<'e>,
    target: &JObject<'o>,
    name: N,
    sig: S,
    args: &[JValue],
) -> JavaResult<JObject<'e>>
where
    N: AsRef<JNIStr>,
    S: AsRef<MethodSignature<'static, 'static>>,
{
    Ok(call(env, target, name, sig, args)?.l()?)
}

/// Calls a static method of a framework class, named like `java/lang/String`.
pub(crate) fn static_call<'e, C, N, S>(
    env: &mut Env<'e>,
    class: C,
    name: N,
    sig: S,
    args: &[JValue],
) -> JavaResult<JValueOwned<'e>>
where
    C: AsRef<JNIStr>,
    N: AsRef<JNIStr>,
    S: AsRef<MethodSignature<'static, 'static>>,
{
    Ok(env.call_static_method(class, name, sig, args)?)
}

/// The application context, valid for the whole process.
static CONTEXT: OnceLock<Global<JObject<'static>>> = OnceLock::new();

/// The Slint activity of the current `android_main`, or `None` between two
/// activities.
static ACTIVITY: RwLock<Option<AndroidApp>> = RwLock::new(None);

fn activity() -> Option<AndroidApp> {
    ACTIVITY.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether the Slint activity is up, so that the interface is running in
/// this process.
pub(crate) fn has_activity() -> bool {
    ACTIVITY.read().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Whether a Java reference is `null`.
pub(crate) fn is_null(value: &JObject<'_>) -> bool {
    value.as_raw().is_null()
}

/// Keeps the context that Kotlin hands over at process start.
pub(crate) fn attach(env: &mut Env<'_>, context: &JObject<'_>) -> JavaResult<()> {
    if CONTEXT.get().is_some() {
        return Ok(());
    }
    let context = object(
        env,
        context,
        jni_str!("getApplicationContext"),
        jni_sig!("()Landroid/content/Context;"),
        &[],
    )?;
    if is_null(&context) {
        return Err(JavaError::Unavailable("the application context"));
    }
    let _ = CONTEXT.set(env.new_global_ref(context)?);
    Ok(())
}

/// Absolute path of the app's private files directory.
pub(crate) fn files_dir(env: &mut Env<'_>) -> JavaResult<String> {
    let context = CONTEXT
        .get()
        .ok_or(JavaError::Unavailable("the application context"))?;
    let dir = object(
        env,
        context,
        jni_str!("getFilesDir"),
        jni_sig!("()Ljava/io/File;"),
        &[],
    )?;
    let path = object(
        env,
        &dir,
        jni_str!("getAbsolutePath"),
        jni_sig!("()Ljava/lang/String;"),
        &[],
    )?;
    string(env, path)?.ok_or(JavaError::Unavailable("the files directory"))
}

/// Absolute path of the app's private cache directory. The system creates
/// it when it is missing, and may empty it for storage space.
pub(crate) fn cache_dir(env: &mut Env<'_>) -> JavaResult<String> {
    let context = CONTEXT
        .get()
        .ok_or(JavaError::Unavailable("the application context"))?;
    let dir = object(
        env,
        context,
        jni_str!("getCacheDir"),
        jni_sig!("()Ljava/io/File;"),
        &[],
    )?;
    if is_null(&dir) {
        return Err(JavaError::Unavailable("the cache directory"));
    }
    let path = object(
        env,
        &dir,
        jni_str!("getAbsolutePath"),
        jni_sig!("()Ljava/lang/String;"),
        &[],
    )?;
    string(env, path)?.ok_or(JavaError::Unavailable("the cache directory"))
}

/// `ContentResolver` of the app, which reads the settings and the type of a
/// `content:` link.
pub(crate) fn content_resolver<'e>(env: &mut Env<'e>) -> JavaResult<JObject<'e>> {
    let context = CONTEXT
        .get()
        .ok_or(JavaError::Unavailable("the application context"))?;
    object(
        env,
        context,
        jni_str!("getContentResolver"),
        jni_sig!("()Landroid/content/ContentResolver;"),
        &[],
    )
}

/// Records the activity that `android_main` runs for.
pub(crate) fn set_activity(app: AndroidApp) {
    *ACTIVITY.write().unwrap_or_else(|e| e.into_inner()) = Some(app);
}

/// Forgets the activity, once `android_main` has returned.
pub(crate) fn clear_activity() {
    *ACTIVITY.write().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The Java VM of the process.
fn vm() -> JavaResult<JavaVM> {
    // Kotlin's first native call sets the jni crate's singleton.
    if let Ok(vm) = JavaVM::singleton() {
        return Ok(vm);
    }
    let app = activity().ok_or(JavaError::Unavailable("the app"))?;
    // SAFETY: `AndroidApp::vm_as_ptr` documents its result as the Java VM of
    // the running process, which outlives every call of this module.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    Ok(vm)
}

/// Runs `f` on the calling thread with the application context.
pub(crate) fn with_context<T>(
    f: impl FnOnce(&mut Env<'_>, &JObject<'_>) -> JavaResult<T>,
) -> Result<T, JavaError> {
    let context = CONTEXT
        .get()
        .ok_or(JavaError::Unavailable("the application context"))?;
    vm()?.attach_current_thread(|env| f(env, context))
}

/// Posts `f` to the Java main thread with the Slint activity. Its caller has
/// returned by the time it runs, so `f` reports its own failure.
pub(crate) fn post_to_main(
    f: impl FnOnce(&mut Env<'_>, &JObject<'_>) -> JavaResult<()> + Send + 'static,
) -> Result<(), JavaError> {
    let app = activity().ok_or(JavaError::Unavailable("the app window"))?;
    if app.activity_as_ptr().is_null() {
        return Err(JavaError::Unavailable("the app window"));
    }
    // The closure takes the handle, so the activity outlives its call.
    app.clone().run_on_java_main_thread(Box::new(move || {
        if let Err(error) = with_activity(&app, f) {
            log::error!("call on the Java main thread failed: {error}");
        }
    }));
    Ok(())
}

/// The surface the interface draws in, once the window exists and until it
/// closes. A window closes when the app goes to the background.
pub(super) fn surface() -> Option<slint::android::android_activity::ndk::native_window::NativeWindow>
{
    activity().and_then(|app| app.native_window())
}

/// The surface the interface draws in, as the pointer that tells it from
/// the one before. Null while the window has none.
pub(super) fn surface_ptr() -> *mut std::ffi::c_void {
    surface().map_or(std::ptr::null_mut(), |window| window.ptr().as_ptr().cast())
}

fn with_activity<T>(
    app: &AndroidApp,
    f: impl FnOnce(&mut Env<'_>, &JObject<'_>) -> JavaResult<T>,
) -> Result<T, JavaError> {
    // `as_cast_raw` borrows the raw reference, so it needs its address.
    let pointer: jobject = app.activity_as_ptr().cast();
    if pointer.is_null() {
        return Err(JavaError::Unavailable("the app window"));
    }
    // SAFETY: same pointer as in `vm`, read from the same activity handle.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(move |env| {
        // SAFETY: `AndroidApp::activity_as_ptr` is a global reference that
        // `app` keeps alive for this closure, and `as_cast_raw` only borrows
        // it: the reference is never deleted here.
        let activity = unsafe { env.as_cast_raw::<Global<JObject>>(&pointer)? };
        f(env, activity.as_ref())
    })
}

/// Loads a class of the application. `find_class` only reaches the system
/// classes from a native thread, so the app's own class loader loads them.
pub(crate) fn app_class<'local>(
    env: &mut Env<'local>,
    context: &JObject<'_>,
    name: &str,
) -> JavaResult<JClass<'local>> {
    let loader = object(
        env,
        context,
        jni_str!("getClassLoader"),
        jni_sig!("()Ljava/lang/ClassLoader;"),
        &[],
    )?;
    let loader = env.cast_local::<JClassLoader>(loader)?;
    let class = LoaderContext::Loader(&loader).load_class(env, JNIString::from(name), false)?;
    Ok(class)
}

/// Id of an application resource, as `R.<kind>.<name>` gives it.
pub(crate) fn resource_id(
    env: &mut Env<'_>,
    context: &JObject<'_>,
    kind: &str,
    name: &str,
) -> JavaResult<i32> {
    let class = app_class(env, context, &format!("dev.appolon.rustnote.R${kind}"))?;
    let id = env
        .get_static_field(&class, JNIString::from(name), jni_sig!("I"))?
        .i()?;
    Ok(id)
}

/// Reads a `CharSequence` as text. A Java `null` gives `None`.
pub(crate) fn string(env: &mut Env<'_>, value: JObject<'_>) -> JavaResult<Option<String>> {
    if is_null(&value) {
        return Ok(None);
    }
    let text = object(
        env,
        &value,
        jni_str!("toString"),
        jni_sig!("()Ljava/lang/String;"),
        &[],
    )?;
    let text = env.cast_local::<JString>(text)?;
    Ok(Some(text.try_to_string(env)?))
}
