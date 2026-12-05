//! Exercises the services from a native thread and records what came back.
//!
//! Debug builds only. Kotlin starts a probe from the main activity when the
//! launch intent carries the action `dev.appolon.rustnote.PROBE` and a
//! `probe` string extra with the name of a probe and its argument:
//! `secret-put`, `secret-check`, `secret-remove`, `cache`, `accounts`,
//! `notify=<page|scoped>`, `badge=<count>`, `open-url=<url>`,
//! `share=<text>`, `browser=<url>|<stop prefix>`, `scan`, `info`, `look`,
//! `safe-area`, `deep-link`, `forget-grade`, `sync-run`,
//! `sync-schedule=<minutes>`, `sync-cancel`. `docs/BUILD-ANDROID.md` says
//! what each one shows.
//!
//! The services run on a fresh native thread, as the app's runtime threads
//! call them, and log their outcome under the tag `rustnote`.
//!
//! [`add_account`] serves the debug receiver of the Android project, which
//! saves an account without the interface.

use std::sync::Arc;
use std::time::{Duration, Instant};

use pronote_core::accounts::{Account, AccountManager, Credential};
use pronote_protocol::Space;

use super::{BrowserSession, Services};
use crate::app::provider::{NotificationTarget, SchoolRoute, Scope};
use crate::platform::{Channel, Notification, Route};

/// Entry of the secret store that the three secret probes share.
const SECRET_KEY: &str = "probe/secret";
const SECRET_VALUE: &str = "démo: pronotevs 💥";
/// Identifiers of the two notifications the probe posts.
const NOTIFICATION_PAGE: i32 = 7101;
const NOTIFICATION_SCOPED: i32 = 7102;

/// Starts the probe named by `spec` on a native thread. Returns at once.
pub(crate) fn start(spec: String) {
    std::thread::spawn(move || run(&spec));
}

fn run(spec: &str) {
    let services = crate::platform::services();
    let (name, argument) = spec.split_once('=').unwrap_or((spec, ""));
    let started = Instant::now();
    let outcome = match name {
        "secret-put" => secret_put(&services),
        "secret-check" => secret_check(&services),
        "secret-remove" => secret_remove(&services),
        "cache" => cache(&services),
        "accounts" => accounts(&services),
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
        "forget-grade" => forget_grade(&services),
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

fn secret_put(services: &Arc<dyn Services>) -> Result<String, String> {
    services
        .secret_store()
        .set(SECRET_KEY, SECRET_VALUE)
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "stored {SECRET_KEY:?} with non-ASCII text; check it after a process restart"
    ))
}

fn secret_check(services: &Arc<dyn Services>) -> Result<String, String> {
    match services.secret_store().try_get(SECRET_KEY) {
        Ok(Some(value)) if value == SECRET_VALUE => {
            Ok(format!("read {SECRET_KEY:?} back unchanged: {value}"))
        }
        Ok(Some(value)) => Err(format!("read back {value:?}")),
        Ok(None) => Err("the entry is gone".to_owned()),
        Err(error) => Err(error.to_string()),
    }
}

