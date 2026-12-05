//! The headless ENT flows.
//!
//! Each flow is a short chain of HTTP steps: fetch a login page, submit its
//! form, follow the redirects the transport performs, and post the auto-submit
//! form (SAML response) the identity provider answers with. The cookies the
//! chain sets stay in the transport; the PRONOTE session opened afterwards on
//! the same transport sends them.
//!
//! The pages are identified by their forms: a CAS server by its
//! `cas__login-form`, EduConnect by its `j_username`/`j_password` fields, an
//! identity provider's answer by a `SAMLResponse` field.

use serde_json::Value;
use url::Url;

use crate::error::{Error, Result};
use crate::transport::{Method, Request, Transport};

use super::forms::{self, HtmlForm};

const FORM_CONTENT_TYPE: &str = "application/x-www-form-urlencoded";
const EDUCONNECT_ORIGIN: &str = "https://educonnect.education.gouv.fr/idp";

/// One page of a flow, after the redirects the transport followed.
pub struct Page {
    url: Url,
    html: String,
}

impl Page {
    fn forms(&self) -> Vec<HtmlForm> {
        forms::forms(&self.url, &self.html)
    }
}

/// True when a page is a login page holding a form with `fields`.
fn has_login_form(page: &Page, fields: &[&str]) -> bool {
    forms::by_inputs(&page.forms(), fields).is_some()
}

