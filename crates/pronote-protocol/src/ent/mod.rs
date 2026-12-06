//! ENT (Espace Numérique de Travail) logins.
//!
//! A catalogue route or an explicitly configured provider can submit a
//! supported HTTPS password form. Interactive routes use a browser.
//! After a delegated PRONOTE page is reached, open the session with the same
//! transport and authenticate with `Credentials::Password { pour_ent: true }`.
//!
//! [`MobileEnrollment`] is the other way: the browser signs in on the espace
//! itself and hands over the mobile token the instance issues there, and the
//! session then authenticates with `Credentials::MobileToken`.

//!
//! ```no_run
//! # async fn sign_in() -> pronote_protocol::Result<()> {
//! use pronote_protocol::{ent::{self, EntStep}, transport::ReqwestTransport};
//! let transport = ReqwestTransport::default_client()?;
//! let espace = url::Url::parse("https://school.example/pronote/mobile.eleve.html").unwrap();
//! let result = ent::login("ent-27", &transport, &espace, "login", "password").await?;
//! if let EntStep::Browser(flow) = result {
//!     // Ask the host application to open the browser step.
//!     let _ = flow;
//! }
//! # Ok(())
//! # }
//! ```

pub mod forms;

mod catalogue;
mod enrollment;
mod flows;

use async_trait::async_trait;
use url::Url;

use crate::error::{Error, Result};
use crate::html;
use crate::transport::{validate_http_url, Request, Response, Transport};
use crate::Space;

pub use catalogue::{EntFlowKind, EntFlowVariant, EntHeadless, EntRoute, EntRouteKind};
pub use enrollment::{
    EnrollmentCookie, Handoff, HandoffError, MobileEnrollment, ENROLLMENT_WINDOW,
    LANGUAGE_COOKIE_LIFETIME,
};

/// Every login route of the catalogue, sorted by id.
pub fn routes() -> &'static [EntRoute] {
    catalogue::routes()
}

/// The route with that id.
pub fn route(id: &str) -> Option<&'static EntRoute> {
    if let Some(exact) = routes().iter().find(|route| route.id == id) {
        return Some(exact);
    }
    let mut matching = routes()
        .iter()
        .filter(|route| route.aliases.iter().any(|alias| alias == id));
    let found = matching.next()?;
    matching.next().is_none().then_some(found)
}

/// The most specific catalogue route whose HTTPS origin, path and fixed
/// parameters match the entry. Ambiguous matches require a browser.
pub fn detect(start_url: &Url) -> Option<&'static EntRoute> {
    validate_http_url(start_url, false).ok()?;
    let rank = |entry: &EntRoute| {
        (
            entry.start_url.path().len(),
            entry
                .start_url
                .query_pairs()
                .filter(|(_, value)| !value.is_empty())
                .count(),
        )
    };
    let mut matching = routes()
        .iter()
        .filter(|entry| entry.matches(start_url))
        .collect::<Vec<_>>();
    matching.sort_by_key(|entry| std::cmp::Reverse(rank(entry)));
    let best = *matching.first()?;
    (!matching
        .get(1)
        .is_some_and(|other| rank(other) == rank(best)))
    .then_some(best)
}

/// The headless exchange of the route with that id, or `None` when the route
/// needs a browser or does not exist.
pub fn flow(route_id: &str) -> Option<&'static EntFlowSpec> {
    route(route_id)?.headless_flow()
}

/// The flow kind of the route with that id.
pub fn flow_kind(route_id: &str) -> Option<EntFlowKind> {
    route(route_id).map(|route| route.flow)
}

/// Outcome of an ENT login that needs a browser.
#[derive(Clone)]
pub enum BrowserFlow {
    /// Open `url` in an isolated browser profile for this transaction.
    OpenInBrowser {
        /// The page the user signs in on.
        url: Url,
        /// The espace page the sign-in returns to.
        redirect_url: Option<Url>,
        /// Legacy field. The protocol never accepts a URL prefix as a callback.
        redirect_prefix: Option<String>,
    },
}

impl BrowserFlow {
    /// Checks the callback URL against the configured HTTPS origin and espace.
    /// The host still needs to authenticate the browser transaction before
    /// handling any cookie or token from it.
    pub fn validate_callback(&self, callback: &Url) -> Result<()> {
        validate_http_url(callback, false)?;
        let Self::OpenInBrowser { redirect_url, .. } = self;
        if redirect_url.as_ref().is_some_and(|expected| {
            validate_http_url(expected, false).is_ok()
                && expected
                    .path_segments()
                    .and_then(Iterator::last)
                    .and_then(Space::from_page)
                    .is_some()
                && flows::is_callback(callback, expected)
        }) {
            Ok(())
        } else {
            Err(Error::UnsafeDestination)
        }
    }
}

/// What an ENT sign-in needs from the host.
#[derive(Debug, Clone)]
pub enum EntStep {
    /// The sign-in finished on its own. Cookies are already in the transport.
    Done,
    /// The sign-in needs the user and a browser session.
    Browser(BrowserFlow),
}

