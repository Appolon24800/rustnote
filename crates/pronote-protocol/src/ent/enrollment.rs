//! Mobile enrollment of an espace that delegates its login to an ENT.
//!
//! The official shell opens a delegated espace in a browser after setting
//! three cookies on the instance, which ask it for the validation of a
//! mobile application. The user signs in on the pages of the ENT. Back on
//! the espace, the web client of the instance authenticates the session and
//! exposes the result on the page. This module names the cookies, the page
//! and the handoff, and reads the handoff strictly, so that a host
//! application runs the browser without knowing the details.
//!
//! Nothing here talks to the network or to a browser.

use std::time::Duration;

use serde_json::Value;
use url::Url;

use crate::error::{Error, Result};
use crate::transport::validate_http_url;

/// How long the enrollment cookies stay valid from the moment the browser
/// receives them, as the official shell sets them. The sign-in has to reach
/// the espace again and let the web client authenticate within that time.
pub const ENROLLMENT_WINDOW: Duration = Duration::from_secs(5 * 60);

/// How long the browser keeps the cookie that names the language of the
/// interface: a year, as the official shell sets it.
pub const LANGUAGE_COOKIE_LIFETIME: Duration = Duration::from_secs(365 * 24 * 60 * 60);

/// Longest handoff read from a page. It holds a login, a token and a label.
const HANDOFF_LIMIT: usize = 16 * 1024;

/// Longest value carried by an enrollment cookie.
const VALUE_LIMIT: usize = 1024;

/// A cookie the browser holds before it opens the delegated espace. Its
/// value can be a token of the instance.
#[derive(Clone, PartialEq, Eq)]
pub struct EnrollmentCookie {
    /// The address the cookie is bound to: the instance root, so that its
    /// directory is the one of the espace.
    pub url: Url,
    pub name: &'static str,
    pub value: String,
    /// How long the browser keeps the cookie.
    pub lifetime: Option<Duration>,
}

impl std::fmt::Debug for EnrollmentCookie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EnrollmentCookie")
            .field("url", &self.url)
            .field("name", &self.name)
            .field("value", &"[redacted]")
            .field("lifetime", &self.lifetime)
            .finish()
    }
}

/// The mobile token an espace page handed over.
#[derive(Clone, PartialEq, Eq)]
pub struct Handoff {
    /// The login the token belongs to.
    pub login: String,
    /// `mdp` of the handoff: the token of the mobile application that the
    /// instance gave its web session.
    pub token: String,
}

impl std::fmt::Debug for Handoff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Handoff { [redacted] }")
    }
}

/// Why the handoff of a page gives no mobile token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HandoffError {
    /// The handoff did not come from the espace of the enrollment.
    #[error("the handoff did not come from the espace of the enrollment")]
    NotTheEspace,
    /// The instance refused the sign-in.
    #[error("the instance refused the mobile sign-in")]
    Refused,
    /// The page exposed no complete handoff: unreadable text, another
    /// status, or no login or token.
    #[error("the espace page exposed no mobile token")]
    NoToken,
}

/// A delegated espace whose sign-in runs in a browser.
#[derive(Clone, PartialEq)]
pub struct MobileEnrollment {
    /// The mobile page of the space, the address the sign-in ends on.
    espace: Url,
    cookies: Vec<EnrollmentCookie>,
}

impl std::fmt::Debug for MobileEnrollment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MobileEnrollment")
            .field("espace", &self.espace)
            .field("cookies", &self.cookies)
            .finish()
    }
}

impl MobileEnrollment {
    /// Prepares the enrollment of `espace`, the mobile page of a space whose
    /// sign-in the instance delegates. `cas_token` is the `jetonCAS` of the
    /// instance's information file, `application_uuid` the stable identifier
    /// of this application and `language_lcid` the value the instance's
    /// `ielang` cookie takes for the language of the interface.
    pub fn new(
        espace: &Url,
        cas_token: &str,
        application_uuid: &str,
        language_lcid: u16,
    ) -> Result<Self> {
        validate_http_url(espace, false)?;
        let value = |text: &str, what: &str| {
            (!text.is_empty()
                && text.len() <= VALUE_LIMIT
                && text.bytes().all(|byte| {
                    byte >= 0x80 || (byte.is_ascii_graphic() && !b"\" ,;\\".contains(&byte))
                }))
            .then(|| text.to_owned())
            .ok_or_else(|| Error::Unsupported(format!("the mobile enrollment needs {what}")))
        };
        let validation = value(cas_token, "the token of the instance")?;
        let uuid = value(application_uuid, "the identifier of the application")?;
        let root = crate::session::instance_root(espace)?;
        Ok(Self {
            espace: espace.clone(),
            cookies: vec![
                EnrollmentCookie {
                    url: root.clone(),
                    name: "validationAppliMobile",
                    value: validation,
                    lifetime: Some(ENROLLMENT_WINDOW),
                },
                EnrollmentCookie {
                    url: root.clone(),
                    name: "uuidAppliMobile",
                    value: uuid,
                    lifetime: Some(ENROLLMENT_WINDOW),
                },
                EnrollmentCookie {
                    url: root,
                    name: "ielang",
                    value: language_lcid.to_string(),
                    lifetime: Some(LANGUAGE_COOKIE_LIFETIME),
                },
            ],
        })
    }

