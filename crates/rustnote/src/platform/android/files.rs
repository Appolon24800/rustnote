//! Files of the app handed to other apps.
//!
//! Another app cannot read a path in the private storage of this one, and
//! since Android 7 an intent cannot carry a `file:` link. The file goes as
//! a `content:` link of the app's `FileProvider`, which the manifest
//! declares over the downloads directory of the cache, and the intent lends
//! the receiver the right to read that link. The receiver streams the file
//! through the provider and never learns where it is.

use std::path::{Path, PathBuf};

use jni::objects::JObject;
use jni::{jni_sig, jni_str, Env, JValue};

use super::java::{self, call, object, static_call, JavaError, JavaResult};
use super::GRANT_READ;
use crate::platform::{download_name, DOWNLOADS_DIR, NO_APP_FOR_FILE};

/// The provider the manifest declares, a class of AndroidX.
const FILE_PROVIDER: &str = "androidx.core.content.FileProvider";
/// The authority the manifest gives it, after the application id.
const AUTHORITY_SUFFIX: &str = ".files";
/// What the system throws for an intent that no enabled app can handle.
const NO_ACTIVITY: &str = "android.content.ActivityNotFoundException";
/// How the file provider (`androidx.core`) says that a path is outside the
/// directories it serves.
const OUTSIDE_ROOTS: [&str; 3] = [
    "Failed to find configured root",
    "Unable to find configured root",
    "Resolved path jumped beyond configured root",
];

/// [`super::Services::cache_file_path`]: under the directory of the cache
/// that the provider serves, nowhere else.
pub(crate) fn cache_file_path(name: &str) -> PathBuf {
    let cache = java::with_context(|env, _| java::cache_dir(env));
    let root = match cache {
        Ok(dir) => PathBuf::from(dir),
        Err(error) => {
            log::warn!("cache directory, using a temporary one: {error}");
            std::env::temp_dir()
        }
    };
    let dir = root.join(DOWNLOADS_DIR);
    if let Err(error) = std::fs::create_dir_all(&dir) {
        log::warn!("download directory {}: {error}", dir.display());
    }
    dir.join(download_name(name))
}

/// [`super::Services::open_file`]: the file opens in the app the system
/// picks for its type, or in a chooser when several match.
pub(crate) fn open(path: &Path, mime_type: &str) -> Result<(), String> {
    java::with_context(|env, context| {
        let uri = content_uri(env, context, path)?;
        let resolver = java::content_resolver(env)?;
        let kind = file_type(env, &resolver, &uri, mime_type)?;
        let view = env.new_string("android.intent.action.VIEW")?;
        let intent = env.new_object(
            jni_str!("android/content/Intent"),
            jni_sig!("(Ljava/lang/String;)V"),
            &[JValue::Object(&view)],
        )?;
        call(
            env,
            &intent,
            jni_str!("setDataAndType"),
            jni_sig!("(Landroid/net/Uri;Ljava/lang/String;)Landroid/content/Intent;"),
            &[JValue::Object(&uri), JValue::Object(&kind)],
        )?;
        lend(env, &intent)?;
        super::start_from_context(env, context, &intent)
    })
    .map_err(|error| explain(error, path, mime_type))
}

/// [`super::Services::share_file`]: the system share sheet lists the apps
/// that take a file of that type.
pub(crate) fn share(path: &Path, mime_type: &str) -> Result<(), String> {
    java::with_context(|env, context| {
        let uri = content_uri(env, context, path)?;
        let resolver = java::content_resolver(env)?;
        let kind = file_type(env, &resolver, &uri, mime_type)?;
        let action = env.new_string("android.intent.action.SEND")?;
        let send = env.new_object(
            jni_str!("android/content/Intent"),
            jni_sig!("(Ljava/lang/String;)V"),
            &[JValue::Object(&action)],
        )?;
        call(
            env,
            &send,
            jni_str!("setType"),
            jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
            &[JValue::Object(&kind)],
        )?;
        let stream = env.new_string("android.intent.extra.STREAM")?;
        call(
            env,
            &send,
            jni_str!("putExtra"),
            jni_sig!("(Ljava/lang/String;Landroid/os/Parcelable;)Landroid/content/Intent;"),
            &[JValue::Object(&stream), JValue::Object(&uri)],
        )?;
        // The grant goes with the data the intent carries. The stream
        // becomes that data here, so the app the user picks receives the
        // grant, which this one cannot give it in advance.
        let label = env.new_string(download_name(&path.to_string_lossy()))?;
        let clip = static_call(
            env,
            jni_str!("android/content/ClipData"),
            jni_str!("newRawUri"),
            jni_sig!("(Ljava/lang/CharSequence;Landroid/net/Uri;)Landroid/content/ClipData;"),
            &[JValue::Object(&label), JValue::Object(&uri)],
        )?
        .l()?;
        call(
            env,
            &send,
            jni_str!("setClipData"),
            jni_sig!("(Landroid/content/ClipData;)V"),
            &[JValue::Object(&clip)],
        )?;
        lend(env, &send)?;
        let sheet = chooser(env, context, &send)?;
        super::start_from_context(env, context, &sheet)
    })
    .map_err(|error| explain(error, path, mime_type))
}

