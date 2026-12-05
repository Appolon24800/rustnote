//! ENT (Espace Numérique de Travail) logins.
//!
//! Most ENT logins submit the user's credentials to the provider, follow
//! redirects, and end with cookies for the PRONOTE instance. The session then
//! opens the espace page with those cookies and receives `e` and `f` in
//! `Start({...})`, which replace the identifiant and password.
//!
//! ```no_run
//! # use pronote_protocol::{ent::{self, EntStep}, Credentials, Session, SessionConfig, Space};
//! # use pronote_protocol::transport::ReqwestTransport;
//! # async fn run() -> pronote_protocol::Result<()> {
//! let transport = std::sync::Arc::new(ReqwestTransport::default_client()?);
//! let espace = url::Url::parse("https://inst.example.fr/pronote/mobile.eleve.html").unwrap();
//! // 1. The route's flow runs on the transport and leaves its cookies there,
//! //    or the sign-in needs a browser.
//! match ent::login("mon-bureau-numerique", &*transport, &espace, "identifiant", "mot de passe").await? {
//!     EntStep::Done => {}
//!     EntStep::Browser(flow) => { /* open `flow` in a browser */ }
//! }
//! // 2. The session opens the espace page with them.
//! let mut session = Session::open(SessionConfig {
//!     url: espace,
//!     space: Space::Student,
//!     mobile: true,
//!     user_agent: "Rustnote".into(),
//!     accept_language: "fr-FR,fr;q=0.9".into(),
//!     transport,
//! }).await?;
//! session.login(&Credentials::Password {
//!     identifiant: String::new(),
//!     password: String::new(),
//!     pour_ent: true,
//! }).await?;
//! # let _ = ent::routes();
//! # Ok(())
//! # }
//! ```
//!
//! The routes come from the catalogue embedded in the crate ([`routes`]).
//! Each route has a flow kind and, among the six kinds, maps to a headless
//! exchange ([`EntFlowSpec`], for CAS, Keycloak, OpenID Connect and the
//! form-then-redirect portals) or to the browser step ([`EntStep::Browser`],
//! for the `browser` and `cookies-only` kinds and for every route the
//! catalogue marks `required` or `unknown`). [`login`] runs the route's
//! sign-in by id; [`login_delegated`] lets the instance say which ENT it
//! delegates to.

pub mod forms;

mod catalogue;
mod flows;

use async_trait::async_trait;
use url::Url;

use crate::error::{Error, Result};
use crate::html;
use crate::transport::{Request, Transport};

pub use catalogue::{EntFlowKind, EntFlowVariant, EntHeadless, EntRoute, EntRouteKind};

/// Every login route of the catalogue, sorted by id.
pub fn routes() -> &'static [EntRoute] {
    catalogue::routes()
}

/// The route with that id.
pub fn route(id: &str) -> Option<&'static EntRoute> {
    routes().iter().find(|route| route.id == id)
}

/// The route an instance delegates to: the one whose start URL `start_url`
/// begins with, the longest one when several share a server. `None` for an
/// address the catalogue does not know.
pub fn detect(start_url: &Url) -> Option<&'static EntRoute> {
    routes()
        .iter()
        .filter(|route| route.matches(start_url))
        .max_by_key(|route| route.start_url.as_str().len())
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
#[derive(Debug, Clone)]
pub enum BrowserFlow {
    /// Open `url` in the system browser; the login ends on `redirect_url`
    /// or any URL starting with `redirect_prefix`.
    OpenInBrowser {
        /// The page the user signs in on.
        url: Url,
        /// The espace page the sign-in returns to.
        redirect_url: Option<Url>,
        /// The start of the URLs the sign-in can return to.
        redirect_prefix: Option<String>,
    },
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntFlowSpec {
    /// GET `url` and submit its CAS login form.
    Cas { url: Url },
    /// GET `url`, post its `SAMLRequest` form when it has one, then sign in
    /// to EduConnect and post EduConnect's answer to the service.
    EduConnect { url: Url },
    /// POST `email` and `password` to `url`, the login of an Open ENT NG portal.
    OpenEntNg { url: Url },
    /// EduConnect's unsolicited SSO entry for `provider_id`; when EduConnect
    /// does not answer, POST the credentials to `login_url`.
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
        let account = flows::Account::new(identifiant, password);
        match self {
            EntFlowSpec::OpenEntNgEduConnect {
                provider_id,
                login_url,
            } => {
                flows::open_ent_ng_educonnect_login(transport, provider_id, login_url, &account)
                    .await?
            }
            EntFlowSpec::HubEduConnect { url } => {
                flows::hub_educonnect_login(transport, url, pronote_url, &account).await?
            }
            EntFlowSpec::Toutatice { portal } => {
                flows::toutatice_login(transport, portal, &account).await?
            }
            // Every other exchange opens one page; its own address is that page.
            other => {
                return other
                    .login_from(
                        transport,
                        other.page().expect("the other exchanges open a page"),
                        pronote_url,
                        identifiant,
                        password,
                    )
                    .await
            }
        }
        Ok(EntStep::Done)
    }