    /// The espace, the address the sign-in ends on.
    pub fn espace(&self) -> &Url {
        &self.espace
    }

    /// The page the browser opens: the espace with `fd=1`, which makes the
    /// instance start the delegated sign-in. The request carries the
    /// enrollment cookies.
    pub fn page(&self) -> Url {
        let mut page = self.espace.clone();
        page.set_query(Some("fd=1"));
        page
    }

    /// The cookies the browser receives before it opens the page.
    pub fn cookies(&self) -> &[EnrollmentCookie] {
        &self.cookies
    }

    /// Whether `address` is the espace: same HTTPS origin and exact path,
    /// whatever its query and fragment are. This is the rule
    /// [`super::BrowserFlow::validate_callback`] applies to a callback.
    pub fn is_callback(&self, address: &Url) -> bool {
        validate_http_url(address, false).is_ok()
            && address.origin() == self.espace.origin()
            && address.path() == self.espace.path()
    }

    /// Reads the handoff that the page at `address` exposed. A handoff from
    /// another page than the espace is refused before it is read.
    pub fn handoff(&self, address: &Url, text: &str) -> std::result::Result<Handoff, HandoffError> {
        if !self.is_callback(address) {
            return Err(HandoffError::NotTheEspace);
        }
        if text.len() > HANDOFF_LIMIT {
            return Err(HandoffError::NoToken);
        }
        let Value::Object(fields) = serde_json::from_str(text).unwrap_or(Value::Null) else {
            return Err(HandoffError::NoToken);
        };
        // Only a number is a status: the web client writes one, and nothing
        // else counts as success.
        let status = fields
            .get("status")
            .and_then(Value::as_i64)
            .filter(|status| *status == 0 || *status == 1);
        match status {
            Some(1) => Err(HandoffError::Refused),
            Some(0) => {
                let field = |name: &str| {
                    fields.get(name).and_then(Value::as_str).filter(|value| {
                        !value.trim().is_empty() && !value.chars().any(char::is_control)
                    })
                };
                match (field("login"), field("mdp")) {
                    (Some(login), Some(token)) => Ok(Handoff {
                        login: login.to_owned(),
                        token: token.to_owned(),
                    }),
                    _ => Err(HandoffError::NoToken),
                }
            }
            _ => Err(HandoffError::NoToken),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ent::browser_step;
    use serde_json::json;

    const ESPACE: &str = "https://school.example/pronote/mobile.eleve.html";
    const TOKEN: &str = "fixture-cas-token";
    const UUID: &str = "0f2e9d6c-4b3a-4215-9687-1a2b3c4d5e6f";

    fn enrollment() -> MobileEnrollment {
        MobileEnrollment::new(&ESPACE.parse().unwrap(), TOKEN, UUID, 1036).unwrap()
    }

    fn handoff(value: &Value) -> String {
        value.to_string()
    }

    #[test]
    fn the_enrollment_needs_three_cookies_on_the_instance() {
        let enrollment = enrollment();
        let root = "https://school.example/pronote/";
        let cookies = enrollment.cookies();
        assert_eq!(
            cookies
                .iter()
                .map(|cookie| (
                    cookie.url.as_str(),
                    cookie.name,
                    cookie.value.as_str(),
                    cookie
                        .lifetime
                        .map(|lifetime| lifetime.as_secs())
                        .unwrap_or(0)
                ))
                .collect::<Vec<_>>(),
            [
                (root, "validationAppliMobile", TOKEN, 5 * 60),
                (root, "uuidAppliMobile", UUID, 5 * 60),
                (root, "ielang", "1036", 365 * 24 * 60 * 60),
            ]
        );
        // The page is the espace with `fd=1`, and nothing else.
        assert_eq!(
            enrollment.page().as_str(),
            "https://school.example/pronote/mobile.eleve.html?fd=1"
        );
        assert_eq!(enrollment.espace().as_str(), ESPACE);
        // The cookies live in the directory of the espace, whatever the depth of the instance.
        let deep = MobileEnrollment::new(
            &"https://school.example/pronote/2026/mobile.parent.html"
                .parse()
                .unwrap(),
            TOKEN,
            UUID,
            1033,
        )
        .unwrap();
        assert_eq!(
            deep.cookies()[0].url.as_str(),
            "https://school.example/pronote/2026/"
        );
        assert_eq!(
            deep.page().as_str(),
            "https://school.example/pronote/2026/mobile.parent.html?fd=1"
        );
        assert_eq!(deep.cookies()[2].value, "1033");
    }

    #[test]
    fn an_incomplete_enrollment_is_refused() {
        let espace = ESPACE.parse().unwrap();
        for token in [
            "",
            "with space",
            "a;b",
            "a,b",
            "a\nb",
            "a\"b",
            &"t".repeat(1025),
        ] {
            assert!(
                MobileEnrollment::new(&espace, token, UUID, 1036).is_err(),
                "{token:?}"
            );
        }
        for uuid in ["", "with space", "a;b", &"u".repeat(1025)] {
            assert!(MobileEnrollment::new(&espace, TOKEN, uuid, 1036).is_err());
        }
        for (address, error) in [
            (
                "http://school.example/pronote/mobile.eleve.html",
                Error::UnsafeDestination,
            ),
            (
                "https://user@school.example/pronote/mobile.eleve.html",
                Error::UnsafeDestination,
            ),
            (
                "file:///pronote/mobile.eleve.html",
                Error::UnsafeDestination,
            ),
        ] {
            let address = address.parse().unwrap();
            assert_eq!(
                MobileEnrollment::new(&address, TOKEN, UUID, 1036),
                Err(error),
                "{address}"
            );
        }
        // An address with characters outside ASCII reaches the browser
        // encoded. The espace, its cookies and the callback are compared in
        // that one form.
        let accents = MobileEnrollment::new(
            &"https://school.example/élève/mobile.eleve.html"
                .parse()
                .unwrap(),
            TOKEN,
            UUID,
            1036,
        )
        .unwrap();
        let encoded = "https://school.example/%C3%A9l%C3%A8ve/mobile.eleve.html";
        assert_eq!(accents.espace().as_str(), encoded);
        assert_eq!(
            accents.cookies()[0].url.as_str(),
            "https://school.example/%C3%A9l%C3%A8ve/"
        );
        assert!(accents.is_callback(&encoded.parse().unwrap()));
        // Nothing in a value that a cookie cannot carry is accepted, and
        // the error says nothing of what was refused.
        let error = MobileEnrollment::new(&espace, "a b", UUID, 1036).unwrap_err();
        assert_eq!(
            error.to_string(),
            "unsupported: the mobile enrollment needs the token of the instance"
        );
    }

    #[test]
    fn only_the_espace_of_the_instance_is_the_callback() {
        let enrollment = enrollment();
        let url = |address: &str| address.parse().unwrap();
        for address in [
            ESPACE,
            "https://school.example/pronote/mobile.eleve.html?fd=1",
            "https://school.example/pronote/mobile.eleve.html?ticket=ST-1#fin",
            "https://SCHOOL.example:443/pronote/mobile.eleve.html",
        ] {
            assert!(enrollment.is_callback(&url(address)), "{address}");
        }
        for address in [
            "https://ent.example/pronote/mobile.eleve.html",
            "https://school.example:8443/pronote/mobile.eleve.html",
            "https://school.example/pronote/mobile.parent.html",
            "https://school.example/pronote/",
            "https://school.example/pronote/mobile.eleve.html/",
            "https://school.example/mobile.eleve.html",
            "http://school.example/pronote/mobile.eleve.html",
            "https://user@school.example/pronote/mobile.eleve.html",
            "about:blank",
        ] {
            assert!(!enrollment.is_callback(&url(address)), "{address}");
        }
        // The rule is the one of a browser step of the ENT flows.
        let step = browser_step(ESPACE.parse().unwrap(), Some(ESPACE.parse().unwrap()));
        let crate::ent::EntStep::Browser(flow) = step else {
            panic!("a browser step");
        };
        for address in [
            ESPACE,
            "https://school.example/pronote/mobile.eleve.html?fd=1",
            "https://school.example/pronote/mobile.eleve.html?ticket=ST-1",
            "https://ent.example/pronote/mobile.eleve.html",
            "https://school.example/pronote/mobile.parent.html",
            "http://school.example/pronote/mobile.eleve.html",
            "https://school.example/pronote/mobile.eleve.html/",
            "https://user@school.example/pronote/mobile.eleve.html",
        ] {
            assert_eq!(
                enrollment.is_callback(&url(address)),
                flow.validate_callback(&url(address)).is_ok(),
                "{address}"
            );
        }
    }

    #[test]
    fn a_successful_handoff_gives_the_login_and_the_token() {
        let enrollment = enrollment();
        let espace = ESPACE.parse().unwrap();
        let with_query = "https://school.example/pronote/mobile.eleve.html?fd=1"
            .parse()
            .unwrap();
        let signed_in = json!({
            "status": 0, "libelle": "PARENT Fanny", "login": "FANNY.P", "mdp": "a-mobile-token"
        });
        assert_eq!(
            enrollment.handoff(&espace, &handoff(&signed_in)).unwrap(),
            Handoff {
                login: "FANNY.P".into(),
                token: "a-mobile-token".into()
            }
        );
        // Spaces and the label are the page's; the login and the token are taken as written.
        let spaced = json!({"status": 0, "login": " FANNY.P ", "mdp": "tokén-ünïcode-1234"});
        assert_eq!(
            enrollment
                .handoff(&with_query, &handoff(&spaced))
                .unwrap()
                .token,
            "tokén-ünïcode-1234"
        );
        assert_eq!(
            enrollment
                .handoff(&with_query, &handoff(&spaced))
                .unwrap()
                .login,
            " FANNY.P "
        );
        // Nothing of a handoff prints.
        let handoff = enrollment.handoff(&espace, &handoff(&signed_in)).unwrap();
        for text in [
            format!("{handoff:?}"),
            format!("{handoff:#?}"),
            format!("{:?}", enrollment.cookies()[0]),
            format!("{enrollment:?}"),
        ] {
            assert!(!text.contains("a-mobile-token"), "{text}");
            assert!(!text.contains(TOKEN), "{text}");
        }
    }

    #[test]
    fn a_refusing_handoff_is_told_from_an_incomplete_one() {
        let enrollment = enrollment();
        let espace = ESPACE.parse().unwrap();
        let refused = json!({"status": 1, "message": "Identifiant ou mot de passe incorrect"});
        assert_eq!(
            enrollment.handoff(&espace, &handoff(&refused)),
            Err(HandoffError::Refused)
        );
        // The instance issued no token, or the page is not the handoff of a
        // mobile validation: there is nothing to store an account with.
        for value in [
            json!({"status": 0}),
            json!({"status": 0, "login": "FANNY.P"}),
            json!({"status": 0, "login": "FANNY.P", "mdp": null}),
            json!({"status": 0, "login": "FANNY.P", "mdp": ""}),
            json!({"status": 0, "login": "FANNY.P", "mdp": "  "}),
            json!({"status": 0, "login": "FANNY.P", "mdp": "a\nb"}),
            json!({"status": 0, "login": "", "mdp": "a-token"}),
            json!({"status": 0, "login": 42, "mdp": "a-token"}),
            json!({"status": 0, "login": "FANNY.P", "mdp": ["a-token"]}),
            json!({"status": "0", "login": "FANNY.P", "mdp": "a-token"}),
            json!({"status": 0.0, "login": "FANNY.P", "mdp": "a-token"}),
            json!({"status": false, "login": "FANNY.P", "mdp": "a-token"}),
            json!({"status": 2, "login": "FANNY.P", "mdp": "a-token"}),
            json!({"status": -1}),
            json!({"login": "FANNY.P", "mdp": "a-token"}),
            json!(["status", 0]),
            json!("signed in"),
            json!(null),
            json!({}),
        ] {
            assert_eq!(
                enrollment.handoff(&espace, &handoff(&value)),
                Err(HandoffError::NoToken),
                "{value}"
            );
        }
        for text in [
            "",
            "   ",
            "<html>Signé</html>",
            "{\"status\":0,\"login\":\"FANNY.P\",\"mdp\":\"a-token\"}trailing",
            "{\"status\":0,",
            &" ".repeat(HANDOFF_LIMIT + 1),
        ] {
            assert_eq!(
                enrollment.handoff(&espace, text),
                Err(HandoffError::NoToken),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_handoff_of_another_page_is_refused_before_it_is_read() {
        let enrollment = enrollment();
        let signed_in = handoff(&json!({"status": 0, "login": "FANNY.P", "mdp": "a-token"}));
        for address in [
            "https://ent.example/pronote/mobile.eleve.html",
            "https://school.example/pronote/mobile.parent.html",
            "http://school.example/pronote/mobile.eleve.html",
            "https://school.example/pronote/mobile.eleve.html/",
            "https://user@school.example/pronote/mobile.eleve.html",
        ] {
            let address = address.parse().unwrap();
            assert_eq!(
                enrollment.handoff(&address, &signed_in),
                Err(HandoffError::NotTheEspace),
                "{address}"
            );
        }
    }
}