fn secret_remove(services: &Arc<dyn Services>) -> Result<String, String> {
    let store = services.secret_store();
    store.try_delete(SECRET_KEY).map_err(|e| e.to_string())?;
    if store.get(SECRET_KEY).is_some() {
        return Err("the entry survived its deletion".to_owned());
    }
    Ok(format!("deleted {SECRET_KEY:?}; reading it gives nothing"))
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

fn accounts(services: &Arc<dyn Services>) -> Result<String, String> {
    let cache = services.cache().map_err(|e| e.to_string())?;
    let manager = AccountManager::new(cache.clone(), services.secret_store());
    let accounts = manager.list().map_err(|e| e.to_string())?;
    if accounts.is_empty() {
        return Ok("no account is saved".to_owned());
    }
    let listed = accounts
        .iter()
        .map(|account| {
            let credential = manager.credential(&account.id).is_ok();
            let snapshot = cache
                .get(&format!("account/{}/sync/v3", account.id))
                .is_some();
            format!(
                "{} ({}), id {}, credential {}, snapshot {}",
                account.display_name,
                account.space,
                account.id,
                if credential { "readable" } else { "unreadable" },
                if snapshot { "saved" } else { "none" },
            )
        })
        .collect::<Vec<_>>();
    Ok(format!(
        "{} account(s): {}",
        listed.len(),
        listed.join("; ")
    ))
}

fn notify(services: &Arc<dyn Services>, target: &str) -> Result<String, String> {
    // `scoped` is what the background sync posts: the notification names an
    // account, a child and a page in its link.
    let (id, route) = if target == "scoped" {
        (
            NOTIFICATION_SCOPED,
            Route::Scoped(NotificationTarget {
                scope: Scope {
                    account: "probe-account".into(),
                    child: "probe-child".into(),
                },
                route: SchoolRoute::Grades(None),
            }),
        )
    } else {
        (
            NOTIFICATION_PAGE,
            Route::from_link(&format!("rustnote://{target}")).ok_or("unknown page")?,
        )
    };
    let link = route.link().map_err(|error| error.to_string())?;
    services.notify(Notification {
        id,
        title: "Rustnote probe".to_owned(),
        body: "Notification service check. Tap to open the page.".to_owned(),
        subtext: (id == NOTIFICATION_SCOPED).then(|| "Subtext".to_owned()),
        channel: Channel::News,
        route,
    })?;
    Ok(format!(
        "posted notification {id} for {link}; open the notification shade"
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

/// Takes one grade out of the saved comparison of the first student account.
/// The next sync then sees that grade as new and posts a notification for
/// it. Nothing goes to the network.
fn forget_grade(services: &Arc<dyn Services>) -> Result<String, String> {
    let cache = services.cache().map_err(|e| e.to_string())?;
    let manager = AccountManager::new(cache.clone(), services.secret_store());
    let account = manager
        .list()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|account| account.space == Space::Student)
        .ok_or("no student account is saved")?;
    let key = format!("account/{}/sync/v3", account.id);
    let (raw, at) = cache
        .get(&key)
        .ok_or("no saved comparison: run a sync first")?;
    let mut snapshot: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let removed = snapshot["grades"]
        .as_object_mut()
        .and_then(|periods| {
            periods
                .values_mut()
                .find_map(|grades| grades.as_array_mut()?.pop())
        })
        .ok_or("the saved comparison has no grade")?;
    let subject = removed
        .pointer("/item/subject/reference/label")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("?")
        .to_owned();
    cache
        .put(&key, &snapshot.to_string(), at)
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "forgot the grade {subject} of {}; the next sync reports it as new",
        account.display_name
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

/// Saves an account the way the interface does once the user signed in:
/// through the account manager of the data layer, over the stores of the
/// services. The periodic sync is scheduled with it, and its first run
/// follows at once. Says what was saved, or why nothing was.
pub(crate) fn add_account(address: &str, space: &str, login: &str, password: &str) -> String {
    let services = crate::platform::services();
    report(save(&services, address, space, login, password))
}

fn save(
    services: &Arc<dyn Services>,
    address: &str,
    space: &str,
    login: &str,
    password: &str,
) -> Result<String, String> {
    let space = match space {
        "student" => Space::Student,
        "parent" => Space::Parent,
        other => return Err(format!("unknown space {other:?}: student or parent")),
    };
    let cache = services.cache().map_err(|e| e.to_string())?;
    let manager = AccountManager::new(cache, services.secret_store());
    let account = Account::new(login, space, address, login);
    let root = account.root_url().map_err(|e| e.to_string())?.to_string();
    // The same account is saved once, so that the entry also serves to run
    // the sync of an account that is saved already.
    let existing = manager
        .list()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|saved| saved.login == login && saved.space == space && saved.instance_url == root);
    let (saved, state) = match existing {
        Some(saved) => (saved, "is saved already"),
        None => (
            manager
                .add(account, &Credential::Password(password.to_owned()))
                .map_err(|e| e.to_string())?,
            "saved",
        ),
    };
    services
        .schedule_background_sync(crate::platform::MIN_SYNC_INTERVAL)
        .map_err(|e| e)?;
    Ok(format!(
        "{state}: {} ({}, id {}) on {}",
        saved.display_name, saved.space, saved.id, saved.instance_url
    ))
}
