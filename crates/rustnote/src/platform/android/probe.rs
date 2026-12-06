//! Exercises the services from a native thread and records what came back.
//!
//! Debug builds only. Kotlin starts a probe from the main activity when the
//! launch intent carries the action `dev.appolon.rustnote.PROBE` and a
//! `probe` string extra with the name of a probe and its argument:
//! `secret-put`, `secret-check`, `secret-remove`, `cache`, `accounts`,
//! `notify=<page|scoped>`, `badge=<count>`, `open-url=<url>`,
//! `share=<text>`,
//! `portal=<page>|<callback>|<seconds>|<url>,<name>,<value>,<seconds>...`,
//! `scan`, `info`, `look`, `safe-area`, `deep-link`, `forget-grade`,
//! `sync-run`, `sync-schedule=<minutes>`, `sync-cancel`, `files`,
//! `open-file=<name>|<mime type>`, `share-file=<name>|<mime type>`, `motion`.
//! `docs/BUILD-ANDROID.md` says what each one shows.
//!
//! The services run on a fresh native thread, as the app's runtime threads
//! call them, and log their outcome under the tag `rustnote`.
//!
//! [`add_account`] serves the debug receiver of the Android project, which
//! saves an account without the interface.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pronote_core::accounts::{Account, AccountManager, Credential};
use pronote_protocol::Space;
use url::Url;

use super::{PortalFailure, PortalSignIn, Services};
use crate::app::provider::{NotificationTarget, SchoolRoute, Scope};
use crate::platform::PortalSession;
use crate::platform::{Channel, Notification, PortalCookie, Route};

/// Entry of the secret store that the three secret probes share.
const SECRET_KEY: &str = "probe/secret";
const SECRET_VALUE: &str = "démo: pronotevs 💥";
/// Identifiers of the two notifications the probe posts.
const NOTIFICATION_PAGE: i32 = 7101;
const NOTIFICATION_SCOPED: i32 = 7102;
/// The two files the hand-off probes write where the app's downloads go.
const SAMPLE_PDF: &str = "probe.pdf";
const SAMPLE_TEXT: &str = "probe.txt";
const SAMPLE_TEXT_CONTENT: &str = "Rustnote probe\n\nCe fichier texte a été écrit dans le cache par la sonde de débogage,\npuis ouvert dans une autre application.\n";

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
        "portal" => portal(&services, argument),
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
        "files" => files(&services),
        "open-file" => hand_over(&services, argument, false),
        "share-file" => hand_over(&services, argument, true),
        "motion" => motion(&services),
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

/// Time a portal sign-in of the probe gives the user when its argument
/// names none.
const PROBE_PORTAL_SECONDS: u64 = 5 * 60;