    async fn login_from(
        &self,
        transport: &dyn Transport,
        start_url: &Url,
        pronote_url: &Url,
        identifiant: &str,
        password: &str,
    ) -> Result<EntStep> {
        let account = flows::Account::new(identifiant, password);
        match self {
            EntFlowSpec::Cas { .. } => {
                flows::cas_login(transport, start_url.clone(), &account).await?
            }
            EntFlowSpec::EduConnect { .. } => {
                flows::educonnect_entry(transport, start_url.clone(), &account).await?
            }
            EntFlowSpec::OpenEntNg { .. } => {
                flows::open_ent_ng_login(transport, start_url.clone(), &account).await?
            }
            EntFlowSpec::Form {
                user_field,
                password_field,
                ..
            } => {
                flows::form_login(
                    transport,
                    start_url.clone(),
                    user_field,
                    password_field,
                    &account,
                )
                .await?
            }
            EntFlowSpec::Oze { .. } => {
                flows::oze_login(transport, start_url.clone(), &account).await?
            }
            EntFlowSpec::Oidc { .. } => {
                flows::oidc_login(transport, start_url.clone(), &account).await?
            }
            // These start from addresses of their own.
            other => {
                return other
                    .login(transport, pronote_url, identifiant, password)
                    .await
            }
        }
        Ok(EntStep::Done)
    }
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
    match route.headless_flow() {
        Some(spec) => {
            spec.login_from(transport, &start_url, pronote_url, identifiant, password)
                .await
        }
        None => Ok(browser_step(start_url, Some(pronote_url.clone()))),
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
    let route = route(route_id)
        .ok_or_else(|| Error::Unsupported(format!("unknown ENT route `{route_id}`")))?;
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

/// Runs the sign-in an instance chose: opens `espace_url` without following
/// redirects, reads the address it hands over to, and runs the catalogue
/// route that address belongs to. An instance that already has a session is
/// done; a target the catalogue does not know needs a browser.
pub async fn login_delegated(
    transport: &dyn Transport,
    espace_url: &Url,
    identifiant: &str,
    password: &str,
) -> Result<EntStep> {
    let response = transport
        .request(Request::get(espace_url.clone()).following_redirects(false))
        .await?;
    if response.status == 200 {
        let attributes = html::parse_start_attributes(&response.text()?)?;
        if attributes.ent_identifiant.is_some() {
            return Ok(EntStep::Done);
        }
        return Err(Error::Unsupported(
            "the instance does not hand its login over to an ENT; open it without delegation"
                .into(),
        ));
    }
    let Some(location) = response.header("Location") else {
        return Err(Error::Protocol(format!(
            "the espace page answers {} without a target",
            response.status
        )));
    };
    let target = response
        .final_url
        .join(location)
        .map_err(|e| Error::Protocol(format!("bad ENT redirect `{location}`: {e}")))?;
    login_at(transport, target, espace_url, identifiant, password).await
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
        None => Ok(browser_step(start_url, Some(pronote_url.clone()))),
    }
}

#[cfg(test)]
mod tests;
