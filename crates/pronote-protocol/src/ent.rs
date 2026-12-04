//! ENT (Espace Numérique de Travail) logins.
//!
//! Most ENT logins submit the user's credentials to the provider, follow
//! redirects, and end with cookies for the PRONOTE instance. The session then
//! opens the espace page with those cookies and receives `e` and `f` in
//! `Start({...})`, which replace the identifiant and password.
//!
//! Providers are described by data in `providers.rs`, generated from a table
//! that lists every ENT this client knows. Flows are the small set of
//! implementations below.

use async_trait::async_trait;
use url::Url;

use crate::error::Result;
use crate::transport::Transport;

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
}

/// Looks a provider up by id.
pub fn provider_by_id(_id: &str) -> Option<&'static EntProvider> {
    todo!("provider table")
}

/// Every known provider, sorted by name.
pub fn providers() -> &'static [EntProvider] {
    todo!("provider table")
}
