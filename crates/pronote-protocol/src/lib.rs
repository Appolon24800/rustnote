//! Wire protocol client for PRONOTE instances.
//!
//! Layering, bottom to top:
//!
//! * [`transport`] carries HTTP requests and the cookie jar.
//! * [`crypto`] holds the AES, hash and RSA primitives the protocol uses.
//! * [`html`] reads the session attributes from the espace page.
//! * [`space`] names the user spaces and their pages.
//! * [`discovery`] finds instances and lists what they serve.
//! * [`session`] creates a session, sequences request numbers and applies
//!   compression and encryption to payloads.
//! * [`auth`] holds the challenge, QR-code and key-derivation helpers.
//! * [`ent`] logs in through an ENT (CAS, OpenID Connect, ...) and yields the
//!   cookies a PRONOTE session needs. Its login routes come from the
//!   catalogue embedded in the crate, `data/providers.json`.
//! * [`api`] builds typed request payloads for each PRONOTE function.
//!
//! Nothing in this crate knows about grades or lessons. It returns
//! `serde_json::Value` and the `pronote-core` crate turns those into models.
//!
//! The demonstration instance of Index Éducation,
//! `https://demo.index-education.net/pronote/`, serves every feature this
//! crate talks to; the opt-in tests under `tests/` run against it.

// These types hold credentials, or arbitrary wire data that can embed them.
macro_rules! redacted_debug {
    ($($name:ident),+ $(,)?) => {$(
        impl std::fmt::Debug for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(concat!(stringify!($name), " { [redacted] }"))
            }
        }
    )+};
}

pub mod api;
pub mod auth;
pub mod crypto;
pub mod discovery;
pub mod ent;
pub mod error;
pub mod html;
pub mod session;
pub mod space;
pub mod transport;

pub use discovery::{InstanceInfo, InstanceSpace, School};
pub use error::{Error, Result};
pub use html::SessionAttributes;
pub use session::{
    AuthInfo, Credentials, InstanceParams, PeriodRef, Request, Session, SessionConfig,
};
pub use space::Space;
pub use transport::{Method, Response, Transport};

#[cfg(test)]
mod redaction_tests {
    use serde_json::json;
    use url::Url;

    use super::*;
    use crate::auth::QrCode;
    use crate::ent::{forms, BrowserFlow, EntFlowSpec, Handoff, MobileEnrollment};
    use crate::session::{LoginOptions, Reply, SessionOptions};
    use crate::transport::{CookieJar, MockReply, Request as HttpRequest};

    #[test]
    fn wire_data_and_credentials_are_redacted() {
        let secret = "PRIVATE-CREDENTIAL";
        let url = Url::parse(&format!("https://school.example/?token={secret}")).unwrap();
        let jar = CookieJar::new();
        jar.set(&url, "session", secret);
        let auth = AuthInfo {
            mobile_token: Some(secret.into()),
            ..AuthInfo::default()
        };
        let mut route = crate::ent::route("ent-27").unwrap().clone();
        route.start_url = url.clone();
        let items: Vec<Box<dyn std::fmt::Debug>> = vec![
            Box::new(auth.clone()),
            Box::new(route),
            Box::new(Credentials::MobileToken {
                login: secret.into(),
                token: secret.into(),
                app_uuid: secret.into(),
                account_pin: Some(secret.into()),
                device_name: None,
            }),
            Box::new(LoginOptions {
                account_pin: Some(secret.into()),
                ..LoginOptions::default()
            }),
            Box::new(SessionOptions {
                client_identifier: Some(secret.into()),
                ..SessionOptions::default()
            }),
            Box::new(SessionAttributes {
                ent_password: Some(secret.into()),
                ..SessionAttributes::default()
            }),
            Box::new(QrCode {
                login: secret.into(),
                jeton: secret.into(),
                url: url.to_string(),
                with_login_page: true,
            }),
            Box::new(BrowserFlow::OpenInBrowser {
                url: url.clone(),
                redirect_url: None,
                redirect_prefix: None,
            }),
            Box::new(EntFlowSpec::Cas { url: url.clone() }),
            Box::new(forms::forms(
                &url,
                &format!("<form><input name='csrf' value='{secret}'></form>"),
            )),
            Box::new(Handoff {
                login: secret.into(),
                token: secret.into(),
            }),
            Box::new(
                MobileEnrollment::new(
                    &Url::parse("https://school.example/pronote/mobile.eleve.html").unwrap(),
                    secret,
                    secret,
                    1036,
                )
                .unwrap(),
            ),
            Box::new(MockReply::text(secret).at(url.clone())),
            Box::new(
                HttpRequest::post(url.clone(), secret.as_bytes()).with_header("Cookie", secret),
            ),
            Box::new(Response {
                final_url: url,
                status: 200,
                headers: vec![("Set-Cookie".into(), secret.into())],
                body: secret.as_bytes().into(),
            }),
            Box::new(jar),
            Box::new(Reply {
                data: json!(secret),
                files: vec![secret.into()],
                ..Reply::default()
            }),
            Box::new(Request::general("Identification", json!(secret))),
        ];
        for item in items {
            assert!(!format!("{item:?} {item:#?}").contains(secret));
        }
        assert!(!serde_json::to_string(&auth).unwrap().contains(secret));
    }
}