/// The share sheet for an intent that carries something to send, titled as
/// the app names sharing.
pub(crate) fn chooser<'e>(
    env: &mut Env<'e>,
    context: &JObject<'_>,
    send: &JObject<'_>,
) -> JavaResult<JObject<'e>> {
    let title = super::notifications::resource_string(env, context, "share_title")?;
    let title = env.new_string(&title)?;
    Ok(static_call(
        env,
        jni_str!("android/content/Intent"),
        jni_str!("createChooser"),
        jni_sig!("(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;"),
        &[JValue::Object(send), JValue::Object(&title)],
    )?
    .l()?)
}

/// The `content:` link that stands for the file in an intent. Only a file
/// that exists under the downloads directory has one: the provider serves
/// no other path.
fn content_uri<'e>(
    env: &mut Env<'e>,
    context: &JObject<'_>,
    path: &Path,
) -> JavaResult<JObject<'e>> {
    let text = path
        .to_str()
        .ok_or_else(|| JavaError::Refused("the file name is not valid text".to_owned()))?;
    if !path.is_file() {
        return Err(JavaError::Refused(format!("{text} does not exist")));
    }
    let package = object(
        env,
        context,
        jni_str!("getPackageName"),
        jni_sig!("()Ljava/lang/String;"),
        &[],
    )?;
    let package = java::string(env, package)?.unwrap_or_default();
    let authority = env.new_string(format!("{package}{AUTHORITY_SUFFIX}"))?;
    let file = env.new_string(text)?;
    let file = env.new_object(
        jni_str!("java/io/File"),
        jni_sig!("(Ljava/lang/String;)V"),
        &[JValue::Object(&file)],
    )?;
    let class = java::app_class(env, context, FILE_PROVIDER)?;
    Ok(env
        .call_static_method(
            &class,
            jni_str!("getUriForFile"),
            jni_sig!(
                "(Landroid/content/Context;Ljava/lang/String;Ljava/io/File;)Landroid/net/Uri;"
            ),
            &[
                JValue::Object(context),
                JValue::Object(&authority),
                JValue::Object(&file),
            ],
        )?
        .l()?)
}

/// The type the receiver is told, as a Java string: `mime_type`, or else
/// what the provider reads from the file name. `*/*` when the name has no
/// known extension.
fn file_type<'e>(
    env: &mut Env<'e>,
    resolver: &JObject<'_>,
    uri: &JObject<'_>,
    mime_type: &str,
) -> JavaResult<JObject<'e>> {
    let kind = if mime_type.is_empty() {
        let kind = object(
            env,
            resolver,
            jni_str!("getType"),
            jni_sig!("(Landroid/net/Uri;)Ljava/lang/String;"),
            &[JValue::Object(uri)],
        )?;
        java::string(env, kind)?.unwrap_or_else(|| "*/*".to_owned())
    } else {
        mime_type.to_owned()
    };
    Ok(env.new_string(kind)?.into())
}

/// Lends the receiver of `intent` the right to read the link it carries,
/// for as long as the receiving activity is up.
fn lend(env: &mut Env<'_>, intent: &JObject<'_>) -> JavaResult<()> {
    call(
        env,
        intent,
        jni_str!("addFlags"),
        jni_sig!("(I)Landroid/content/Intent;"),
        &[GRANT_READ.into()],
    )?;
    Ok(())
}

/// The failure in words that tell the user what went wrong. The exception
/// of the system names the intent and its flags instead.
fn explain(error: JavaError, path: &Path, mime_type: &str) -> String {
    let caught = match &error {
        JavaError::Jni(jni::errors::Error::CaughtJavaException { name, msg, .. }) => {
            Some((name.as_str(), msg.as_str()))
        }
        _ => None,
    };
    match caught {
        // The system finds no activity for the intent, and says so by
        // throwing when it is started.
        Some((NO_ACTIVITY, _)) => {
            if mime_type.is_empty() {
                format!("{NO_APP_FOR_FILE} this kind of file")
            } else {
                format!("{NO_APP_FOR_FILE} a {mime_type} file")
            }
        }
        Some(("java.lang.IllegalArgumentException", msg))
            if OUTSIDE_ROOTS.iter().any(|start| msg.starts_with(start)) =>
        {
            format!(
                "{} is not in the downloads of the cache, the one directory other apps can read",
                path.display()
            )
        }
        _ => error.to_string(),
    }
}
