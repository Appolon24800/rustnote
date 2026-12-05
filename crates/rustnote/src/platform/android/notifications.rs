//! Notifications and their channels.
//!
//! The channels exist in the system settings as soon as the app posts its
//! first notification. Tapping a notification opens the activity with a
//! `rustnote://<page>` link, which Kotlin hands to [`super::deep_link`].

use std::sync::OnceLock;

use jni::objects::JObject;
use jni::sys::jint;
use jni::{jni_sig, jni_str, Env, JValue};

use super::java::{self, call, object, resource_id, static_call, JavaError, JavaResult};
use crate::platform::{Channel, Notification};

/// The channels with the resource naming each, in the order the system
/// settings list them.
const CHANNELS: [(Channel, &str, jint); 7] = [
    (Channel::Grades, "channel_grades", IMPORTANCE_DEFAULT),
    (Channel::Homework, "channel_homework", IMPORTANCE_DEFAULT),
    (
        Channel::Attendance,
        "channel_attendance",
        IMPORTANCE_DEFAULT,
    ),
    (Channel::Timetable, "channel_timetable", IMPORTANCE_DEFAULT),
    (Channel::News, "channel_news", IMPORTANCE_DEFAULT),
    (Channel::Messages, "channel_messages", IMPORTANCE_DEFAULT),
    (Channel::Sync, "channel_sync", IMPORTANCE_LOW),
];
/// `NotificationManager.IMPORTANCE_*`: the default makes a sound, low does not.
const IMPORTANCE_DEFAULT: jint = 3;
const IMPORTANCE_LOW: jint = 2;
/// `PendingIntent.FLAG_UPDATE_CURRENT | FLAG_IMMUTABLE`.
const PENDING_FLAGS: jint = 0x0800_0000 | 0x0400_0000;
/// `Intent.FLAG_ACTIVITY_CLEAR_TOP | FLAG_ACTIVITY_SINGLE_TOP`: the activity
/// that exists gets the link, and what was above it closes.
const OPEN_FLAGS: jint = 0x0400_0000 | 0x2000_0000;

/// Set once the channels exist.
static CHANNELS_CREATED: OnceLock<()> = OnceLock::new();

/// Posts the notification. Fails when the user turned notifications off.
pub(crate) fn post(notification: Notification) -> Result<(), String> {
    create_channels()?;
    super::context_call(|env, context| build(env, context, &notification))
}

fn create_channels() -> Result<(), String> {
    if CHANNELS_CREATED.get().is_some() {
        return Ok(());
    }
    let created = super::context_call(|env, context| {
        let manager = manager(env, context)?;
        for (channel, name, importance) in CHANNELS {
            let text = resource_string(env, context, name)?;
            let id = env.new_string(channel.id())?;
            let name = env.new_string(&text)?;
            let channel = env.new_object(
                jni_str!("android/app/NotificationChannel"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/CharSequence;I)V"),
                &[
                    JValue::Object(&id),
                    JValue::Object(&name),
                    importance.into(),
                ],
            )?;
            call(
                env,
                &manager,
                jni_str!("createNotificationChannel"),
                jni_sig!("(Landroid/app/NotificationChannel;)V"),
                &[JValue::Object(&channel)],
            )?;
        }
        Ok(())
    });
    if created.is_ok() {
        let _ = CHANNELS_CREATED.set(());
    }
    created
}

