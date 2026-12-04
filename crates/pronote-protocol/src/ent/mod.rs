//! ENT (Espace Numérique de Travail) logins.
//!
//! Most ENT logins submit the user's credentials to the provider, follow
//! redirects, and end with cookies for the PRONOTE instance. The session then
//! opens the espace page with those cookies and receives `e` and `f` in
//! `Start({...})`, which replace the identifiant and password.
//!
//! ```no_run
//! # use std::sync::Arc;
//! # use pronote_protocol::{Credentials, Session, SessionConfig, Space, ent};
//! # use pronote_protocol::transport::ReqwestTransport;
//! # async fn run() -> pronote_protocol::Result<()> {
//! let transport = Arc::new(ReqwestTransport::default_client()?);
//! let espace = "https://inst.example.fr/pronote/mobile.eleve.html".parse()?;
//! // 1. The ENT flow runs on the transport and leaves its cookies there.
//! ent::login("monbureaunumerique", &*transport, &espace, "identifiant", "mot de passe").await?;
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
//! # Ok(())
//! # }
//! ```
//!
//! Providers are described by the table in [`providers`]. [`login`] runs the
//! flow of a provider by id; [`login_delegated`] lets the instance say which
//! ENT it delegates to and picks the flow from that. Providers whose flow
//! needs a browser answer [`EntStep::Browser`].

pub mod flows;
pub mod forms;
mod providers;

use std::sync::OnceLock;

use async_trait::async_trait;
use url::Url;

use crate::error::{Error, Result};
use crate::html;
use crate::transport::{Request, Transport};

/// Human-readable provider.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EntProvider {
    /// Stable id, used in saved accounts.
    pub id: String,
    pub name: String,
    /// Start URL of the login page.
    pub url: String,
}

/// Outcome of an ENT login that needs a browser.
#[derive(Debug, Clone)]
pub enum BrowserFlow {
    /// Open `url` in the system browser; the login ends on `redirect_url`
    /// or any URL starting with `redirect_prefix`.
    OpenInBrowser {
        url: Url,
        redirect_url: Option<Url>,
        redirect_prefix: Option<String>,
    },
}

/// What an ENT flow needs from the host.
#[derive(Debug, Clone)]
pub enum EntStep {
    /// The flow finished on its own. Cookies are already in the transport.
    Done,
    /// The flow needs cookies from an interactive browser session.
    Browser(BrowserFlow),
}

#[async_trait]
pub trait EntFlow: Send + Sync {
    /// Runs the login for `identifiant` and `password`. `pronote_url` is the
    /// espace page the cookies must be valid for.
    async fn login(
        &self,
        transport: &dyn Transport,
        pronote_url: &Url,
        identifiant: &str,
        password: &str,
    ) -> Result<EntStep>;

    /// Runs the login from `start_url`, the page the instance redirected to,
    /// when the flow can start there. Flows that cannot start from such a
    /// redirect run like [`EntFlow::login`].
    async fn login_from(
        &self,
        transport: &dyn Transport,
        start_url: &Url,
        pronote_url: &Url,
        identifiant: &str,
        password: &str,
    ) -> Result<EntStep> {
        let _ = start_url;
        self.login(transport, pronote_url, identifiant, password)
            .await
    }
}

/// The family a flow belongs to, for display and for saved accounts.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum EntFlowKind {
    /// A CAS server with its own login form.
    Cas,
    /// A CAS server that sends the user to EduConnect.
    CasEduConnect,
    /// Open ENT NG (`/auth/login` taking `email` and `password`).
    OpenEntNg,
    /// Open ENT NG behind EduConnect.
    OpenEntNgEduConnect,
    /// A Shibboleth WAYF discovery page that selects EduConnect.
    Wayf,
    /// Index Éducation's EduConnect hub.
    HubEduConnect,
    /// Oze ENT (Kosmos).
    Oze,
    /// A plain login form.
    SimpleAuth,
    /// Toutatice.
    Toutatice,
    /// An OpenID Connect authorization endpoint with a login form.
    Oidc,
    /// No headless flow: the user signs in with a browser.
    Browser,
}