/// Starts a portal sign-in as the app does it for an ENT, with the cookies,
/// the page and the callback chosen on the command line. `argument` is
/// `<page>|<callback>|<seconds>|<cookie>...`, a cookie being
/// `<url>,<name>,<value>,<seconds>`; `0` seconds keeps it for the session.
/// The outcome follows when the browser closes. It names the page and the
/// cookies it reached, and the shape of the handoff: never a value, since
/// cookies and handoffs carry tokens.
fn portal(services: &Arc<dyn Services>, argument: &str) -> Result<String, String> {
    let mut fields = argument.split('|');
    let page = fields.next().filter(|field| !field.is_empty());
    let callback = fields.next().filter(|field| !field.is_empty());
    let seconds = fields.next().unwrap_or("");
    let (Some(page), Some(callback)) = (page, callback) else {
        return Err("the portal probe wants <page>|<callback>|<seconds>|<cookie>...".to_owned());
    };
    let seconds = if seconds.is_empty() {
        PROBE_PORTAL_SECONDS
    } else {
        seconds
            .parse()
            .map_err(|_| "the time of the portal probe is a number of seconds")?
    };
    let cookies = fields
        .map(|field| {
            let mut parts = field.splitn(4, ',');
            let url = parts.next().filter(|part| !part.is_empty());
            let name = parts.next().filter(|part| !part.is_empty());
            let value = parts.next().filter(|part| !part.is_empty());
            let lifetime = parts
                .next()
                .unwrap_or("0")
                .parse::<u64>()
                .map_err(|_| "the lifetime of a cookie is a number of seconds")?;
            let (Some(url), Some(name), Some(value)) = (url, name, value) else {
                return Err(
                    "a cookie of the portal probe is <url>,<name>,<value>,<seconds>".to_owned(),
                );
            };
            Ok(PortalCookie {
                url: url.to_owned(),
                name: name.to_owned(),
                value: value.to_owned(),
                lifetime: (lifetime > 0).then(|| Duration::from_secs(lifetime)),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    services.open_portal(
        PortalSignIn {
            cookies,
            url: page.to_owned(),
            callback: callback.to_owned(),
            timeout: Duration::from_secs(seconds),
        },
        Box::new(|result| {
            log::info!(
                "probe portal result: {}",
                report(
                    result
                        .map(|session| session_shape(&session))
                        .map_err(|failure| failure.said())
                )
            );
        }),
    );
    Ok("portal started; its result follows when the browser closes".to_owned())
}

/// What a probe says of a session: the page without its query, which can
/// name a ticket of the portal, the names of its cookies and the shape of
/// its handoff.
fn session_shape(session: &PortalSession) -> String {
    let names = session
        .cookies
        .split(';')
        .map(|cookie| cookie.split('=').next().unwrap_or("").trim())
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>();
    let page = Url::parse(&session.url)
        .map(|mut page| {
            page.set_query(None);
            page.set_fragment(None);
            page
        })
        .map(|page| page.to_string())
        .unwrap_or_else(|_| "not an address".to_owned());
    let handoff = match serde_json::from_str::<serde_json::Value>(&session.handoff) {
        Ok(serde_json::Value::Object(fields)) => {
            let status = fields
                .get("status")
                .map(serde_json::Value::to_string)
                .unwrap_or_else(|| "none".to_owned());
            let mut keys = fields.keys().cloned().collect::<Vec<_>>();
            keys.sort();
            format!(
                "a JSON object with status {status} and the keys {}",
                keys.join(", ")
            )
        }
        _ => "no JSON object".to_owned(),
    };
    format!(
        "the page {page} with the cookies [{}]; the handoff is {}",
        names.join(", "),
        handoff
    )
}

/// How a probe says a portal sign-in failed. A failure carries the text of
/// the platform alone.
impl PortalFailure {
    fn said(&self) -> String {
        match self {
            Self::Unavailable => "the platform has no in-app browser".to_owned(),
            Self::Closed => {
                "closed by the user before the callback page exposed a handoff".to_owned()
            }
            Self::TimedOut => "closed by the time given".to_owned(),
            Self::Failed(reason) => format!("failed: {reason}"),
        }
    }
}

fn scan(services: &Arc<dyn Services>) -> Result<String, String> {
    services.scan_qr_code(Box::new(|result| {
        log::info!("probe scan result: {}", report(result))
    }));
    Ok("scanner started; its result follows when it closes".to_owned())
}

/// Logs what the system asks of the interface, and keeps the handler that
/// logs it again at each change.
fn motion(services: &Arc<dyn Services>) -> Result<String, String> {
    let current = Arc::clone(services);
    services.on_motion_setting_changed(Arc::new(move || {
        log::info!(
            "probe motion setting changed: animations {}, snackbar {} ms",
            if current.reduced_motion() {
                "removed"
            } else {
                "on"
            },
            current.snackbar_timeout_ms()
        );
    }));
    let animations = if services.reduced_motion() {
        "removed"
    } else {
        "on"
    };
    Ok(format!(
        "handler registered; animations are {animations}, a snackbar stays {} ms. Change the animator duration scale or the accessibility timeout.",
        services.snackbar_timeout_ms()
    ))
}

/// Writes the two files the hand-off probes use, where the app's downloads
/// go: a one-page PDF and a text file with non-ASCII text.
fn files(services: &Arc<dyn Services>) -> Result<String, String> {
    let pdf = services.cache_file_path(SAMPLE_PDF);
    let text = services.cache_file_path(SAMPLE_TEXT);
    let content = sample_pdf();
    std::fs::write(&pdf, &content).map_err(|e| format!("{}: {e}", pdf.display()))?;
    std::fs::write(&text, SAMPLE_TEXT_CONTENT).map_err(|e| format!("{}: {e}", text.display()))?;
    Ok(format!(
        "wrote {} ({} bytes) and {} ({} bytes)",
        pdf.display(),
        content.len(),
        text.display(),
        SAMPLE_TEXT_CONTENT.len()
    ))
}

/// Hands one of them to another app, as the interface does for a lesson
/// attachment or a report PDF. `argument` is `<name>|<mime type>`; an empty
/// type lets the system read it from the file name. A name that starts
/// with a slash is a path as it is, to try a file outside the downloads.
fn hand_over(services: &Arc<dyn Services>, argument: &str, share: bool) -> Result<String, String> {
    let (name, kind) = argument
        .split_once('|')
        .ok_or("the file probes want <name>|<mime type>")?;
    let path = if name.starts_with('/') {
        PathBuf::from(name)
    } else {
        services.cache_file_path(name)
    };
    if share {
        services
            .share_file(&path, kind)
            .map(|_| format!("share sheet opened for {}", path.display()))
    } else {
        services.open_file(&path, kind).map(|_| {
            format!(
                "{} opened in another app; its viewer should be on screen",
                path.display()
            )
        })
    }
}

/// A one-page PDF built by hand: only the probe needs one, so the app
/// carries no PDF writer for it.
fn sample_pdf() -> Vec<u8> {
    let lines = [
        "Rustnote",
        "Bulletin de notes, periode 1",
        "Fichier de la sonde de debogage, ouvert dans une autre application.",
    ];
    let text = lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let step = if index == 0 { "" } else { "0 -30 Td " };
            format!("{step}({line}) Tj")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let stream = format!("BT /F1 20 Tf 40 760 Td\n{text}\nET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    // Each entry of the cross-reference table needs the offset of its object.
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = [0; 5];
    for (index, object) in objects.iter().enumerate() {
        offsets[index] = pdf.len();
        pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    let table = pdf.len();
    pdf.push_str("xref\n0 6\n0000000000 65535 f \n");
    for offset in offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n"
    ));
    pdf.into_bytes()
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