fn build(env: &mut Env<'_>, context: &JObject<'_>, notification: &Notification) -> JavaResult<()> {
    let manager = manager(env, context)?;
    let enabled = call(
        env,
        &manager,
        jni_str!("areNotificationsEnabled"),
        jni_sig!("()Z"),
        &[],
    )?
    .z()?;
    if !enabled {
        return Err(JavaError::Refused(
            "notifications are turned off for Rustnote in the system settings".to_owned(),
        ));
    }
    let channel = env.new_string(notification.channel.id())?;
    let builder = env.new_object(
        jni_str!("android/app/Notification$Builder"),
        jni_sig!("(Landroid/content/Context;Ljava/lang/String;)V"),
        &[JValue::Object(context), JValue::Object(&channel)],
    )?;
    let icon = resource_id(env, context, "drawable", "ic_stat_note")?;
    call(
        env,
        &builder,
        jni_str!("setSmallIcon"),
        jni_sig!("(I)Landroid/app/Notification$Builder;"),
        &[icon.into()],
    )?;
    let title = env.new_string(&notification.title)?;
    let body = env.new_string(&notification.body)?;
    for (method, text) in [
        (jni_str!("setContentTitle"), &title),
        (jni_str!("setContentText"), &body),
    ] {
        call(
            env,
            &builder,
            method,
            jni_sig!("(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;"),
            &[JValue::Object(text)],
        )?;
    }
    if let Some(subtext) = &notification.subtext {
        let subtext = env.new_string(subtext)?;
        call(
            env,
            &builder,
            jni_str!("setSubText"),
            jni_sig!("(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;"),
            &[JValue::Object(&subtext)],
        )?;
    }
    // The whole text in the expanded notification, where a cut line would end.
    let style = env.new_object(
        jni_str!("android/app/Notification$BigTextStyle"),
        jni_sig!("()V"),
        &[],
    )?;
    let style = call(
        env,
        &style,
        jni_str!("bigText"),
        jni_sig!("(Ljava/lang/CharSequence;)Landroid/app/Notification$BigTextStyle;"),
        &[JValue::Object(&body)],
    )?
    .l()?;
    call(
        env,
        &builder,
        jni_str!("setStyle"),
        jni_sig!("(Landroid/app/Notification$Style;)Landroid/app/Notification$Builder;"),
        &[JValue::Object(&style)],
    )?;
    let link = notification
        .route
        .link()
        .map_err(|error| JavaError::Refused(error.to_string()))?;
    let pending = pending_intent(env, context, notification.id, &link)?;
    call(
        env,
        &builder,
        jni_str!("setContentIntent"),
        jni_sig!("(Landroid/app/PendingIntent;)Landroid/app/Notification$Builder;"),
        &[JValue::Object(&pending)],
    )?;
    // A notification that replaces one with the same id, because the same
    // change was seen again, stays quiet.
    for method in [jni_str!("setAutoCancel"), jni_str!("setOnlyAlertOnce")] {
        call(
            env,
            &builder,
            method,
            jni_sig!("(Z)Landroid/app/Notification$Builder;"),
            &[true.into()],
        )?;
    }
    let built = object(
        env,
        &builder,
        jni_str!("build"),
        jni_sig!("()Landroid/app/Notification;"),
        &[],
    )?;
    call(
        env,
        &manager,
        jni_str!("notify"),
        jni_sig!("(ILandroid/app/Notification;)V"),
        &[notification.id.into(), JValue::Object(&built)],
    )?;
    Ok(())
}

/// The intent of a tap: the main activity, with `link` as its data. The
/// activity reads the data of the intent it was started or resumed with.
fn pending_intent<'e>(
    env: &mut Env<'e>,
    context: &JObject<'_>,
    id: jint,
    link: &str,
) -> JavaResult<JObject<'e>> {
    let activity = java::app_class(env, context, super::MAIN_ACTIVITY)?;
    let intent = env.new_object(
        jni_str!("android/content/Intent"),
        jni_sig!("(Landroid/content/Context;Ljava/lang/Class;)V"),
        &[JValue::Object(context), JValue::Object(&activity)],
    )?;
    let view = env.new_string("android.intent.action.VIEW")?;
    call(
        env,
        &intent,
        jni_str!("setAction"),
        jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
        &[JValue::Object(&view)],
    )?;
    call(
        env,
        &intent,
        jni_str!("addFlags"),
        jni_sig!("(I)Landroid/content/Intent;"),
        &[OPEN_FLAGS.into()],
    )?;
    let link = env.new_string(link)?;
    let uri = static_call(
        env,
        jni_str!("android/net/Uri"),
        jni_str!("parse"),
        jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
        &[JValue::Object(&link)],
    )?
    .l()?;
    call(
        env,
        &intent,
        jni_str!("setData"),
        jni_sig!("(Landroid/net/Uri;)Landroid/content/Intent;"),
        &[JValue::Object(&uri)],
    )?;
    Ok(static_call(
        env,
        jni_str!("android/app/PendingIntent"),
        jni_str!("getActivity"),
        jni_sig!(
            "(Landroid/content/Context;ILandroid/content/Intent;I)Landroid/app/PendingIntent;"
        ),
        // `getActivity(Context, int requestCode, Intent, int flags)`
        &[
            JValue::Object(context),
            id.into(),
            JValue::Object(&intent),
            PENDING_FLAGS.into(),
        ],
    )?
    .l()?)
}

/// `NotificationManager` of the app.
fn manager<'e>(env: &mut Env<'e>, context: &JObject<'_>) -> JavaResult<JObject<'e>> {
    // `Context.NOTIFICATION_SERVICE`
    let service = env.new_string("notification")?;
    object(
        env,
        context,
        jni_str!("getSystemService"),
        jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
        &[JValue::Object(&service)],
    )
}

/// Text of a `R.string` entry, in the language of the system.
pub(crate) fn resource_string(
    env: &mut Env<'_>,
    context: &JObject<'_>,
    name: &str,
) -> JavaResult<String> {
    let id = resource_id(env, context, "string", name)?;
    let text = object(
        env,
        context,
        jni_str!("getText"),
        jni_sig!("(I)Ljava/lang/CharSequence;"),
        &[id.into()],
    )?;
    java::string(env, text)?.ok_or(JavaError::Unavailable("a string resource"))
}
