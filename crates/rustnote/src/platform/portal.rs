//! The portal sign-in as the platform layers exchange it.
//!
//! Rust hands the transaction to Kotlin as one JSON document, which an
//! intent carries better than a tree of objects, and Kotlin answers with one
//! of the codes below. Both conversions are here, apart from Android, so
//! that tests cover them. What comes back is checked against the transaction
//! before the app sees it: the browser names the page it read the handoff
//! on, and Rust admits that page only when it is the callback.

use serde::Serialize;

use super::{PortalFailure, PortalSession, PortalSignIn, PORTAL_TEXT_LIMIT};

/// Codes of the result Kotlin's `NativeBridge` reports. The same values are
/// the constants `PORTAL_*` of `NativeBridge.kt`.
pub(crate) const DONE: i32 = 0;
pub(crate) const CLOSED: i32 = 1;
pub(crate) const TIMED_OUT: i32 = 2;
pub(crate) const UNAVAILABLE: i32 = 3;
pub(crate) const FAILED: i32 = 4;

/// The transaction in the form `BrowserActivity` reads it.
#[derive(Serialize)]
struct Spec<'a> {
    cookies: Vec<Cookie<'a>>,
    url: &'a str,
    callback: &'a str,
    /// Whole milliseconds.
    timeout_ms: u64,
}

#[derive(Serialize)]
struct Cookie<'a> {
    url: &'a str,
    name: &'a str,
    value: &'a str,
    /// Whole seconds. Absent for a cookie of the session.
    #[serde(skip_serializing_if = "Option::is_none")]
    max_age: Option<u64>,
}

/// The document Kotlin opens the browser with. The transaction is checked
/// first: what the platform would refuse never reaches it.
pub(crate) fn spec(request: &PortalSignIn) -> Result<String, PortalFailure> {
    request.checked()?;
    let encode = || PortalFailure::Failed("the request could not be encoded".into());
    let millis = u64::try_from(request.timeout.as_millis()).map_err(|_| encode())?;
    let mut cookies = Vec::with_capacity(request.cookies.len());
    for cookie in &request.cookies {
        let max_age = cookie.lifetime.map(|lifetime| lifetime.as_secs());
        cookies.push(Cookie {
            url: &cookie.url,
            name: &cookie.name,
            value: &cookie.value,
            max_age,
        });
    }
    serde_json::to_string(&Spec {
        cookies,
        url: &request.url,
        callback: &request.callback,
        timeout_ms: millis,
    })
    .map_err(|_| encode())
}

/// Why Kotlin could not run the sign-in, when it says nothing more.
const UNSPECIFIED: &str = "the browser could not run the sign-in";