/// Which headless flow a provider uses, with the addresses it needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntFlowSpec {
    /// GET `url`, submit the CAS login form.
    Cas { url: String },
    /// GET `url`; when `redirect_form` is set, post the `SAMLRequest` form
    /// first; then sign in to EduConnect.
    CasEduConnect { url: String, redirect_form: bool },
    /// POST `email` and `password` to `url`.
    OpenEntNg { url: String },
    /// EduConnect's unsolicited SSO entry for `provider_id` (or the metadata
    /// of `domain` when empty), then `domain`'s Open ENT NG login if needed.
    OpenEntNgEduConnect { domain: String, provider_id: String },
    /// The WAYF page of `domain`, then EduConnect.
    Wayf { domain: String, redirect_form: bool },
    /// The hub EduConnect, with the instance as service.
    HubEduConnect,
    /// Oze ENT: GET `url`, sign in to Keycloak, open the PRONOTE entry.
    Oze { url: String },
    /// GET `url` and submit its login form, found by an attribute when given.
    SimpleAuth {
        url: String,
        form_attribute: Option<(String, String)>,
    },
    /// Toutatice.
    Toutatice,
    /// OpenID Connect: GET `url` and submit the login form.
    Oidc { url: String },
    /// No headless flow.
    Browser,
}

impl EntFlowSpec {
    /// The family of the flow.
    pub fn kind(&self) -> EntFlowKind {
        match self {
            EntFlowSpec::Cas { .. } => EntFlowKind::Cas,
            EntFlowSpec::CasEduConnect { .. } => EntFlowKind::CasEduConnect,
            EntFlowSpec::OpenEntNg { .. } => EntFlowKind::OpenEntNg,
            EntFlowSpec::OpenEntNgEduConnect { .. } => EntFlowKind::OpenEntNgEduConnect,
            EntFlowSpec::Wayf { .. } => EntFlowKind::Wayf,
            EntFlowSpec::HubEduConnect => EntFlowKind::HubEduConnect,
            EntFlowSpec::Oze { .. } => EntFlowKind::Oze,
            EntFlowSpec::SimpleAuth { .. } => EntFlowKind::SimpleAuth,
            EntFlowSpec::Toutatice => EntFlowKind::Toutatice,
            EntFlowSpec::Oidc { .. } => EntFlowKind::Oidc,
            EntFlowSpec::Browser => EntFlowKind::Browser,
        }
    }
}

type Entry = (EntProvider, EntFlowSpec);

static TABLE: OnceLock<Vec<Entry>> = OnceLock::new();

fn table() -> &'static [Entry] {
    TABLE.get_or_init(providers::table)
}

