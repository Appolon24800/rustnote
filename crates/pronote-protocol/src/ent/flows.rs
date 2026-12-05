//! The headless ENT exchanges.
//!
//! Each exchange is a short chain of HTTP steps: fetch a login page, submit
//! its form, follow the redirects the transport performs, and post the
//! auto-submit form (SAML response) the identity provider answers with. The
//! cookies the chain sets stay in the transport; the PRONOTE session opened
//! afterwards on the same transport sends them.
//!
//! The pages are identified by their forms: a CAS server by its
//! `cas__login-form`, EduConnect by its `j_username`/`j_password` fields, an
//! identity provider's answer by a `SAMLResponse` field.

use serde_json::Value;
use url::Url;

use crate::error::{Error, Result};
use crate::transport::{Method, Request, Response, Transport};

use super::forms::{self, HtmlForm};

const FORM_CONTENT_TYPE: &str = "application/x-www-form-urlencoded";
const EDUCONNECT_ORIGIN: &str = "https://educonnect.education.gouv.fr/idp";
/// The input names an OpenID Connect login page gives its identity field.
const USER_FIELDS: [&str; 5] = ["username", "j_username", "email", "login", "user"];

/// The account a flow signs in with.
#[derive(Clone, Copy)]
pub(crate) struct Account<'a> {
    pub(crate) identifiant: &'a str,
    pub(crate) password: &'a str,
}

impl<'a> Account<'a> {
    pub(crate) fn new(identifiant: &'a str, password: &'a str) -> Self {
        Self {
            identifiant,
            password,
        }
    }
}

/// One page of a flow, after the redirects the transport followed.
#[derive(Debug, Clone)]
pub(crate) struct Page {
    url: Url,
    html: String,
}

impl Page {
    fn forms(&self) -> Vec<HtmlForm> {
        forms::forms(&self.url, &self.html)
    }
}

/// Reads a page out of an answer. Anything but `200` is an error whose body
/// starts with the beginning of the page the server sent.
fn page_from(response: Response) -> Result<Page> {
    if response.status != 200 {
        return Err(Error::Http {
            status: response.status,
            body: response
                .text()
                .map(|t| t.chars().take(200).collect())
                .unwrap_or_default(),
        });
    }
    let html = response.text()?;
    Ok(Page {
        url: response.final_url,
        html,
    })
}

async fn get(transport: &dyn Transport, url: Url) -> Result<Page> {
    page_from(transport.request(Request::get(url)).await?)
}

async fn post(transport: &dyn Transport, url: Url, body: Vec<u8>) -> Result<Page> {
    let request = Request::post(url, body).with_header("Content-Type", FORM_CONTENT_TYPE);
    page_from(transport.request(request).await?)
}

/// Submits `form` with `fields` replacing or adding values.
async fn submit(
    transport: &dyn Transport,
    form: &HtmlForm,
    fields: &[(&str, &str)],
) -> Result<Page> {
    let body = form.body(fields);
    if form.method == Method::Get {
        let query = String::from_utf8_lossy(&body).into_owned();
        let mut url = form.action.clone();
        url.set_query(Some(&query));
        return get(transport, url).await;
    }
    post(transport, form.action.clone(), body).await
}

async fn get_json(transport: &dyn Transport, url: Url) -> Result<Value> {
    let response = transport.request(Request::get(url)).await?;
    if response.status != 200 {
        return Err(Error::Http {
            status: response.status,
            body: response
                .text()
                .map(|t| t.chars().take(200).collect())
                .unwrap_or_default(),
        });
    }
    response.json()
}

/// Posts the auto-submit form that carries a `SAMLRequest`, when the page has
/// one; returns the page reached, or the page itself.
///
/// The entry point of an EduConnect exchange either answers with such a form
/// (the SAML POST binding) or redirects to the identity provider itself (the
/// Redirect binding). Reading the page is more reliable than knowing the
/// binding beforehand, so every exchange calls this on its first page.
async fn follow_saml_request(transport: &dyn Transport, page: Page) -> Result<Page> {
    match forms::by_input(&page.forms(), "SAMLRequest") {
        Some(form) => submit(transport, form, &[]).await,
        None => Ok(page),
    }
}

// ---------------------------------------------------------------------------
// CAS
// ---------------------------------------------------------------------------