/// The outcome Rust keeps from what Kotlin reported for `request`. Nothing
/// is trusted on the way back. A success is a session only when the browser
/// read its handoff on the callback page of the request and carries no more
/// than a sign-in does. A failure carries the platform's own text, never a
/// page's, and nothing of what a failure code should leave behind.
pub(crate) fn outcome(
    request: &PortalSignIn,
    code: i32,
    url: Option<String>,
    cookies: Option<String>,
    handoff: Option<String>,
    reason: Option<String>,
) -> Result<PortalSession, PortalFailure> {
    if code != DONE {
        let failed = || {
            PortalFailure::Failed(
                reason
                    .filter(|reason| !reason.is_empty() && reason.len() <= PORTAL_TEXT_LIMIT)
                    .unwrap_or_else(|| UNSPECIFIED.into()),
            )
        };
        return match code {
            CLOSED => Err(PortalFailure::Closed),
            TIMED_OUT => Err(PortalFailure::TimedOut),
            UNAVAILABLE => Err(PortalFailure::Unavailable),
            // A failure the browser named.
            FAILED => Err(failed()),
            // A code of a later version, with whatever came with it.
            _ => Err(failed()),
        };
    }
    let incomplete = || {
        PortalFailure::Failed(
            "the browser reported a session without its page or its handoff".into(),
        )
    };
    let (Some(url), Some(handoff)) = (url, handoff) else {
        return Err(incomplete());
    };
    if url.is_empty() || handoff.is_empty() {
        return Err(incomplete());
    }
    if url.len() > PORTAL_TEXT_LIMIT
        || handoff.len() > PORTAL_TEXT_LIMIT
        || cookies
            .as_ref()
            .is_some_and(|cookies| cookies.len() > PORTAL_TEXT_LIMIT)
    {
        return Err(PortalFailure::Failed(
            "the browser reported more than a sign-in carries".into(),
        ));
    }
    if !request.is_callback(&url) {
        return Err(PortalFailure::Failed(
            "the browser reported a page that is not the callback".into(),
        ));
    }
    Ok(PortalSession {
        url,
        cookies: cookies.unwrap_or_default(),
        handoff,
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::{json, Value};

    use super::*;
    use crate::platform::PortalCookie;

    const PAGE: &str = "https://school.example/pronote/mobile.eleve.html?fd=1";
    const CALLBACK: &str = "https://school.example/pronote/mobile.eleve.html";
    const SIGNED_IN: &str =
        r#"{"status":0,"libelle":"PARENT Fanny","login":"FANNY.P","mdp":"a-mobile-token"}"#;

    fn request() -> PortalSignIn {
        PortalSignIn {
            cookies: vec![
                PortalCookie {
                    url: "https://school.example/pronote/".into(),
                    name: "validationAppliMobile".into(),
                    value: "a-token".into(),
                    lifetime: Some(Duration::from_secs(300)),
                },
                PortalCookie {
                    url: "https://school.example/pronote/".into(),
                    name: "ielang".into(),
                    value: "1036".into(),
                    lifetime: None,
                },
            ],
            url: PAGE.into(),
            callback: CALLBACK.into(),
            timeout: Duration::from_millis(300_250),
        }
    }

    /// What Kotlin reports for a success, with `url` as its page.
    fn session(url: &str) -> Result<PortalSession, PortalFailure> {
        outcome(
            &request(),
            DONE,
            Some(url.into()),
            Some("ielang=1036".into()),
            Some(SIGNED_IN.into()),
            None,
        )
    }

    #[test]
    fn the_document_carries_the_whole_transaction() {
        let document: Value = serde_json::from_str(&spec(&request()).unwrap()).unwrap();
        assert_eq!(
            document,
            json!({
                "cookies": [
                    {
                        "url": "https://school.example/pronote/",
                        "name": "validationAppliMobile",
                        "value": "a-token",
                        "max_age": 300
                    },
                    {
                        "url": "https://school.example/pronote/",
                        "name": "ielang",
                        "value": "1036"
                    }
                ],
                "url": PAGE,
                "callback": CALLBACK,
                "timeout_ms": 300_250
            })
        );
        // A cookie of the session carries its whole seconds in round numbers.
        let mut request = request();
        request.cookies[0].lifetime = Some(Duration::from_millis(299_999));
        let document: Value = serde_json::from_str(&spec(&request).unwrap()).unwrap();
        assert_eq!(document["cookies"][0]["max_age"], json!(299));
    }

    #[test]
    fn a_request_the_platform_refuses_is_not_encoded() {
        let mut transaction = request();
        transaction.cookies[1].value = "with space".into();
        assert_eq!(
            spec(&transaction),
            Err(PortalFailure::Failed(
                "a cookie of the sign-in is not well formed".into()
            ))
        );
        let mut transaction = request();
        transaction.callback = "http://school.example/pronote/mobile.eleve.html".into();
        assert_eq!(
            spec(&transaction),
            Err(PortalFailure::Failed(
                "the page and the callback must be HTTPS addresses".into()
            ))
        );
    }

    #[test]
    fn every_code_becomes_its_outcome() {
        let request = request();
        let session = PortalSession {
            url: CALLBACK.into(),
            cookies: "ielang=1036".into(),
            handoff: SIGNED_IN.into(),
        };
        // A success on the callback page with its handoff.
        assert_eq!(
            outcome(
                &request,
                DONE,
                Some(CALLBACK.into()),
                Some("ielang=1036".into()),
                Some(SIGNED_IN.into()),
                None,
            ),
            Ok(session.clone())
        );
        // No cookies: an empty header, not a failure.
        assert_eq!(
            outcome(
                &request,
                DONE,
                Some(CALLBACK.into()),
                None,
                Some(SIGNED_IN.into()),
                None
            ),
            Ok(PortalSession {
                cookies: String::new(),
                ..session
            })
        );
        // A failure carries what its code means and nothing of a session,
        // whatever came with it.
        let attached = (
            Some(CALLBACK.into()),
            Some("ielang=1036".into()),
            Some(SIGNED_IN.into()),
        );
        for (code, expected) in [
            (CLOSED, PortalFailure::Closed),
            (TIMED_OUT, PortalFailure::TimedOut),
            (UNAVAILABLE, PortalFailure::Unavailable),
            (FAILED, PortalFailure::Failed(UNSPECIFIED.into())),
            (-1, PortalFailure::Failed(UNSPECIFIED.into())),
            (99, PortalFailure::Failed(UNSPECIFIED.into())),
        ] {
            assert_eq!(
                outcome(&request, code, None, None, None, None),
                Err(expected.clone()),
                "{code}"
            );
            assert_eq!(
                outcome(
                    &request,
                    code,
                    attached.0.clone(),
                    attached.1.clone(),
                    attached.2.clone(),
                    None
                ),
                Err(expected),
                "{code} with a session attached"
            );
        }
        // The platform names the failure when it can; the text stays its own.
        assert_eq!(
            outcome(
                &request,
                FAILED,
                None,
                None,
                None,
                Some("the page renderer ended".into())
            ),
            Err(PortalFailure::Failed("the page renderer ended".into()))
        );
        for reason in [String::new(), "r".repeat(PORTAL_TEXT_LIMIT + 1)] {
            assert_eq!(
                outcome(&request, FAILED, None, None, None, Some(reason)),
                Err(PortalFailure::Failed(UNSPECIFIED.into()))
            );
        }
    }

    #[test]
    fn a_success_without_its_page_or_its_handoff_is_a_failure() {
        let request = request();
        let incomplete = || {
            PortalFailure::Failed(
                "the browser reported a session without its page or its handoff".into(),
            )
        };
        for (url, cookies, handoff) in [
            (None, None, None),
            (Some(CALLBACK.into()), None, None),
            (None, None, Some(SIGNED_IN.into())),
            (Some(String::new()), None, Some(SIGNED_IN.into())),
            (Some(CALLBACK.into()), None, Some(String::new())),
        ] {
            assert_eq!(
                outcome(&request, DONE, url, cookies, handoff, None),
                Err(incomplete())
            );
        }
    }

    #[test]
    fn a_handoff_is_read_on_the_callback_page_only() {
        // The callback itself, with whatever query and fragment the portal
        // gave it, and with the port of HTTPS written out.
        for page in [
            CALLBACK,
            "https://school.example/pronote/mobile.eleve.html?fd=1&ticket=ST-1",
            "https://school.example:443/pronote/mobile.eleve.html#fin",
            "https://SCHOOL.example/pronote/mobile.eleve.html",
        ] {
            assert_eq!(session(page).unwrap().url, page, "{page}");
        }
        // Another origin.
        for page in [
            "https://ent.example/pronote/mobile.eleve.html",
            "https://school.example.evil/pronote/mobile.eleve.html",
            "https://school.example:8443/pronote/mobile.eleve.html",
            "https://school.example@ent.example/pronote/mobile.eleve.html",
        ] {
            assert_eq!(session(page), Err(not_the_callback()), "{page}");
        }
        // Another path: another espace, the directory, a suffix.
        for page in [
            "https://school.example/pronote/mobile.parent.html",
            "https://school.example/pronote/",
            "https://school.example/pronote/mobile.eleve.html/",
            "https://school.example/pronote/mobile.eleve.html\\",
            "https://school.example/mobile.eleve.html",
            "https://school.example/pronote/ent/mobile.eleve.html",
        ] {
            assert_eq!(session(page), Err(not_the_callback()), "{page}");
        }
        // Not HTTPS, or with user information.
        for page in [
            "http://school.example/pronote/mobile.eleve.html",
            "file:///pronote/mobile.eleve.html",
            "pronote://school.example/pronote/mobile.eleve.html",
            "about:blank",
            "school.example/pronote/mobile.eleve.html",
            "https://user@school.example/pronote/mobile.eleve.html",
            "https://user:pw@school.example/pronote/mobile.eleve.html",
        ] {
            assert_eq!(session(page), Err(not_the_callback()), "{page}");
        }
        // A transaction whose own callback is not an address admits no page.
        let mut request = request();
        request.callback = "school.example/pronote/mobile.eleve.html".into();
        assert_eq!(
            outcome(
                &request,
                DONE,
                Some(CALLBACK.into()),
                None,
                Some(SIGNED_IN.into()),
                None
            ),
            Err(not_the_callback())
        );
    }

    #[test]
    fn a_report_longer_than_a_sign_in_is_refused() {
        let too_long =
            || PortalFailure::Failed("the browser reported more than a sign-in carries".into());
        let long = "a".repeat(PORTAL_TEXT_LIMIT + 1);
        assert_eq!(session(&format!("{CALLBACK}?{long}")), Err(too_long()));
        let mut handoff = SIGNED_IN.to_owned();
        handoff.insert_str(1, &format!("\"pad\":\"{long}\","));
        assert_eq!(
            outcome(
                &request(),
                DONE,
                Some(CALLBACK.into()),
                None,
                Some(handoff),
                None
            ),
            Err(too_long())
        );
        assert_eq!(
            outcome(
                &request(),
                DONE,
                Some(CALLBACK.into()),
                Some(format!("ielang={long}")),
                Some(SIGNED_IN.into()),
                None
            ),
            Err(too_long())
        );
        // The longest text a sign-in carries is still taken.
        let just = "a".repeat(PORTAL_TEXT_LIMIT - CALLBACK.len() - 1);
        assert_eq!(
            session(&format!("{CALLBACK}?{just}")).unwrap().url.len(),
            PORTAL_TEXT_LIMIT
        );
    }

    fn not_the_callback() -> PortalFailure {
        PortalFailure::Failed("the browser reported a page that is not the callback".into())
    }
}