async fn get(transport: &dyn Transport, url: Url) -> Result<Page> {
    let response = transport.request(Request::get(url.clone())).await?;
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

async fn post(transport: &dyn Transport, url: Url, body: Vec<u8>) -> Result<Page> {
    let request = Request::post(url.clone(), body).with_header("Content-Type", FORM_CONTENT_TYPE);
    let response = transport.request(request).await?;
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

/// CAS: the login form of the `cas__login-form` class, or any form with
/// `username` and `password` fields. A CAS that shows the form again after
/// the submission refused the credentials.
pub async fn cas_login(
    transport: &dyn Transport,
    start_url: Url,
    identifiant: &str,
    password: &str,
) -> Result<()> {
    let page = get(transport, start_url).await?;
    let page_forms = page.forms();
    let form = forms::by_class(&page_forms, "cas__login-form", Some("username"))
        .or_else(|| forms::by_inputs(&page_forms, &["username", "password"]))
        .ok_or_else(|| Error::Protocol("the CAS page has no login form".into()))?;
    let answer = submit(
        transport,
        form,
        &[("username", identifiant), ("password", password)],
    )
    .await?;
    let answer_forms = answer.forms();
    if forms::by_class(&answer_forms, "cas__login-form", Some("username")).is_some()
        || forms::by_inputs(&answer_forms, &["username", "password"]).is_some()
    {
        return Err(Error::AuthFailed(
            "the CAS refused the identifiant or the password".into(),
        ));
    }
    Ok(())
}

/// EduConnect: posts the credentials to the EduConnect login form of `page`,
/// then posts the SAML answer the service waits for. Returns the page that
/// answer leads to.
pub async fn educonnect_login(
    transport: &dyn Transport,
    page: &Page,
    identifiant: &str,
    password: &str,
) -> Result<Page> {
    let page_forms = page.forms();
    let form = forms::by_inputs(&page_forms, &["j_username", "j_password"])
        .or_else(|| forms::by_inputs(&page_forms, &["username", "password"]))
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
    let mut fields: Vec<(&str, &str)> = vec![(user_field, identifiant), (password_field, password)];
    if !form.has_input("_eventId_proceed") {
        fields.push(("_eventId_proceed", ""));
    }
    let answer = submit(transport, form, &fields).await?;
    if has_login_form(&answer, &[user_field, password_field]) {
        return Err(Error::AuthFailed(
            "EduConnect refused the identifiant or the password".into(),
        ));
    }
    post_saml_response(transport, &answer).await
}

/// Posts the auto-submit form (`SAMLResponse`) of a page, when there is one.
/// Returns the page the identity provider's answer leads to.
pub async fn post_saml_response(transport: &dyn Transport, page: &Page) -> Result<Page> {
    let page_forms = page.forms();
    let form = forms::by_input(&page_forms, "SAMLResponse")
        .ok_or_else(|| Error::AuthFailed("the identity provider sent no SAML answer".into()))?;
    submit(transport, form, &[]).await
}

/// Posts the auto-submit form that carries a `SAMLRequest`, when the page has
/// one; returns the page reached, or the page itself.
///
/// The entry point of an EduConnect flow either answers with such a form
/// (the SAML POST binding) or redirects to the identity provider itself
/// (the Redirect binding). Reading the page is more reliable than knowing
/// the binding beforehand, so every flow calls this on its first page.
async fn follow_saml_request(transport: &dyn Transport, page: Page) -> Result<Page> {
    match forms::by_input(&page.forms(), "SAMLRequest") {
        Some(form) => submit(transport, form, &[]).await,
        None => Ok(page),
    }
}

/// CAS or SAML entry with EduConnect: the entry page sends a `SAMLRequest`
/// to EduConnect, or redirects to it directly.
pub async fn cas_educonnect_login(
    transport: &dyn Transport,
    start_url: Url,
    identifiant: &str,
    password: &str,
) -> Result<()> {
    let page = get(transport, start_url).await?;
    let page = follow_saml_request(transport, page).await?;
    educonnect_login(transport, &page, identifiant, password).await?;
    Ok(())
}

/// Open ENT NG: a POST of `email` and `password` to the login endpoint.
pub async fn open_ent_ng_login(
    transport: &dyn Transport,
    login_url: Url,
    identifiant: &str,
    password: &str,
) -> Result<()> {
    let body = forms::form_body(&[
        ("email".into(), identifiant.into()),
        ("password".into(), password.into()),
    ]);
    let answer = post(transport, login_url, body).await?;
    if answer.url.path().contains("login") {
        return Err(Error::AuthFailed(
            "the ENT refused the identifiant or the password".into(),
        ));
    }
    Ok(())
}

/// EduConnect through its unsolicited SSO entry point, for an ENT that
/// delegates to EduConnect with a `providerId`.
pub async fn educonnect_sso(
    transport: &dyn Transport,
    provider_id: &str,
    identifiant: &str,
    password: &str,
) -> Result<Option<Url>> {
    let mut url = Url::parse(&format!(
        "{EDUCONNECT_ORIGIN}/profile/SAML2/Unsolicited/SSO"
    ))
    .expect("constant URL is valid");
    url.query_pairs_mut().append_pair("providerId", provider_id);
    let page = get(transport, url).await?;
    // EduConnect answers with its login form, or with an error page when it
    // does not know the provider: only the first case can go on.
    let answer = match educonnect_login(transport, &page, identifiant, password).await {
        Ok(answer) => answer,
        Err(Error::AuthFailed(_)) | Err(Error::Protocol(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(Some(answer.url))
}

/// Open ENT NG with EduConnect: EduConnect first; when the ENT does not
/// accept that, the Open ENT NG login of the domain.
pub async fn open_ent_ng_educonnect_login(
    transport: &dyn Transport,
    domain: &str,
    provider_id: &str,
    identifiant: &str,
    password: &str,
) -> Result<()> {
    let login_url = Url::parse(&format!("{domain}/auth/login"))
        .map_err(|_| Error::Protocol(format!("bad ENT domain `{domain}`")))?;
    let sso = educonnect_sso(transport, provider_id, identifiant, password).await?;
    match sso {
        Some(url) if !url.path().contains("login") => Ok(()),
        _ => open_ent_ng_login(transport, login_url, identifiant, password).await,
    }
}

/// WAYF: a discovery page selects EduConnect through a `SAMLRequest`, then
/// EduConnect signs in.
pub async fn wayf_login(
    transport: &dyn Transport,
    domain: &str,
    identifiant: &str,
    password: &str,
) -> Result<()> {
    let wayf_url = Url::parse(&format!("{domain}/discovery/WAYF"))
        .map_err(|_| Error::Protocol(format!("bad ENT domain `{domain}`")))?;
    let mut wayf_url = wayf_url;
    wayf_url
        .query_pairs_mut()
        .append_pair("entityID", &format!("{domain}/shibboleth"))
        .append_pair("returnX", &format!("{domain}/Shibboleth.sso/Login"))
        .append_pair("returnIDParam", "entityID")
        .append_pair("action", "selection")
        .append_pair("origin", EDUCONNECT_ORIGIN);
    let page = get(transport, wayf_url).await?;
    let page = follow_saml_request(transport, page).await?;
    educonnect_login(transport, &page, identifiant, password).await?;
    Ok(())
}

/// Index Éducation's Hub EduConnect: the instance delegates to a hub that
/// trusts a fixed list of instance URLs.
pub async fn hub_educonnect_login(
    transport: &dyn Transport,
    pronote_url: &Url,
    identifiant: &str,
    password: &str,
) -> Result<()> {
    let mut url = Url::parse("https://hubeduconnect.index-education.net/EduConnect/cas/login")
        .expect("constant URL is valid");
    url.query_pairs_mut()
        .append_pair("service", pronote_url.as_str());
    let page = get(transport, url).await?;
    let page = follow_saml_request(transport, page).await?;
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
    educonnect_login(transport, &page, identifiant, password).await?;
    Ok(())
}

/// Oze ENT (Kosmos): a Keycloak login, then the account's PRONOTE entry.
pub async fn oze_login(
    transport: &dyn Transport,
    start_url: Url,
    identifiant: &str,
    password: &str,
) -> Result<()> {
    let host = start_url.host_str().unwrap_or_default().to_owned();
    let base = start_url.clone();
    let page = get(transport, start_url).await?;
    let page_forms = page.forms();
    let login = forms::by_id(&page_forms, "kc-form-login")
        .ok_or_else(|| Error::Protocol("the Oze page has no login form".into()))?;
    // The realm wants the identifiant qualified with the domain.
    let login_name = if identifiant.contains(&host) {
        identifiant.to_owned()
    } else {
        format!("{identifiant}@{host}")
    };
    let answer = submit(
        transport,
        login,
        &[("username", &login_name), ("password", password)],
    )
    .await?;
    if answer.html.contains("auth_form") {
        return Err(Error::AuthFailed(
            "the ENT refused the identifiant or the password".into(),
        ));
    }
    let api_host = format!("api-{host}");
    let api_url = |path: &str| -> Result<Url> {
        let mut url = base.clone();
        let _ = url.set_host(Some(&api_host));
        url.set_path(path);
        url.set_query(None);
        url.set_fragment(None);
        Ok(url)
    };
    let me = get_json(transport, api_url("/v1/users/me")?).await?;
    let profile = me
        .pointer("/currentProfil/codeProfil")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Protocol("the Oze account has no current profile".into()))?
        .to_owned();
    let uai = me
        .pointer("/currentProfil/uai")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let mut apps_url = api_url("/v1/ozapps")?;
    apps_url
        .query_pairs_mut()
        .append_pair("ctx_profil", &profile)
        .append_pair("ctx_etab", &uai);
    let apps = get_json(transport, apps_url).await?;
    let pronote_app = apps
        .as_array()
        .and_then(|apps| {
            apps.iter()
                .find(|app| app.get("code").and_then(Value::as_str) == Some("pronote"))
        })
        .cloned();
    let entry = match pronote_app {
        Some(app) => app
            .get("externalRoute")
            .and_then(Value::as_str)
            .and_then(|route| base.join(route).ok())
            .ok_or_else(|| Error::Protocol("the Oze PRONOTE entry has no route".into()))?,
        None => {
            let mut config_url = api_url("/v1/config/Pronote")?;
            config_url
                .query_pairs_mut()
                .append_pair("ctx_profil", &profile)
                .append_pair("ctx_etab", &uai);
            let config = get_json(transport, config_url).await?;
            let (autorisation, projet) = (
                config
                    .get("autorisationId")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
                config
                    .get("projet")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            );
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
                .append_pair("projet", projet)
                .append_pair("fonction", "ELV");
            url
        }
    };
    get(transport, entry).await?;
    Ok(())
}

/// An ENT with a plain login form: every valued input of the form goes back,
/// with `username` and `password` filled in.
pub async fn simple_auth_login(
    transport: &dyn Transport,
    start_url: Url,
    form_attribute: Option<(&str, &str)>,
    identifiant: &str,
    password: &str,
) -> Result<()> {
    let page = get(transport, start_url).await?;
    let page_forms = page.forms();
    let form = match form_attribute {
        Some((name, value)) => forms::by_attribute(&page_forms, name, value),
        None => forms::by_inputs(&page_forms, &["username", "password"])
            .or_else(|| forms::by_input(&page_forms, "password")),
    }
    .ok_or_else(|| Error::Protocol("the ENT page has no login form".into()))?;
    let answer = submit(
        transport,
        form,
        &[("username", identifiant), ("password", password)],
    )
    .await?;
    let answer_forms = answer.forms();
    let again = match form_attribute {
        Some((name, value)) => forms::by_attribute(&answer_forms, name, value).is_some(),
        None => forms::by_inputs(&answer_forms, &["username", "password"]).is_some(),
    };
    if again {
        return Err(Error::AuthFailed(
            "the ENT refused the identifiant or the password".into(),
        ));
    }
    Ok(())
}

/// Toutatice (Rennes): a WAYF selection, EduConnect, then a call to the
/// portal's identity provider that binds the EduConnect session to it.
pub async fn toutatice_login(
    transport: &dyn Transport,
    identifiant: &str,
    password: &str,
) -> Result<()> {
    const PORTAL: &str = "https://www.toutatice.fr/portail/auth/MonEspace";
    const WAYF: &str = "https://www.toutatice.fr/wayf/Ctrl";
    const IDP: &str = "https://www.toutatice.fr/idp/Authn/RemoteUser";
    let page = get(
        transport,
        Url::parse(PORTAL).expect("constant URL is valid"),
    )
    .await?;
    let page_forms = page.forms();
    let form = forms::by_inputs(&page_forms, &["entityID", "return", "_saml_idp"])
        .ok_or_else(|| Error::Protocol("the Toutatice portal has no wayf form".into()))?;
    let wayf = post(
        transport,
        Url::parse(WAYF).expect("constant URL is valid"),
        form.body(&[]),
    )
    .await?;
    let answer = educonnect_login(transport, &wayf, identifiant, password).await?;
    // The EduConnect answer lands on the portal with a conversation id.
    let conversation = answer
        .url
        .query_pairs()
        .find(|(key, _)| key == "execution")
        .map(|(_, value)| value.into_owned())
        .ok_or_else(|| Error::Protocol("Toutatice sent no conversation id".into()))?;
    let session_id = transport
        .cookie_header(&Url::parse(IDP).expect("constant URL is valid"))
        .and_then(|header| {
            header
                .split("; ")
                .find_map(|pair| pair.strip_prefix("IDP_JSESSIONID="))
                .map(str::to_owned)
        });
    let call = |url: &mut Url, session_id: &Option<String>| {
        url.query_pairs_mut()
            .append_pair("conversation", &conversation)
            .append_pair("redirectToLoaderRemoteUser", "0");
        if let Some(session_id) = session_id {
            url.query_pairs_mut().append_pair("sessionid", session_id);
        }
    };
    let mut url = Url::parse(IDP).expect("constant URL is valid");
    call(&mut url, &session_id);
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
    let mut url = Url::parse(IDP).expect("constant URL is valid");
    url.query_pairs_mut()
        .append_pair("conversation", &conversation)
        .append_pair("uidInSession", &uid);
    if let Some(session_id) = &session_id {
        url.query_pairs_mut().append_pair("sessionid", session_id);
    }
    get(transport, url).await?;
    Ok(())
}

/// OpenID Connect style: an authorization endpoint that shows a login form
/// (Keycloak's `kc-form-login`, or any form with a user field and a password
/// field). The redirects after the submission lead back to the instance.
pub async fn oidc_login(
    transport: &dyn Transport,
    start_url: Url,
    identifiant: &str,
    password: &str,
) -> Result<()> {
    let page = get(transport, start_url).await?;
    let page_forms = page.forms();
    let form = forms::by_id(&page_forms, "kc-form-login")
        .or_else(|| forms::by_inputs(&page_forms, &["username", "password"]))
        .or_else(|| forms::by_inputs(&page_forms, &["j_username", "j_password"]))
        .or_else(|| forms::by_inputs(&page_forms, &["email", "password"]))
        .or_else(|| forms::by_input(&page_forms, "password"))
        .ok_or_else(|| Error::Protocol("the identity provider page has no login form".into()))?;
    let user_field = ["username", "j_username", "email", "login", "user"]
        .into_iter()
        .find(|field| form.has_input(field))
        .unwrap_or("username");
    let answer = submit(
        transport,
        form,
        &[(user_field, identifiant), ("password", password)],
    )
    .await?;
    if answer.url.query_pairs().any(|(key, _)| key == "error") {
        return Err(Error::AuthFailed(
            "the identity provider refused the identifiant or the password".into(),
        ));
    }
    let answer_forms = answer.forms();
    let again = forms::by_inputs(&answer_forms, &["username", "password"]).is_some()
        || forms::by_inputs(&answer_forms, &["j_username", "j_password"]).is_some()
        || forms::by_inputs(&answer_forms, &["email", "password"]).is_some();
    if again {
        return Err(Error::AuthFailed(
            "the identity provider refused the identifiant or the password".into(),
        ));
    }
    Ok(())
}

/// True when a URL looks like an OpenID Connect authorization endpoint.
pub fn looks_like_oidc(url: &Url) -> bool {
    let path = url.path().to_ascii_lowercase();
    let query = url.query().unwrap_or("").to_ascii_lowercase();
    path.contains("openid-connect")
        || path.contains("/oauth2/authorize")
        || path.contains("/oauth/authorize")
        || path.ends_with("/authorize")
        || query.contains("response_type=code")
        || query.contains("client_id=")
}
