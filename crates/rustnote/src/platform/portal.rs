//! The portal sign-in as the platform layers exchange it.
//!
//! Rust hands the transaction to Kotlin as one JSON document, which an
//! intent carries better than a tree of objects, and Kotlin answers with one
//! of the codes below. Both conversions are here, apart from Android, so
//! that tests cover them.

use serde::Serialize;

use super::{PortalFailure, PortalSession, PortalSignIn};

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

/// The outcome Rust keeps from what Kotlin reported. A success without its
/// page or its handoff is a failure: nothing is trusted on that path. The
/// text of a failure is the platform's own, never a page's.
pub(crate) fn outcome(
    code: i32,
    url: Option<String>,
    cookies: Option<String>,
    handoff: Option<String>,
    reason: Option<String>,
) -> Result<PortalSession, PortalFailure> {
    let failed = || PortalFailure::Failed(reason.unwrap_or_else(|| UNSPECIFIED.into()));
    match code {
        DONE => match (url, handoff) {
            (Some(url), Some(handoff)) if !url.is_empty() && !handoff.is_empty() => {
                Ok(PortalSession {
                    url,
                    cookies: cookies.unwrap_or_default(),
                    handoff,
                })
            }
            _ => Err(PortalFailure::Failed(
                "the browser reported a session without its page or its handoff".into(),
            )),
        },
        CLOSED => Err(PortalFailure::Closed),
        TIMED_OUT => Err(PortalFailure::TimedOut),
        UNAVAILABLE => Err(PortalFailure::Unavailable),
        _ => Err(failed()),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::{json, Value};

    use super::*;
    use crate::platform::PortalCookie;

    const PAGE: &str = "https://school.example/pronote/mobile.eleve.html?fd=1";
    const CALLBACK: &str = "https://school.example/pronote/mobile.eleve.html";

    fn request() -> PortalSignIn {
        PortalSignIn {
            cookies: vec![
                PortalCookie {
                    url: "https://school.example/pronote/".into(),
                    name: "validationAppliMobile".into(),
                    value: "a-token=/=&?".into(),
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
                        "value": "a-token=/=&?",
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
        // What the platform would refuse is not encoded.
        let mut refused = request();
        refused.cookies[0].value = "a space".into();
        assert_eq!(
            spec(&refused),
            Err(PortalFailure::Failed(
                "a cookie of the sign-in is not well formed".into()
            ))
        );
    }

    #[test]
    fn every_code_becomes_its_outcome() {
        let session = PortalSession {
            url: CALLBACK.into(),
            cookies: "ielang=1036".into(),
            handoff: r#"{"status":0}"#.into(),
        };
        assert_eq!(
            outcome(
                DONE,
                Some(CALLBACK.into()),
                Some("ielang=1036".into()),
                Some(r#"{"status":0}"#.into()),
                None,
            ),
            Ok(session.clone())
        );
        // No cookies: an empty header, not a failure.
        assert_eq!(
            outcome(
                DONE,
                Some(CALLBACK.into()),
                None,
                Some(r#"{"status":0}"#.into()),
                None,
            ),
            Ok(PortalSession {
                cookies: String::new(),
                ..session
            })
        );
        assert_eq!(
            outcome(CLOSED, None, None, None, None),
            Err(PortalFailure::Closed)
        );
        assert_eq!(
            outcome(TIMED_OUT, None, None, None, None),
            Err(PortalFailure::TimedOut)
        );
        assert_eq!(
            outcome(UNAVAILABLE, None, None, None, None),
            Err(PortalFailure::Unavailable)
        );
        // The platform names the failure when it can; the text stays its own.
        assert_eq!(
            outcome(FAILED, None, None, None, None),
            Err(PortalFailure::Failed(UNSPECIFIED.into()))
        );
        assert_eq!(
            outcome(
                FAILED,
                None,
                None,
                None,
                Some("the page renderer ended".into())
            ),
            Err(PortalFailure::Failed("the page renderer ended".into()))
        );
        // A code of a later version, and a success that lacks its parts.
        assert_eq!(
            outcome(99, None, None, None, None),
            Err(PortalFailure::Failed(UNSPECIFIED.into()))
        );
        for (url, cookies, handoff) in [
            (None, None, None),
            (Some(CALLBACK.into()), None, None),
            (None, None, Some(r#"{"status":0}"#.into())),
            (Some(String::new()), None, Some(r#"{"status":0}"#.into())),
            (Some(CALLBACK.into()), None, Some(String::new())),
        ] {
            assert_eq!(
                outcome(DONE, url, cookies, handoff, None),
                Err(PortalFailure::Failed(
                    "the browser reported a session without its page or its handoff".into()
                ))
            );
        }
    }
}