/// The headless exchanges, with the addresses they need. [`EntRoute`]
/// holds the exchange of each route whose catalogue evidence allows one.
#[derive(Clone, PartialEq, Eq)]
pub enum EntFlowSpec {
    /// GET `url` and submit its CAS login form.
    Cas { url: Url },
    /// GET `url`, post its `SAMLRequest` form when it has one, then sign in
    /// to EduConnect and post EduConnect's answer to the service.
    EduConnect { url: Url },
    /// POST `email` and `password` to `url`, the login of an Open ENT NG portal.
    OpenEntNg { url: Url },
    /// An unsolicited ÉduConnect sign-in that requires a browser. The legacy
    /// local login URL remains in the configuration for compatibility.
    OpenEntNgEduConnect { provider_id: String, login_url: Url },
    /// Index Éducation's hub EduConnect at `url`, with the instance as
    /// service.
    HubEduConnect { url: Url },
    /// GET `url` and submit the form that has the `user_field` and
    /// `password_field` inputs.
    Form {
        url: Url,
        user_field: String,
        password_field: String,
    },
    /// Toutatice: the WAYF form of `portal`, EduConnect, then the call that
    /// binds the EduConnect session to the portal.
    Toutatice { portal: Url },
    /// Oze ENT (Kosmos): the Keycloak login at `url`, then the account's
    /// PRONOTE entry.
    Oze { url: Url },
    /// OpenID Connect: the login form of the authorization endpoint `url`.
    Oidc { url: Url },
}

impl EntFlowSpec {
    /// The page the exchange opens first, for those that start from a page.
    /// `None` for the exchanges that start from addresses of their own.
    fn page(&self) -> Option<&Url> {
        match self {
            EntFlowSpec::Cas { url }
            | EntFlowSpec::EduConnect { url, .. }
            | EntFlowSpec::OpenEntNg { url }
            | EntFlowSpec::Form { url, .. }
            | EntFlowSpec::Oze { url }
            | EntFlowSpec::Oidc { url } => Some(url),
            EntFlowSpec::OpenEntNgEduConnect { .. }
            | EntFlowSpec::HubEduConnect { .. }
            | EntFlowSpec::Toutatice { .. } => None,
        }
    }
}

/// A sign-in an instance can hand over to.
#[async_trait]
pub trait EntFlow: Send + Sync {
    /// Runs the sign-in for `identifiant` and `password`. `pronote_url` is the
    /// espace page the cookies must be valid for.
    async fn login(
        &self,
        transport: &dyn Transport,
        pronote_url: &Url,
        identifiant: &str,
        password: &str,
    ) -> Result<EntStep>;

    /// Runs the sign-in from `start_url`, the page the instance redirected
    /// to, when the exchange can start there. The others run like
    /// [`EntFlow::login`].
    async fn login_from(
        &self,
        transport: &dyn Transport,
        start_url: &Url,
        pronote_url: &Url,
        identifiant: &str,
        password: &str,
    ) -> Result<EntStep>;
}

#[async_trait]
impl EntFlow for EntFlowSpec {
    async fn login(
        &self,
        transport: &dyn Transport,
        pronote_url: &Url,
        identifiant: &str,
        password: &str,
    ) -> Result<EntStep> {
        let start = match self {
            Self::OpenEntNgEduConnect { .. } => pronote_url,
            Self::HubEduConnect { url } => url,
            Self::Toutatice { portal } => portal,
            other => other.page().expect("form adapters have an entry page"),
        };
        self.login_from(transport, start, pronote_url, identifiant, password)
            .await
    }

    async fn login_from(
        &self,
        transport: &dyn Transport,
        start_url: &Url,
        pronote_url: &Url,
        identifiant: &str,
        password: &str,
    ) -> Result<EntStep> {
        validate_http_url(pronote_url, false)?;
        let browser = || browser_step(pronote_url.clone(), Some(pronote_url.clone()));
        let (provider, form) = match self {
            Self::Cas { url } => (url, flows::Form::Cas),
            Self::OpenEntNg { url } => (
                url,
                flows::Form::Local {
                    user: "email",
                    password: "password",
                },
            ),
            Self::Form {
                url,
                user_field,
                password_field,
            } => (
                url,
                flows::Form::Local {
                    user: user_field,
                    password: password_field,
                },
            ),
            Self::Oidc { url } => (url, flows::Form::Keycloak),
            // These exchanges need issuer-specific transitions and interactive
            // steps that the anonymous catalogue probes do not establish.
            _ => return Ok(browser()),
        };
        if flows::local_login(
            transport,
            provider,
            start_url,
            pronote_url,
            form,
            identifiant,
            password,
        )
        .await?
        {
            Ok(EntStep::Done)
        } else {
            Ok(browser())
        }
    }
}

fn delegated_page(response: &Response, expected: &Url) -> Result<bool> {
    if response.status != 200 || !flows::is_callback(&response.final_url, expected) {
        return Ok(false);
    }
    let page = expected.path_segments().and_then(Iterator::last);
    let Some(space) = page.and_then(Space::from_page) else {
        return Ok(false);
    };
    let attributes = match html::parse_start_attributes(&response.text()?) {
        Err(Error::Protocol(_)) => return Ok(false),
        result => result?,
    };
    Ok(attributes.session_id > 0
        && attributes.space == space.genre(page.is_some_and(|name| name.starts_with("mobile.")))
        && attributes.delegated_credentials().is_some())
}

