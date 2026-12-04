//! Exercises the services from a native thread and records what came back.
//!
//! Debug builds only. Kotlin starts it from the main activity when the launch
//! intent carries the action `dev.appolon.rustnote.PROBE` and a `probe`
//! string extra with the name of a probe and its argument: `secrets`,
//! `notify=<page>`, `badge=<count>`, `open-url=<url>`, `share=<text>`,
//! `browser=<url>|<stop prefix>`, `scan`, `info`, `sync`, `deep-link`.
//!
//! The services run on a fresh native thread, as the app's runtime threads
//! will call them, and log their outcome under the tag `rustnote`.

use std::sync::Arc;
use std::time::Instant;

use super::{BrowserSession, Services};
use crate::platform::Notification;

/// Starts the probe named by `spec`. Returns at once.
pub(crate) fn start(spec: String) -> String {
    let started = format!("probe {spec:?} started on a native thread");
    std::thread::spawn(move || run(&spec));
    started
}

fn run(spec: &str) {
    let services = crate::platform::services();
    let (name, argument) = spec.split_once('=').unwrap_or((spec, ""));
    let started = Instant::now();
    let outcome = match name {
        "secrets" => secrets(&services),
        "notify" => notify(&services, argument),
        "badge" => services
            .set_badge(argument.parse().unwrap_or(1))
            .map(|_| "broadcast sent".to_owned()),
        "open-url" => services.open_url(argument).map(|_| "opened".to_owned()),
        "share" => services
            .share_text(argument)
            .map(|_| "share sheet opened".to_owned()),
        "browser" => browser(&services, argument),
        "scan" => scan(&services),
        "info" => info(&services),
        "sync" => services
            .schedule_background_sync()
            .map(|_| "periodic sync scheduled".to_owned()),
        "deep-link" => Ok(format!("pending link: {:?}", services.take_deep_link())),
        other => Err(format!("unknown probe {other:?}")),
    };
    log::info!(
        "probe {name} in {} ms: {}",
        started.elapsed().as_millis(),
        report(outcome)
    );
}

fn report(outcome: Result<String, String>) -> String {
    match outcome {
        Ok(text) => text,
        Err(error) => format!("FAILED, {error}"),
    }
}

fn secrets(services: &Arc<dyn Services>) -> Result<String, String> {
    const KEY: &str = "probe/secret";
    const VALUE: &str = "démo: pronotevs 💥";
    let store = services.secret_store();
    store.set(KEY, VALUE).map_err(|e| e.to_string())?;
    let read = store.get(KEY).ok_or("the entry did not come back")?;
    if read != VALUE {
        return Err(format!("read back {read:?}"));
    }
    store.delete(KEY);
    if store.get(KEY).is_some() {
        return Err("the entry survived its deletion".to_owned());
    }
    Ok("stored, read back and deleted an entry with non-ASCII text".to_owned())
}

fn notify(services: &Arc<dyn Services>, page: &str) -> Result<String, String> {
    let page = (!page.is_empty()).then(|| page.to_owned());
    services.notify(Notification {
        id: 7101,
        title: "Rustnote probe".to_owned(),
        body: "Notification service check. Tap to open the page.".to_owned(),
        channel: "news".to_owned(),
        page: page.clone(),
    })?;
    Ok(format!(
        "posted id 7101 for the page {page:?}; open the notification shade"
    ))
}

fn browser(services: &Arc<dyn Services>, argument: &str) -> Result<String, String> {
    let (url, stop_prefix) = argument
        .split_once('|')
        .ok_or("the browser probe wants <url>|<stop prefix>")?;
    services.open_in_app_browser(
        url,
        stop_prefix,
        Box::new(|result: Result<BrowserSession, String>| {
            log::info!(
                "probe browser result: {}",
                report(
                    result.map(|session| format!(
                        "{} with cookies {:?}",
                        session.url, session.cookies
                    ))
                )
            );
        }),
    );
    Ok("browser started; its result follows when it closes".to_owned())
}

fn scan(services: &Arc<dyn Services>) -> Result<String, String> {
    services.scan_qr_code(Box::new(|result| {
        log::info!("probe scan result: {}", report(result))
    }));
    Ok("scanner started; its result follows when it closes".to_owned())
}

fn info(services: &Arc<dyn Services>) -> Result<String, String> {
    let accent = services
        .accent_color_argb()
        .map_or_else(|| "none".to_owned(), |argb| format!("#{argb:08X}"));
    Ok(format!(
        "locale {} dark {} accent {} version {} user agent {:?}",
        services.system_locale(),
        services.is_dark_mode(),
        accent,
        services.app_version(),
        services.web_user_agent()
    ))
}