fn parse(url: &str) -> Result<Url> {
    Url::parse(url).map_err(|e| Error::Protocol(format!("bad ENT address `{url}`: {e}")))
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
        match self {
            EntFlowSpec::Cas { url } => {
                flows::cas_login(transport, parse(url)?, identifiant, password).await?
            }
            EntFlowSpec::CasEduConnect { url, redirect_form } => {
                flows::cas_educonnect_login(
                    transport,
                    parse(url)?,
                    *redirect_form,
                    identifiant,
                    password,
                )
                .await?
            }
            EntFlowSpec::OpenEntNg { url } => {
                flows::open_ent_ng_login(transport, parse(url)?, identifiant, password).await?
            }
            EntFlowSpec::OpenEntNgEduConnect {
                domain,
                provider_id,
            } => {
                let provider_id = if provider_id.is_empty() {
                    format!("{domain}/auth/saml/metadata/idp.xml")
                } else {
                    provider_id.clone()
                };
                flows::open_ent_ng_educonnect_login(
                    transport,
                    domain,
                    &provider_id,
                    identifiant,
                    password,
                )
                .await?
            }
            EntFlowSpec::Wayf {
                domain,
                redirect_form,
            } => {
                flows::wayf_login(transport, domain, *redirect_form, identifiant, password).await?
            }
            EntFlowSpec::HubEduConnect => {
                flows::hub_educonnect_login(transport, pronote_url, identifiant, password).await?
            }
            EntFlowSpec::Oze { url } => {
                flows::oze_login(transport, parse(url)?, identifiant, password).await?
            }
            EntFlowSpec::SimpleAuth {
                url,
                form_attribute,
            } => {
                let attribute = form_attribute
                    .as_ref()
                    .map(|(n, v)| (n.as_str(), v.as_str()));
                flows::simple_auth_login(transport, parse(url)?, attribute, identifiant, password)
                    .await?
            }
            EntFlowSpec::Toutatice => {
                flows::toutatice_login(transport, identifiant, password).await?
            }
            EntFlowSpec::Oidc { url } => {
                flows::oidc_login(transport, parse(url)?, identifiant, password).await?
            }
            EntFlowSpec::Browser => {
                return Err(Error::Unsupported(
                    "this ENT has no headless login; let the user sign in with a browser".into(),
                ))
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
        match self {
            EntFlowSpec::Cas { .. } => {
                flows::cas_login(transport, start_url.clone(), identifiant, password).await?
            }
            EntFlowSpec::CasEduConnect { redirect_form, .. } => {
                flows::cas_educonnect_login(
                    transport,
                    start_url.clone(),
                    *redirect_form,
                    identifiant,
                    password,
                )
                .await?
            }
            EntFlowSpec::Oidc { .. } => {
                flows::oidc_login(transport, start_url.clone(), identifiant, password).await?
            }
            // Every other flow starts from its own addresses.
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

/// Looks a provider up by id.
pub fn provider_by_id(id: &str) -> Option<&'static EntProvider> {
    table()
        .iter()
        .find(|(provider, _)| provider.id == id)
        .map(|(provider, _)| provider)
}

static PROVIDERS: OnceLock<Vec<EntProvider>> = OnceLock::new();

/// Every known provider, sorted by name.
pub fn providers() -> &'static [EntProvider] {
    PROVIDERS.get_or_init(|| {
        table()
            .iter()
            .map(|(provider, _)| provider.clone())
            .collect()
    })
}

/// The flow of a provider, to run it or to inspect its family.
pub fn flow(provider_id: &str) -> Option<&'static EntFlowSpec> {
    table()
        .iter()
        .find(|(provider, _)| provider.id == provider_id)
        .map(|(_, flow)| flow)
}

/// The family of the flow of a provider.
pub fn flow_kind(provider_id: &str) -> Option<EntFlowKind> {
    flow(provider_id).map(EntFlowSpec::kind)
}

/// The provider an instance delegates to, recognised by the start URL the
/// instance redirects to: the provider whose URL is the longest prefix of
/// `start_url`, or whose query selects EduConnect when two share a path.
pub fn detect(start_url: &Url) -> Option<&'static EntProvider> {
    table()
        .iter()
        .filter(|(provider, _)| {
            parse(&provider.url).map_or(false, |url| {
                url.origin() == start_url.origin()
                    && start_url.path().starts_with(url.path())
                    && url
                        .query_pairs()
                        // A parameter the provider leaves empty (the service)
                        // may hold anything in the redirect.
                        .filter(|(_, value)| !value.is_empty())
                        .all(|(key, value)| {
                            start_url.query_pairs().any(|(k, v)| k == key && v == value)
                        })
            })
        })
        // The most specific address wins when two providers share a server.
        .max_by_key(|(provider, _)| provider.url.len())
        .map(|(provider, _)| provider)
}

/// Runs the flow of a provider. On [`EntStep::Done`] the transport holds the
/// cookies; open the session on it and log in with
/// `Credentials::Password { pour_ent: true }`.
pub async fn login(
    provider_id: &str,
    transport: &dyn Transport,
    pronote_url: &Url,
    identifiant: &str,
    password: &str,
) -> Result<EntStep> {
    let flow = flow(provider_id)
        .ok_or_else(|| Error::Unsupported(format!("unknown ENT provider `{provider_id}`")))?;
    if flow.kind() == EntFlowKind::Browser {
        let provider = provider_by_id(provider_id).expect("a provider exists for every flow");
        return Ok(browser_step(
            parse(&provider.url)?,
            Some(pronote_url.clone()),
        ));
    }
    flow.login(transport, pronote_url, identifiant, password)
        .await
}

/// Runs a flow that the instance chose: opens `espace_url` without following
/// redirects, takes the ENT the instance hands over to, and runs that
/// provider's flow, or the OpenID Connect flow when the target looks like an
/// authorization endpoint. A target the client does not know gives
/// [`EntStep::Browser`].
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

/// Runs the flow that matches `start_url`.
pub async fn login_at(
    transport: &dyn Transport,
    start_url: Url,
    pronote_url: &Url,
    identifiant: &str,
    password: &str,
) -> Result<EntStep> {
    match detect(&start_url)
        .map(|provider| flow(&provider.id))
        .flatten()
    {
        Some(flow) => {
            flow.login_from(transport, &start_url, pronote_url, identifiant, password)
                .await
        }
        None if flows::looks_like_oidc(&start_url) => {
            flows::oidc_login(transport, start_url, identifiant, password).await?;
            Ok(EntStep::Done)
        }
        None => Ok(browser_step(start_url, Some(pronote_url.clone()))),
    }
}

#[cfg(test)]
mod tests;