/// The browser step for a page the client cannot sign in to by itself.
pub fn browser_step(url: Url, redirect_url: Option<Url>) -> EntStep {
    EntStep::Browser(BrowserFlow::OpenInBrowser {
        url,
        redirect_url,
        redirect_prefix: None,
    })
}

/// Runs the sign-in from `start_url`, the route's own page or the one an
/// instance redirected to.
async fn login_route(
    route: &EntRoute,
    transport: &dyn Transport,
    start_url: Url,
    pronote_url: &Url,
    identifiant: &str,
    password: &str,
) -> Result<EntStep> {
    validate_http_url(pronote_url, false)?;
    validate_http_url(&start_url, false)?;
    if !route.matches(&start_url) {
        return Ok(browser_step(pronote_url.clone(), Some(pronote_url.clone())));
    }
    match route.headless_flow() {
        Some(spec) => {
            spec.login_from(transport, &start_url, pronote_url, identifiant, password)
                .await
        }
        None => {
            let browser_url = match route.browser_route.as_deref().and_then(self::route) {
                Some(current) => current.start_url.clone(),
                None if start_url
                    .query_pairs()
                    .any(|(key, value)| key == "service" && value.is_empty()) =>
                {
                    pronote_url.clone()
                }
                None => start_url,
            };
            validate_http_url(&browser_url, false)?;
            Ok(browser_step(browser_url, Some(pronote_url.clone())))
        }
    }
}

/// Runs the sign-in of a catalogue route. On [`EntStep::Done`] the transport
/// holds the cookies: open the session on it and log in with
/// `Credentials::Password { pour_ent: true }`. On [`EntStep::Browser`] the
/// user signs in with a browser and the route's credentials are not used.
pub async fn login(
    route_id: &str,
    transport: &dyn Transport,
    pronote_url: &Url,
    identifiant: &str,
    password: &str,
) -> Result<EntStep> {
    let route = route(route_id).ok_or_else(|| Error::Unsupported("unknown ENT route".into()))?;
    login_route(
        route,
        transport,
        route.start_url.clone(),
        pronote_url,
        identifiant,
        password,
    )
    .await
}

/// Checks whether the instance has completed delegation. An instance-selected
/// redirect needs a browser because this call carries no trusted issuer choice.
pub async fn login_delegated(
    transport: &dyn Transport,
    espace_url: &Url,
    _identifiant: &str,
    _password: &str,
) -> Result<EntStep> {
    match instance_redirect(transport, espace_url).await? {
        None => Ok(EntStep::Done),
        Some(_) => Ok(browser_step(espace_url.clone(), Some(espace_url.clone()))),
    }
}

/// Uses the current delegation URL issued by the instance, with credentials
/// scoped to the catalogue issuer chosen by the caller.
pub async fn login_delegated_for(
    route_id: &str,
    transport: &dyn Transport,
    espace_url: &Url,
    identifiant: &str,
    password: &str,
) -> Result<EntStep> {
    let issuer = route(route_id).ok_or_else(|| Error::Unsupported("unknown ENT route".into()))?;
    match instance_redirect(transport, espace_url).await? {
        None => Ok(EntStep::Done),
        Some(start) => {
            login_route(issuer, transport, start, espace_url, identifiant, password).await
        }
    }
}

async fn instance_redirect(transport: &dyn Transport, espace_url: &Url) -> Result<Option<Url>> {
    validate_http_url(espace_url, false)?;
    let response = transport
        .request(Request::get(espace_url.clone()).following_redirects(false))
        .await?;
    if response.final_url != *espace_url {
        return Err(Error::UnsafeDestination);
    }
    if delegated_page(&response, espace_url)? {
        return Ok(None);
    }
    if let Some(target) = flows::location(&response)? {
        return Ok(Some(target));
    }
    if response.status == 200 {
        return Err(Error::Unsupported(
            "the instance did not return a delegated session".into(),
        ));
    }
    Err(Error::Http {
        status: response.status,
        body: String::new(),
    })
}

/// Runs the sign-in that matches `start_url`: the catalogue route it belongs
/// to, or the browser when the catalogue knows none.
pub async fn login_at(
    transport: &dyn Transport,
    start_url: Url,
    pronote_url: &Url,
    identifiant: &str,
    password: &str,
) -> Result<EntStep> {
    match detect(&start_url) {
        Some(route) => {
            login_route(
                route,
                transport,
                start_url,
                pronote_url,
                identifiant,
                password,
            )
            .await
        }
        None => {
            validate_http_url(pronote_url, false)?;
            Ok(browser_step(pronote_url.clone(), Some(pronote_url.clone())))
        }
    }
}

redacted_debug!(BrowserFlow, EntFlowSpec);

#[cfg(test)]
mod tests;