/// The CAS login form of a page: the one of class `cas__login-form`, or any
/// form with `username` and `password` inputs.
fn cas_form(page_forms: &[HtmlForm]) -> Option<&HtmlForm> {
    forms::by_class(page_forms, "cas__login-form", Some("username"))
        .or_else(|| forms::by_inputs(page_forms, &["username", "password"]))
}

/// A CAS server with its own login form. A CAS that shows the form again
/// after the submission refused the credentials.
pub(crate) async fn cas_login(
    transport: &dyn Transport,
    start_url: Url,
    account: &Account<'_>,
) -> Result<()> {
    let page = get(transport, start_url).await?;
    let page_forms = page.forms();
    let form = cas_form(&page_forms)
        .ok_or_else(|| Error::Protocol("the CAS page has no login form".into()))?;
    let answer = submit(
        transport,
        form,
        &[
            ("username", account.identifiant),
            ("password", account.password),
        ],
    )
    .await?;
    if cas_form(&answer.forms()).is_some() {
        return Err(Error::AuthFailed(
            "the CAS refused the identifiant or the password".into(),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// EduConnect
// ---------------------------------------------------------------------------

/// The form EduConnect asks the credentials with.
fn credential_form(page_forms: &[HtmlForm]) -> Option<&HtmlForm> {
    forms::by_inputs(page_forms, &["j_username", "j_password"])
        .or_else(|| forms::by_inputs(page_forms, &["username", "password"]))
}

/// The fields of the form plus the submit control `_eventId_proceed`, which
/// is a button in EduConnect's pages and travels with an empty value.
fn with_proceed<'a, 'b>(
    form: &HtmlForm,
    mut fields: Vec<(&'a str, &'b str)>,
) -> Vec<(&'a str, &'b str)> {
    if !form.has_input("_eventId_proceed") {
        fields.push(("_eventId_proceed", ""));
    }
    fields
}

/// Posts the auto-submit form (`SAMLResponse`) of a page. Returns the page
/// the identity provider's answer leads to.
async fn post_saml_response(transport: &dyn Transport, page: &Page) -> Result<Page> {
    let page_forms = page.forms();
    let form = forms::by_input(&page_forms, "SAMLResponse")
        .ok_or_else(|| Error::AuthFailed("the identity provider sent no SAML answer".into()))?;
    submit(transport, form, &[]).await
}

/// Signs in to EduConnect from the page its conversation starts on, and
/// posts the SAML answer to the service. Returns the page that answer leads
/// to.
pub(crate) async fn educonnect_login(
    transport: &dyn Transport,
    page: Page,
    account: &Account<'_>,
) -> Result<Page> {
    let page_forms = page.forms();
    let form = credential_form(&page_forms)
        .ok_or_else(|| Error::Protocol("the EduConnect page has no login form".into()))?;
    let user_field = if form.has_input("j_username") {
        "j_username"
    } else {
        "username"
    };
    let password_field = if form.has_input("j_password") {
        "j_password"
    } else {
        "password"
    };
    let fields: Vec<(&str, &str)> = vec![
        (user_field, account.identifiant),
        (password_field, account.password),
    ];
    let answer = submit(transport, form, &with_proceed(form, fields)).await?;
    if credential_form(&answer.forms()).is_some() {
        return Err(Error::AuthFailed(
            "EduConnect refused the identifiant or the password".into(),
        ));
    }
    post_saml_response(transport, &answer).await
}

/// A CAS, SAML or WAYF entry page that leads to EduConnect.
pub(crate) async fn educonnect_entry(
    transport: &dyn Transport,
    start_url: Url,
    account: &Account<'_>,
) -> Result<()> {
    let page = get(transport, start_url).await?;
    let page = follow_saml_request(transport, page).await?;
    educonnect_login(transport, page, account).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Open ENT NG
// ---------------------------------------------------------------------------

/// Open ENT NG: a POST of `email` and `password` to the login endpoint.
pub(crate) async fn open_ent_ng_login(
    transport: &dyn Transport,
    login_url: Url,
    account: &Account<'_>,
) -> Result<()> {
    let body = forms::form_body(&[
        ("email".into(), account.identifiant.into()),
        ("password".into(), account.password.into()),
    ]);
    let answer = post(transport, login_url, body).await?;
    if answer.url.path().contains("login") {
        return Err(Error::AuthFailed(
            "the ENT refused the identifiant or the password".into(),
        ));
    }
    Ok(())
}

/// EduConnect through its unsolicited SSO entry point. `None` when EduConnect
/// does not know the provider: it answers with an error page or its login
/// form instead of the SAML answer.
async fn educonnect_sso(
    transport: &dyn Transport,
    provider_id: &str,
    account: &Account<'_>,
) -> Result<Option<Url>> {
    let mut url = Url::parse(&format!(
        "{EDUCONNECT_ORIGIN}/profile/SAML2/Unsolicited/SSO"
    ))
    .expect("constant URL is valid");
    url.query_pairs_mut().append_pair("providerId", provider_id);
    let page = get(transport, url).await?;
    let answer = match educonnect_login(transport, page, account).await {
        Ok(answer) => answer,
        // A refused password ends on the ENT's own login, which refuses it
        // in turn; the error reported there is the right one.
        Err(Error::AuthFailed(_) | Error::Protocol(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(Some(answer.url))
}

/// Open ENT NG with EduConnect: EduConnect first; when the ENT does not
/// accept that, the Open ENT NG login of the domain.
pub(crate) async fn open_ent_ng_educonnect_login(
    transport: &dyn Transport,
    provider_id: &str,
    login_url: &Url,
    account: &Account<'_>,
) -> Result<()> {
    match educonnect_sso(transport, provider_id, account).await? {
        Some(url) if !url.path().contains("login") => Ok(()),
        _ => open_ent_ng_login(transport, login_url.clone(), account).await,
    }
}

/// Index Éducation's hub EduConnect: the instance delegates to a hub that
/// trusts a fixed list of instance URLs, so `login_url` gets the instance as
/// its service.
pub(crate) async fn hub_educonnect_login(
    transport: &dyn Transport,
    login_url: &Url,
    pronote_url: &Url,
    account: &Account<'_>,
) -> Result<()> {
    let mut url = login_url.clone();
    url.query_pairs_mut()
        .append_pair("service", pronote_url.as_str());
    let page = get(transport, url).await?;
    let page = follow_saml_request(transport, page).await?;
    // The hub reports its refusals in a page with HTTP success.
    if page.html.contains("url de service est vide") {
        return Err(Error::Unsupported(
            "the hub EduConnect needs the instance URL".into(),
        ));
    }
    if page.html.contains("est pas une url de confiance") {
        return Err(Error::Unsupported(
            "the hub EduConnect does not trust this instance".into(),
        ));
    }
    educonnect_login(transport, page, account).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Plain forms
// ---------------------------------------------------------------------------

/// True when one of the forms has both credential inputs.
fn has_credentials(page_forms: &[HtmlForm], user_field: &str, password_field: &str) -> bool {
    page_forms
        .iter()
        .any(|form| form.has_input(user_field) && form.has_input(password_field))
}

/// An ENT with a plain login form: every valued input of the form goes back,
/// with the two credential inputs filled in.
pub(crate) async fn form_login(
    transport: &dyn Transport,
    start_url: Url,
    user_field: &str,
    password_field: &str,
    account: &Account<'_>,
) -> Result<()> {
    let page = get(transport, start_url).await?;
    let page_forms = page.forms();
    let form = page_forms
        .iter()
        .find(|form| form.has_input(user_field) && form.has_input(password_field))
        .ok_or_else(|| Error::Protocol("the ENT page has no login form".into()))?;
    let answer = submit(
        transport,
        form,
        &[
            (user_field, account.identifiant),
            (password_field, account.password),
        ],
    )
    .await?;
    if has_credentials(&answer.forms(), user_field, password_field) {
        return Err(Error::AuthFailed(
            "the ENT refused the identifiant or the password".into(),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Toutatice
// ---------------------------------------------------------------------------

/// Value of the cookie `name` in a `Cookie` header value.
fn cookie_value(header: Option<&str>, name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    header?
        .split("; ")
        .find_map(|pair| pair.strip_prefix(&prefix))
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// Toutatice (Rennes): a WAYF selection, EduConnect, then a call to the
/// portal's identity provider that binds the EduConnect session to it.
/// `portal` is the page that holds the WAYF form; the identity provider
/// answers on the same origin.
pub(crate) async fn toutatice_login(
    transport: &dyn Transport,
    portal: &Url,
    account: &Account<'_>,
) -> Result<()> {
    let page = get(transport, portal.clone()).await?;
    let page_forms = page.forms();
    let wayf_form = forms::by_inputs(&page_forms, &["entityID", "return", "_saml_idp"])
        .ok_or_else(|| Error::Protocol("the Toutatice portal has no wayf form".into()))?;
    // The live form names the WAYF route; the page is the source of truth.
    let wayf = submit(transport, wayf_form, &[]).await?;
    let answer = educonnect_login(transport, wayf, account).await?;
    // The EduConnect answer lands on the portal with a conversation id.
    let conversation = answer
        .url
        .query_pairs()
        .find(|(key, _)| key == "execution")
        .map(|(_, value)| value.into_owned())
        .ok_or_else(|| Error::Protocol("Toutatice sent no conversation id".into()))?;
    let mut remote_user = portal.clone();
    remote_user
        .path_segments_mut()
        .map_err(|_| Error::Protocol("the Toutatice portal address cannot be an origin".into()))?
        .clear()
        .push("idp")
        .push("Authn")
        .push("RemoteUser");
    remote_user.set_query(None);
    remote_user.set_fragment(None);
    // The session of Toutatice's identity provider travels as a parameter.
    let session_id = cookie_value(
        transport.cookie_header(&remote_user).as_deref(),
        "IDP_JSESSIONID",
    );
    let with_session = |url: &mut Url, session_id: &Option<String>| {
        if let Some(session_id) = session_id {
            url.query_pairs_mut().append_pair("sessionid", session_id);
        }
    };
    let mut url = remote_user.clone();
    url.query_pairs_mut()
        .append_pair("conversation", &conversation)
        .append_pair("redirectToLoaderRemoteUser", "0");
    with_session(&mut url, &session_id);
    let xml = get(transport, url).await?;
    if xml.html.contains("<erreurFonctionnelle>") || xml.html.contains("<erreurTechnique>") {
        return Err(Error::AuthFailed(
            "Toutatice refused the identifiant or the password".into(),
        ));
    }
    let field = |name: &str| -> Result<String> {
        xml.html
            .split_once(&format!("<{name}>"))
            .and_then(|(_, rest)| rest.split_once(&format!("</{name}>")))
            .map(|(value, _)| value.to_owned())
            .ok_or_else(|| Error::Protocol(format!("Toutatice sent no `{name}`")))
    };
    let (conversation, uid) = (field("conversation")?, field("uidInSession")?);
    let mut url = remote_user;
    url.query_pairs_mut()
        .append_pair("conversation", &conversation)
        .append_pair("uidInSession", &uid);
    with_session(&mut url, &session_id);
    get(transport, url).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Keycloak and OpenID Connect
// ---------------------------------------------------------------------------

/// The Keycloak login form of a page, by its id.
fn keycloak_form(page_forms: &[HtmlForm]) -> Option<&HtmlForm> {
    forms::by_id(page_forms, "kc-form-login")
}

/// Oze ENT (Kosmos): a Keycloak login, then the account's PRONOTE entry.
pub(crate) async fn oze_login(
    transport: &dyn Transport,
    start_url: Url,
    account: &Account<'_>,
) -> Result<()> {
    let host = start_url.host_str().unwrap_or_default().to_owned();
    let base = start_url.clone();
    let page = get(transport, start_url).await?;
    let page_forms = page.forms();
    let login = keycloak_form(&page_forms)
        .ok_or_else(|| Error::Protocol("the Oze page has no login form".into()))?;
    // The realm wants the identifiant qualified with the domain.
    let login_name = if account.identifiant.contains(&host) {
        account.identifiant.to_owned()
    } else {
        format!("{}@{host}", account.identifiant)
    };
    let answer = submit(
        transport,
        login,
        &[
            ("username", login_name.as_str()),
            ("password", account.password),
        ],
    )
    .await?;
    if answer.html.contains("auth_form") {
        return Err(Error::AuthFailed(
            "the ENT refused the identifiant or the password".into(),
        ));
    }
    // The API answers on the host with the `api-` prefix.
    let api_url = |path: &str| -> Url {
        let mut url = base.clone();
        let _ = url.set_host(Some(&format!("api-{host}")));
        url.set_path(path);
        url.set_query(None);
        url.set_fragment(None);
        url
    };
    let text = |value: &Value, path: &str| {
        value
            .pointer(path)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let me = get_json(transport, api_url("/v1/users/me")).await?;
    let profile = text(&me, "/currentProfil/codeProfil");
    if profile.is_empty() {
        return Err(Error::Protocol(
            "the Oze account has no current profile".into(),
        ));
    }
    let uai = text(&me, "/currentProfil/uai");
    let mut apps_url = api_url("/v1/ozapps");
    apps_url
        .query_pairs_mut()
        .append_pair("ctx_profil", &profile)
        .append_pair("ctx_etab", &uai);
    let apps = get_json(transport, apps_url).await?;
    let pronote_app = apps.as_array().and_then(|apps| {
        apps.iter()
            .find(|app| app.get("code").and_then(Value::as_str) == Some("pronote"))
    });
    let entry = match pronote_app {
        Some(app) => app
            .get("externalRoute")
            .and_then(Value::as_str)
            .and_then(|route| base.join(route).ok())
            .ok_or_else(|| Error::Protocol("the Oze PRONOTE entry has no route".into()))?,
        None => {
            let mut config_url = api_url("/v1/config/Pronote");
            config_url
                .query_pairs_mut()
                .append_pair("ctx_profil", &profile)
                .append_pair("ctx_etab", &uai);
            let config = get_json(transport, config_url).await?;
            let autorisation = text(&config, "/autorisationId");
            let projet = text(&config, "/projet");
            if autorisation.is_empty() || projet.is_empty() {
                return Err(Error::Unsupported(
                    "the Oze account has no PRONOTE access".into(),
                ));
            }
            let entry = format!("cas/proxySSO/{autorisation}");
            let mut url = base
                .join(&entry)
                .map_err(|e| Error::Protocol(format!("bad Oze entry: {e}")))?;
            url.query_pairs_mut()
                .append_pair("uai", &uai)
                .append_pair("projet", &projet)
                .append_pair("fonction", "ELV");
            url
        }
    };
    get(transport, entry).await?;
    Ok(())
}

/// The login form of an OpenID Connect page: Keycloak's `kc-form-login`, or
/// the first form with an identity field and a password field.
fn oidc_login_form(page_forms: &[HtmlForm]) -> Option<&HtmlForm> {
    keycloak_form(page_forms).or_else(|| {
        USER_FIELDS
            .iter()
            .find_map(|field| forms::by_inputs(page_forms, &[field, "password"]))
    })
}

/// OpenID Connect: an authorization endpoint that shows a login form
/// (Keycloak's `kc-form-login`, or a form with an identity field and a
/// password field). The redirects after the submission lead back to the
/// instance.
pub(crate) async fn oidc_login(
    transport: &dyn Transport,
    start_url: Url,
    account: &Account<'_>,
) -> Result<()> {
    let page = get(transport, start_url).await?;
    let page_forms = page.forms();
    let form = oidc_login_form(&page_forms)
        .ok_or_else(|| Error::Protocol("the identity provider page has no login form".into()))?;
    let user_field = USER_FIELDS
        .into_iter()
        .find(|field| form.has_input(field))
        .unwrap_or("username");
    let answer = submit(
        transport,
        form,
        &[
            (user_field, account.identifiant),
            ("password", account.password),
        ],
    )
    .await?;
    let refused = answer.url.query_pairs().any(|(key, _)| key == "error")
        || oidc_login_form(&answer.forms()).is_some();
    if refused {
        return Err(Error::AuthFailed(
            "the identity provider refused the identifiant or the password".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cookie_is_read_by_name() {
        let header = Some("JSESSIONID=a; IDP_JSESSIONID=tout-1; other=x");
        assert_eq!(
            cookie_value(header, "IDP_JSESSIONID").as_deref(),
            Some("tout-1")
        );
        assert_eq!(cookie_value(header, "JSESSIONID").as_deref(), Some("a"));
        assert_eq!(cookie_value(header, "IDP"), None);
        assert_eq!(cookie_value(header, "missing"), None);
        assert_eq!(cookie_value(None, "IDP_JSESSIONID"), None);
        assert_eq!(
            cookie_value(Some("IDP_JSESSIONID="), "IDP_JSESSIONID"),
            None
        );
    }
}
