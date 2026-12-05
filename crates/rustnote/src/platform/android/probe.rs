//! Exercises the services from a native thread and records what came back.
//!
//! Debug builds only. Kotlin starts it from the main activity when the launch
//! intent carries the action `dev.appolon.rustnote.PROBE` and a `probe`
//! string extra with the name of a probe and its argument: `secrets`,
//! `cache`, `notify=<page>`, `badge=<count>`, `open-url=<url>`,
//! `share=<text>`, `browser=<url>|<stop prefix>`, `scan`, `info`, `look`,
//! `safe-area`, `deep-link`, `login=<space>|<url>|<identifiant>|<password>`,
//! `sync-run`, `sync-schedule=<minutes>`, `sync-cancel`.
//!
//! The services run on a fresh native thread, as the app's runtime threads
//! will call them, and log their outcome under the tag `rustnote`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use pronote_core::accounts::{Account, AccountManager, Credential};
use pronote_protocol::Space;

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
        "cache" => cache(&services),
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
        "look" => look(&services),
        "safe-area" => safe_area(&services),
        "deep-link" => Ok(format!("pending link: {:?}", services.take_deep_link())),
        "login" => login(&services, argument),
        "sync-run" => sync_run(&services),
        "sync-schedule" => services
            .schedule_background_sync(Duration::from_secs(
                60 * argument.parse::<u64>().unwrap_or(30),
            ))
            .map(|_| "periodic sync scheduled".to_owned()),
        "sync-cancel" => services
            .cancel_background_sync()
            .map(|_| "periodic sync cancelled".to_owned()),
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

fn cache(services: &Arc<dyn Services>) -> Result<String, String> {
    let cache = services.cache().map_err(|e| e.to_string())?;
    cache
        .put("probe/key", "written by the probe", 1)
        .map_err(|e| e.to_string())?;
    let read = cache.get("probe/key");
    cache.remove("probe/key");
    match read {
        Some((value, _)) if value == "written by the probe" => {
            Ok("opened the cache, wrote and read an entry".to_owned())
        }
        other => Err(format!("read back {other:?}")),
    }
}

fn notify(services: &Arc<dyn Services>, page: &str) -> Result<String, String> {
    let route =
        crate::platform::Route::from_link(&format!("rustnote://{page}")).ok_or("unknown page")?;
    let posted = format!("posted id 7101 for {route:?}; open the notification shade");
    services.notify(Notification {
        id: 7101,
        title: "Rustnote probe".to_owned(),
        body: "Notification service check. Tap to open the page.".to_owned(),
        subtext: Some("Subtext".to_owned()),
        channel: crate::platform::Channel::News,
        route,
    })?;
    Ok(posted)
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
        "locale {} dark {} accent {} version {} user agent {:?}, safe area top {} bottom {} px",
        services.system_locale(),
        services.is_dark_mode(),
        accent,
        services.app_version(),
        services.web_user_agent(),
        services.safe_area_top(),
        services.safe_area_bottom()
    ))
}

fn safe_area(services: &Arc<dyn Services>) -> Result<String, String> {
    let current = Arc::clone(services);
    services.on_safe_area_changed(Arc::new(move || {
        log::info!(
            "probe safe area changed: top {} px, bottom {} px",
            current.safe_area_top(),
            current.safe_area_bottom()
        );
    }));
    Ok(format!(
        "handler registered; the safe area is now top {} px, bottom {} px. Hide or show the system bars.",
        services.safe_area_top(),
        services.safe_area_bottom()
    ))
}

fn look(services: &Arc<dyn Services>) -> Result<String, String> {
    let current = Arc::clone(services);
    services.on_look_changed(Arc::new(move || {
        log::info!(
            "probe look changed: dark {} accent {}",
            current.is_dark_mode(),
            current
                .accent_color_argb()
                .map_or_else(|| "none".to_owned(), |argb| format!("#{argb:08X}"))
        );
    }));
    Ok("handler registered; change dark mode or the wallpaper".to_owned())
}

fn login(services: &Arc<dyn Services>, argument: &str) -> Result<String, String> {
    let mut parts = argument.splitn(4, '|');
    let space = match parts.next() {
        Some("student") => Space::Student,
        Some("parent") => Space::Parent,
        _ => {
            return Err(
                "the login probe wants <student|parent>|<url>|<identifiant>|<password>".to_owned(),
            )
        }
    };
    let (url, identifiant, password) = (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    );
    let cache = services.cache().map_err(|e| e.to_string())?;
    let manager = AccountManager::new(cache, services.secret_store());
    let mut account = Account::new(identifiant, space, url, identifiant);
    account.instance_url = account.root_url().map_err(|e| e.to_string())?.to_string();
    let credential = Credential::Password(password.to_owned());
    let saved = manager
        .add(account, &credential)
        .map_err(|e| e.to_string())?;
    let list = manager.list().map_err(|e| e.to_string())?;
    Ok(format!(
        "saved {} ({}), {} account(s) now",
        saved.display_name,
        saved.id,
        list.len()
    ))
}

fn sync_run(services: &Arc<dyn Services>) -> Result<String, String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    Ok(runtime
        .block_on(crate::platform::sync::run(services))
        .to_string())
}
