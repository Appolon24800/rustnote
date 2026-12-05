//! ENT flows replayed over a mock transport.
//!
//! The routes and their addresses come from the catalogue. Each fixture
//! installs the pages of one provider under the host and path the catalogue
//! names for it, so a fixture cannot answer a request meant for another host.

use super::*;
use crate::transport::{Method, MockReply, MockTransport, Request as HttpRequest};
use std::sync::Arc;

const ESPACE: &str = "https://inst.example.fr/pronote/mobile.eleve.html";
const PARENT_ESPACE: &str = "https://inst.example.fr/pronote/mobile.parent.html";

fn espace() -> Url {
    Url::parse(ESPACE).unwrap()
}

fn parent_espace() -> Url {
    Url::parse(PARENT_ESPACE).unwrap()
}

fn instance() -> Url {
    Url::parse("https://inst.example.fr/pronote").unwrap()
}

fn new_transport() -> Arc<MockTransport> {
    Arc::new(MockTransport::new())
}

/// Answers every request whose method and URL fragment match. The fragment
/// is matched against the whole URL, so it names the scheme and the host as
/// well: a bare path would also match another host ending with the same
/// letters.
fn route(transport: &MockTransport, method: Method, fragment: &str, reply: MockReply) {
    let fragment = fragment.to_owned();
    transport.route(
        move |request| request.method == method && request.url.as_str().contains(&fragment),
        move |_| reply.clone(),
    );
}

/// The instance's espace page, as an ENT hands back to it.
fn espace_page() -> MockReply {
    MockReply::text("<body onload='try { Start ({h:\"77\", a:6, e:\"JETON\", f:\"CLEF\"}) }'>")
        .with_header("Set-Cookie", "session=abc; Path=/pronote")
        .at(espace())
}

fn instance_cookies(transport: &MockTransport) -> Option<String> {
    transport.cookie_header(&instance())
}

fn body_of(request: &HttpRequest) -> String {
    String::from_utf8(request.body.clone()).unwrap()
}

fn posts(transport: &MockTransport) -> Vec<HttpRequest> {
    transport
        .requests()
        .into_iter()
        .filter(|request| request.method == Method::Post)
        .collect()
}

// ---------------------------------------------------------------------------
// Provider sites
// ---------------------------------------------------------------------------

/// A CAS with its own password form: `https://<cas>/login` shows it and, once
/// the credentials are accepted, redirects to the instance.
fn cas_password_site(transport: &MockTransport, cas: &str, selection: &str) {
    route(
        transport,
        Method::Get,
        &format!("://{cas}/login"),
        MockReply::text(format!(
            r#"<form class="cas__login-form" method="post" action="/login?selection={selection}">
                <input type="hidden" name="execution" value="e1s1"><input type="hidden" name="lt" value="LT-1">
                <input type="text" name="username" id="username"><input type="password" name="password" id="password">
                <input type="hidden" name="_eventId" value="submit"></form>"#
        )),
    );
    route(
        transport,
        Method::Post,
        &format!("://{cas}/login"),
        MockReply::status(302)
            .redirect(302, ESPACE)
            .with_header("Set-Cookie", "CASTGC=TGT-1; Path=/; Secure"),
    );
    route(
        transport,
        Method::Get,
        "/pronote/mobile.eleve.html",
        espace_page(),
    );
}

/// Auto-submit form an identity provider answers with, towards `action`.
fn saml_form(field: &str, action: &str) -> String {
    format!(
        r#"<form method="post" action="{action}"><input type="hidden" name="{field}" value="PHNhbWw+"/><input type="hidden" name="RelayState" value="rs"></form>"#
    )
}

/// The page EduConnect asks the credentials on.
const EDUCONNECT_CREDENTIALS: &str = r#"<form method="post" action="https://educonnect.education.gouv.fr/idp/j_security_check?execution=e1s2">
    <input type="hidden" name="csrf_token" value="csrf-2">
    <select name="typeUser"><option value="eleve">Élève</option><option value="responsable">Responsable</option></select>
    <input type="text" name="j_username"><input type="password" name="j_password">
    <button type="submit" name="_eventId_proceed" value="">Se connecter</button></form>"#;

/// Installs EduConnect's conversation and the service `consumer` that
/// consumes its SAML answer; `landing` is that service's answer.
fn educonnect_site_with(transport: &MockTransport, consumer: &str, landing: MockReply) {
    route(
        transport,
        Method::Get,
        "educonnect.education.gouv.fr/idp/",
        MockReply::text(EDUCONNECT_CREDENTIALS)
            .with_header("Set-Cookie", "JSESSIONID=edu-1; Path=/idp; Secure"),
    );
    route(
        transport,
        Method::Post,
        "://educonnect.education.gouv.fr/idp/j_security_check",
        MockReply::text(saml_form("SAMLResponse", consumer))
            .with_header("Set-Cookie", "ECSESSION=ec-1; Path=/; Secure"),
    );
    route(transport, Method::Post, consumer, landing);
}

/// [`educonnect_site_with`] for a service that ends on the instance page
/// with a session cookie of its own.
fn educonnect_site(transport: &MockTransport, consumer: &str) {
    educonnect_site_with(
        transport,
        consumer,
        MockReply::status(302)
            .redirect(302, ESPACE)
            .with_header("Set-Cookie", "CASTGC=TGT-9; Path=/; Secure"),
    );
    route(
        transport,
        Method::Get,
        "/pronote/mobile.eleve.html",
        espace_page(),
    );
}

/// The CAS of Val-de-Marne: `/login` answers a SAML request for EduConnect
/// and `/saml/SAMLAssertionConsumer` consumes EduConnect's answer.
const VAL_DE_MARNE_CAS: &str = "https://cas.moncollege.valdemarne.fr";
const VAL_DE_MARNE_CONSUMER: &str =
    "https://cas.moncollege.valdemarne.fr/saml/SAMLAssertionConsumer";

fn val_de_marne_saml_request(transport: &MockTransport) {
    route(
        transport,
        Method::Get,
        &format!("{VAL_DE_MARNE_CAS}/login"),
        MockReply::text(saml_form(
            "SAMLRequest",
            "https://educonnect.education.gouv.fr/idp/profile/SAML2/POST/SSO",
        ))
        .with_header("Set-Cookie", "CASSESSION=cas-1; Path=/"),
    );
    route(
        transport,
        Method::Post,
        "://educonnect.education.gouv.fr/idp/profile/SAML2/POST/SSO",
        MockReply::status(302).redirect(
            302,
            "https://educonnect.education.gouv.fr/idp/login?conversation=c1",
        ),
    );
}

// ---------------------------------------------------------------------------
// CAS
// ---------------------------------------------------------------------------

#[tokio::test]
async fn flow_kind_cas_ent27_submits_its_login_form_and_keeps_the_cookies() {
    let transport = new_transport();
    cas_password_site(&transport, "cas.ent27.fr", "ATS_parent_eleve");
    let step = login("ent-27", &*transport, &espace(), "eleve.test", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let requests = transport.requests();
    assert_eq!(requests.len(), 3, "login page, submission, instance page");
    assert_eq!(
        requests[0].url.as_str(),
        "https://cas.ent27.fr/login?selection=ATS_parent_eleve"
    );
    assert_eq!(requests[1].method, Method::Post);
    assert_eq!(
        requests[1].url.as_str(),
        "https://cas.ent27.fr/login?selection=ATS_parent_eleve"
    );
    assert_eq!(
        body_of(&requests[1]),
        "execution=e1s1&lt=LT-1&_eventId=submit&username=eleve.test&password=secret"
    );
    assert_eq!(
        requests[1].header("Content-Type"),
        Some("application/x-www-form-urlencoded")
    );
    // The CAS keeps its own cookie; the instance cookie lets the session in.
    assert!(transport
        .cookie_header(&Url::parse("https://cas.ent27.fr/").unwrap())
        .unwrap()
        .contains("CASTGC=TGT-1"));
    assert_eq!(instance_cookies(&transport).as_deref(), Some("session=abc"));
    // The instance page sets that cookie, so the request that received it
    // carried none; the next request to the instance sends it.
    assert_eq!(requests[2].header("Cookie"), None);
    transport.request(HttpRequest::get(espace())).await.unwrap();
    assert_eq!(
        transport.requests()[3].header("Cookie"),
        Some("session=abc")
    );
}

#[tokio::test]
async fn cas_flow_reports_refused_credentials() {
    let transport = new_transport();
    let page = r#"<form class="cas__login-form" method="post" action="/login"><input name="username"><input name="password"></form>"#;
    route(
        &transport,
        Method::Get,
        "://cas.ent27.fr/login",
        MockReply::text(page),
    );
    route(
        &transport,
        Method::Post,
        "://cas.ent27.fr/login",
        MockReply::text(format!(
            r#"<div class="errors">Identifiant ou mot de passe incorrect</div>{page}"#
        )),
    );
    let error = login("ent-27", &*transport, &espace(), "x", "y")
        .await
        .unwrap_err();
    assert_eq!(
        error,
        Error::AuthFailed("the CAS refused the identifiant or the password".into())
    );
    assert!(instance_cookies(&transport).is_none());
}

#[tokio::test]
async fn cas_educonnect_flow_posts_the_saml_request_then_the_credentials() {
    let transport = new_transport();
    val_de_marne_saml_request(&transport);
    educonnect_site(&transport, VAL_DE_MARNE_CONSUMER);
    let step = login(
        "val-de-marne",
        &*transport,
        &espace(),
        "parent.test",
        "secret",
    )
    .await
    .unwrap();
    assert!(matches!(step, EntStep::Done));
    let posts = posts(&transport);
    assert_eq!(posts.len(), 3, "SAMLRequest, credentials, SAMLResponse");
    let saml_request = body_of(&posts[0]);
    assert!(
        saml_request.starts_with("SAMLRequest=PHNhbWw%2B&RelayState=rs"),
        "{saml_request}"
    );
    assert_eq!(
        posts[0].url.as_str(),
        "https://educonnect.education.gouv.fr/idp/profile/SAML2/POST/SSO"
    );
    let credentials = body_of(&posts[1]);
    assert_eq!(
        credentials,
        "csrf_token=csrf-2&j_username=parent.test&j_password=secret&_eventId_proceed="
    );
    assert!(posts[1]
        .url
        .as_str()
        .starts_with("https://educonnect.education.gouv.fr/idp/j_security_check"));
    // EduConnect's session cookie went back with the credentials.
    assert_eq!(posts[1].header("Cookie"), Some("JSESSIONID=edu-1"));
    // The answer EduConnect returns is posted to the CAS that asked for it.
    let saml_response = body_of(&posts[2]);
    assert!(saml_response.starts_with("SAMLResponse="));
    assert_eq!(posts[2].url.as_str(), VAL_DE_MARNE_CONSUMER);
    // The CAS receives its own session cookie, and none of EduConnect's.
    assert_eq!(posts[2].header("Cookie"), Some("CASSESSION=cas-1"));
    assert!(transport
        .cookie_header(&Url::parse("https://educonnect.education.gouv.fr/idp/x").unwrap())
        .unwrap()
        .contains("ECSESSION=ec-1"));
    assert_eq!(instance_cookies(&transport).as_deref(), Some("session=abc"));
}

#[tokio::test]
async fn cas_educonnect_flow_without_a_saml_request_follows_the_redirect() {
    let consumer = "https://ent.netocentre.fr/cas/login";
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "://ent.netocentre.fr/cas/login",
        MockReply::status(302).redirect(
            302,
            "https://educonnect.education.gouv.fr/idp/login?conversation=c1",
        ),
    );
    educonnect_site(&transport, consumer);
    let step = login(
        "netocentre-legacy",
        &*transport,
        &espace(),
        "parent.test",
        "secret",
    )
    .await
    .unwrap();
    assert!(matches!(step, EntStep::Done));
    let requests = transport.requests();
    assert_eq!(
        requests[0].url.as_str(),
        "https://ent.netocentre.fr/cas/login?token=ce8ae867a0accc0b7577fcc340bb99f4&idpId=parentEleveEN-IdP"
    );
    assert_eq!(
        posts(&transport).len(),
        2,
        "credentials and SAML answer only"
    );
}

#[tokio::test]
async fn educonnect_refusal_is_reported() {
    let transport = new_transport();
    val_de_marne_saml_request(&transport);
    route(
        &transport,
        Method::Get,
        "educonnect.education.gouv.fr/idp/",
        MockReply::text(EDUCONNECT_CREDENTIALS),
    );
    route(
        &transport,
        Method::Post,
        "://educonnect.education.gouv.fr/idp/j_security_check",
        MockReply::text(format!(
            r#"<p class="error">Échec</p>{EDUCONNECT_CREDENTIALS}"#
        )),
    );
    let error = login(
        "val-de-marne",
        &*transport,
        &espace(),
        "parent.test",
        "wrong",
    )
    .await
    .unwrap_err();
    assert_eq!(
        error,
        Error::AuthFailed("EduConnect refused the identifiant or the password".into())
    );
}

// ---------------------------------------------------------------------------
// Form-then-redirect portals
// ---------------------------------------------------------------------------

#[tokio::test]
async fn flow_kind_form_then_redirect_monlycee_idf_posts_email_and_password() {
    let transport = new_transport();
    route(
        &transport,
        Method::Post,
        "://ent.iledefrance.fr/auth/login",
        MockReply::status(302)
            .redirect(302, "https://ent.iledefrance.fr/")
            .with_header("Set-Cookie", "ENT_SESSION=ent-1; Path=/"),
    );
    route(
        &transport,
        Method::Get,
        "https://ent.iledefrance.fr/",
        MockReply::text("<h1>Bienvenue</h1>")
            .at(Url::parse("https://ent.iledefrance.fr/").unwrap()),
    );
    let step = login("monlycee-idf", &*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let requests = transport.requests();
    assert_eq!(requests[0].method, Method::Post);
    assert_eq!(
        requests[0].url.as_str(),
        "https://ent.iledefrance.fr/auth/login"
    );
    assert_eq!(body_of(&requests[0]), "email=eleve&password=secret");
    assert_eq!(
        requests[0].header("Content-Type"),
        Some("application/x-www-form-urlencoded")
    );
    assert!(transport
        .cookie_header(&Url::parse("https://ent.iledefrance.fr/").unwrap())
        .unwrap()
        .contains("ENT_SESSION=ent-1"));
}

#[tokio::test]
async fn open_ent_ng_flow_reports_a_login_page_as_a_refusal() {
    let transport = new_transport();
    route(
        &transport,
        Method::Post,
        "://ent.iledefrance.fr/auth/login",
        MockReply::status(302).redirect(302, "https://ent.iledefrance.fr/auth/login#invalid"),
    );
    route(
        &transport,
        Method::Get,
        "://ent.iledefrance.fr/auth/login",
        MockReply::text("login"),
    );
    let error = login("monlycee-idf", &*transport, &espace(), "eleve", "wrong")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::AuthFailed(_)));
}

#[tokio::test]
async fn open_ent_ng_educonnect_flow_falls_back_to_the_ent_login() {
    let transport = new_transport();
    // EduConnect does not know the provider: it shows its login page again.
    route(
        &transport,
        Method::Get,
        "://educonnect.education.gouv.fr/idp/profile/SAML2/Unsolicited/SSO",
        MockReply::text(EDUCONNECT_CREDENTIALS),
    );
    route(
        &transport,
        Method::Post,
        "://educonnect.education.gouv.fr/idp/j_security_check",
        MockReply::text(EDUCONNECT_CREDENTIALS),
    );
    route(
        &transport,
        Method::Post,
        "://enthdf.fr/auth/login",
        MockReply::status(302).redirect(302, "https://enthdf.fr/"),
    );
    route(
        &transport,
        Method::Get,
        "https://enthdf.fr/",
        MockReply::text("ok").at(Url::parse("https://enthdf.fr/").unwrap()),
    );
    let step = login("ent-hdf", &*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let requests = transport.requests();
    let query = requests[0].url.query().unwrap();
    assert!(
        query.contains("providerId=https%3A%2F%2Fenthdf.fr%2Fauth%2Fsaml%2Fmetadata%2Fidp.xml"),
        "{query}"
    );
    // The transport follows the ENT's redirect to its home page, so the last
    // request is a GET; the credentials went to the ENT's own login.
    let ent_login = requests
        .iter()
        .find(|r| r.url.path() == "/auth/login" && r.method == Method::Post)
        .expect("the fallback posts to the ENT login");
    assert_eq!(ent_login.url.as_str(), "https://enthdf.fr/auth/login");
    assert_eq!(body_of(ent_login), "email=eleve&password=secret");
    assert_eq!(requests.last().unwrap().method, Method::Get);
}

#[tokio::test]
async fn open_ent_ng_educonnect_flow_ends_on_the_ent_after_educonnect() {
    let transport = new_transport();
    // The assertion consumer lands in the ENT portal.
    educonnect_site_with(
        &transport,
        "https://ent94.opendigitaleducation.com/auth/saml/acs",
        MockReply::status(302)
            .redirect(302, "https://ent94.opendigitaleducation.com/")
            .with_header("Set-Cookie", "ODE=session-1; Path=/"),
    );
    route(
        &transport,
        Method::Get,
        "https://ent94.opendigitaleducation.com/",
        MockReply::text("portail"),
    );
    let step = login("ent-94", &*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let requests = transport.requests();
    assert_eq!(
        requests[0].url.as_str(),
        "https://educonnect.education.gouv.fr/idp/profile/SAML2/Unsolicited/SSO?providerId=urn%3Afi%3Aent%3Aprod-cd94-edu%3A1.0"
    );
    let posted = posts(&transport);
    assert_eq!(posted.len(), 2, "credentials and SAML answer");
    assert!(
        requests.iter().all(|r| r.url.path() != "/auth/login"),
        "the ENT's own login is not used"
    );
    assert!(transport
        .cookie_header(&Url::parse("https://ent94.opendigitaleducation.com/").unwrap())
        .unwrap()
        .contains("ODE=session-1"));
}

#[tokio::test]
async fn wayf_flow_selects_educonnect() {
    let consumer = "https://cas3.e-lyco.fr/Shibboleth.sso/SAML2/POST";
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "://cas3.e-lyco.fr/discovery/WAYF",
        MockReply::text(saml_form(
            "SAMLRequest",
            "https://educonnect.education.gouv.fr/idp/profile/SAML2/POST/SSO",
        )),
    );
    route(
        &transport,
        Method::Post,
        "://educonnect.education.gouv.fr/idp/profile/SAML2/POST/SSO",
        MockReply::status(302).redirect(
            302,
            "https://educonnect.education.gouv.fr/idp/login?conversation=c1",
        ),
    );
    educonnect_site(&transport, consumer);
    let step = login("e-lyco", &*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    // The WAYF page is the route's own start URL, with its selection of EduConnect.
    let url = transport.requests()[0].url.clone();
    assert_eq!(url.as_str(), "https://cas3.e-lyco.fr/discovery/WAYF?entityID=https%3A%2F%2Fcas3.e-lyco.fr%2Fshibboleth&returnX=https%3A%2F%2Fcas3.e-lyco.fr%2FShibboleth.sso%2FLogin&returnIDParam=entityID&action=selection&origin=https%3A%2F%2Feduconnect.education.gouv.fr%2Fidp");
    let query: Vec<(String, String)> = url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    assert!(query.contains(&("action".to_owned(), "selection".to_owned())));
    assert!(query.contains(&(
        "origin".to_owned(),
        "https://educonnect.education.gouv.fr/idp".to_owned()
    )));
    assert!(query.contains(&(
        "entityID".to_owned(),
        "https://cas3.e-lyco.fr/shibboleth".to_owned()
    )));
}

#[tokio::test]
async fn hub_educonnect_flow_passes_the_instance_as_service() {
    let consumer = "https://hubeduconnect.index-education.net/EduConnect/cas/service";
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "://hubeduconnect.index-education.net/EduConnect/cas/login",
        MockReply::text(saml_form(
            "SAMLRequest",
            "https://educonnect.education.gouv.fr/idp/profile/SAML2/POST/SSO",
        )),
    );
    route(
        &transport,
        Method::Post,
        "://educonnect.education.gouv.fr/idp/profile/SAML2/POST/SSO",
        MockReply::status(302).redirect(
            302,
            "https://educonnect.education.gouv.fr/idp/login?conversation=c1",
        ),
    );
    educonnect_site(&transport, consumer);
    let step = login("hub-educonnect", &*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let first = transport.requests()[0].url.clone();
    assert_eq!(first.path(), "/EduConnect/cas/login");
    assert_eq!(first.host_str(), Some("hubeduconnect.index-education.net"));
    // The service travels encoded as one query value, as the CAS protocol asks.
    let service: Vec<(String, String)> = first
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    assert_eq!(service, [("service".to_owned(), ESPACE.to_owned())]);
    assert_eq!(
        posts(&transport).len(),
        3,
        "SAMLRequest, credentials, SAMLResponse"
    );
}

#[tokio::test]
async fn hub_educonnect_reports_an_untrusted_instance() {
    for (message, expected) in [
        (
            "<label id=\"zone_msgDetail\">L'url de service est vide</label>",
            "the hub EduConnect needs the instance URL",
        ),
        (
            "<label id=\"zone_msgDetail\">L'url n'est pas une url de confiance.</label>",
            "the hub EduConnect does not trust this instance",
        ),
    ] {
        let transport = new_transport();
        route(
            &transport,
            Method::Get,
            "://hubeduconnect.index-education.net/EduConnect/cas/login",
            MockReply::text(message),
        );
        let error = login("hub-educonnect", &*transport, &espace(), "eleve", "secret")
            .await
            .unwrap_err();
        assert_eq!(error, Error::Unsupported(expected.into()));
    }
}

#[tokio::test]
async fn form_flow_fills_the_form_it_finds() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "://www.laclasse.com/sso/login",
        MockReply::text(
            r#"<form method="post" action="/sso/login"><input type="hidden" name="state" value="s1"><input type="hidden" name="service" value="https://x"><input name="username"><input name="password"><input type="hidden" name="keepconnected" value="false"></form>"#,
        ),
    );
    route(
        &transport,
        Method::Post,
        "://www.laclasse.com/sso/login",
        MockReply::status(302)
            .redirect(302, "https://www.laclasse.com/")
            .with_header("Set-Cookie", "LACLASSE=a; Path=/"),
    );
    route(
        &transport,
        Method::Get,
        "https://www.laclasse.com/",
        MockReply::text("accueil").at(Url::parse("https://www.laclasse.com/").unwrap()),
    );
    let step = login("laclasse-lyon", &*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let body = body_of(&transport.requests()[1]);
    assert_eq!(
        body,
        "state=s1&service=https%3A%2F%2Fx&keepconnected=false&username=eleve&password=secret"
    );
    assert!(
        instance_cookies(&transport).is_none(),
        "this provider sets no instance cookie by itself"
    );
}

#[tokio::test]
async fn form_flow_reports_the_login_form_shown_again() {
    let page = r#"<form method="post" action="/sso/login"><input name="username"><input name="password"></form>"#;
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "://www.laclasse.com/sso/login",
        MockReply::text(page),
    );
    route(
        &transport,
        Method::Post,
        "://www.laclasse.com/sso/login",
        MockReply::text(page),
    );
    let error = login("laclasse-lyon", &*transport, &espace(), "eleve", "wrong")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::AuthFailed(_)));
}

// ---------------------------------------------------------------------------
// Keycloak and OpenID Connect exchanges
// ---------------------------------------------------------------------------

const KEYCLOAK_PAGE: &str = r#"<form id="kc-form-login" method="post" action="https://oze.example.fr/auth/realms/oze/login-actions/authenticate?session_code=s">
            <input type="hidden" name="session_code" value="s"><input name="username"><input name="password"><input type="hidden" name="credentialId" value=""></form>"#;

#[tokio::test]
async fn keycloak_exchange_opens_the_pronote_entry_of_the_oze_account() {
    let transport = new_transport();
    // The portal root is matched exactly: a fragment would also match the
    // proxy entry and the API host below.
    let root = "https://oze.example.fr/";
    transport.route(
        move |request| request.method == Method::Get && request.url.as_str() == root,
        |_| MockReply::text(KEYCLOAK_PAGE),
    );
    route(
        &transport,
        Method::Post,
        "://oze.example.fr/auth/realms/oze/login-actions/authenticate",
        MockReply::status(302)
            .redirect(302, "https://oze.example.fr/portail")
            .with_header("Set-Cookie", "KEYCLOAK_IDENTITY=k; Path=/"),
    );
    route(
        &transport,
        Method::Get,
        "https://oze.example.fr/portail",
        MockReply::text("portail"),
    );
    route(
        &transport,
        Method::Get,
        "https://api-oze.example.fr/v1/users/me",
        MockReply::json(
            &serde_json::json!({"currentProfil": {"codeProfil": "ELEVE", "uai": "0130000E"}}),
        ),
    );
    route(
        &transport,
        Method::Get,
        "https://api-oze.example.fr/v1/ozapps",
        MockReply::json(
            &serde_json::json!([{"code": "cahier", "externalRoute": "/apps/cahier"}, {"code": "pronote", "externalRoute": "cas/proxySSO/AB?uai=0130000E"}]),
        ),
    );
    route(
        &transport,
        Method::Get,
        "://oze.example.fr/cas/proxySSO/",
        MockReply::status(302).redirect(302, ESPACE),
    );
    route(
        &transport,
        Method::Get,
        "/pronote/mobile.eleve.html",
        espace_page(),
    );
    // No catalogue route runs this exchange today (the evidence of
    // ENC Hauts-de-Seine is `unknown`); the exchange itself is exercised here.
    let spec = EntFlowSpec::Oze {
        url: Url::parse("https://oze.example.fr/").unwrap(),
    };
    let step = spec
        .login(&*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let requests = transport.requests();
    let credentials = body_of(&requests[1]);
    assert!(
        credentials.contains("username=eleve%40oze.example.fr")
            && credentials.contains("password=secret"),
        "{credentials}"
    );
    // The portal page is a redirect hop of the submission, so the API calls
    // are found by path rather than by position.
    let apps = requests
        .iter()
        .find(|r| r.url.path() == "/v1/ozapps")
        .unwrap()
        .url
        .as_str();
    assert!(
        apps.contains("ctx_profil=ELEVE") && apps.contains("ctx_etab=0130000E"),
        "{apps}"
    );
    assert!(requests.iter().any(|r| r
        .url
        .as_str()
        .starts_with("https://oze.example.fr/cas/proxySSO/AB")));
    assert_eq!(instance_cookies(&transport).as_deref(), Some("session=abc"));
}

#[tokio::test]
async fn keycloak_exchange_reports_a_refusal() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "://oze.example.fr/",
        MockReply::text(
            r#"<form id="kc-form-login" method="post" action="/login"><input name="username"><input name="password"></form>"#,
        ),
    );
    route(
        &transport,
        Method::Post,
        "://oze.example.fr/login",
        MockReply::text(r#"<div id="auth_form">Invalid</div>"#),
    );
    let spec = EntFlowSpec::Oze {
        url: Url::parse("https://oze.example.fr/").unwrap(),
    };
    let error = spec
        .login(&*transport, &espace(), "eleve", "wrong")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::AuthFailed(_)));
}

#[tokio::test]
async fn oidc_exchange_submits_the_authorization_endpoint_login_form() {
    let transport = new_transport();
    let start = Url::parse("https://idp.example.fr/realms/mon-ent/protocol/openid-connect/auth?client_id=pronote&response_type=code&redirect_uri=https%3A%2F%2Finst.example.fr").unwrap();
    route(
        &transport,
        Method::Get,
        "://idp.example.fr/realms/mon-ent/protocol/openid-connect/auth",
        MockReply::text(
            r#"<form id="kc-form-login" method="post" action="https://idp.example.fr/realms/mon-ent/login-actions/authenticate?session_code=s&client_id=pronote">
            <input type="hidden" name="session_code" value="s"><input name="username"><input name="password"><input type="hidden" name="credentialId" value=""></form>"#,
        ),
    );
    route(
        &transport,
        Method::Post,
        "://idp.example.fr/realms/mon-ent/login-actions/authenticate",
        MockReply::status(302)
            .redirect(302, "https://inst.example.fr/pronote/?code=abc&state=st")
            .with_header("Set-Cookie", "KEYCLOAK_IDENTITY=k; Path=/"),
    );
    route(
        &transport,
        Method::Get,
        "://inst.example.fr/pronote/?code=",
        MockReply::text("hand-off")
            .at(Url::parse("https://inst.example.fr/pronote/?code=abc&state=st").unwrap()),
    );
    // No catalogue route runs this exchange today (the evidence of Athéna
    // Web is `unknown`); the exchange itself is exercised here.
    let spec = EntFlowSpec::Oidc { url: start };
    let step = spec
        .login(&*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let credentials = body_of(&transport.requests()[1]);
    assert_eq!(
        credentials,
        "session_code=s&credentialId=&username=eleve&password=secret"
    );
}

#[tokio::test]
async fn oidc_exchange_reports_a_refusal() {
    let page =
        r#"<form method="post" action="/login"><input name="email"><input name="password"></form>"#;
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "://idp.example.fr/authorize",
        MockReply::text(page),
    );
    route(
        &transport,
        Method::Post,
        "://idp.example.fr/login",
        MockReply::text(page),
    );
    let spec = EntFlowSpec::Oidc {
        url: Url::parse("https://idp.example.fr/authorize?client_id=c&response_type=code").unwrap(),
    };
    let error = spec
        .login(&*transport, &espace(), "eleve", "wrong")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::AuthFailed(_)));
}

// ---------------------------------------------------------------------------
// Toutatice
// ---------------------------------------------------------------------------

#[tokio::test]
async fn toutatice_flow_binds_the_educonnect_session() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "://www.toutatice.fr/portail/auth/MonEspace",
        MockReply::text(
            r#"<form method="post" action="https://ent.toutatice.fr/wayf/Ctrl"><input type="hidden" name="entityID" value="https://educonnect.education.gouv.fr/idp"><input type="hidden" name="return" value="https://www.toutatice.fr/Shibboleth.sso/Login"><input type="hidden" name="_saml_idp" value="educonnect"></form>"#,
        ),
    );
    // The live form names `ent.toutatice.fr`; the flow posts to the action the page carries.
    route(
        &transport,
        Method::Post,
        "://ent.toutatice.fr/wayf/Ctrl",
        MockReply::status(302).redirect(
            302,
            "https://educonnect.education.gouv.fr/idp/login?conversation=c1",
        ),
    );
    route(
        &transport,
        Method::Get,
        "educonnect.education.gouv.fr/idp/",
        MockReply::text(EDUCONNECT_CREDENTIALS),
    );
    route(
        &transport,
        Method::Post,
        "://educonnect.education.gouv.fr/idp/j_security_check",
        MockReply::text(saml_form(
            "SAMLResponse",
            "https://www.toutatice.fr/idp/profile/SAML2/POST/SSO",
        )),
    );
    // The session cookie of Toutatice's own identity provider is set by
    // Toutatice, when it consumes EduConnect's assertion; EduConnect's
    // cookies stay on EduConnect's host.
    route(
        &transport,
        Method::Post,
        "://www.toutatice.fr/idp/profile/SAML2/POST/SSO",
        MockReply::status(302)
            .redirect(302, "https://www.toutatice.fr/portail?execution=e1s1")
            .with_header("Set-Cookie", "IDP_JSESSIONID=tout-1; Path=/idp; Secure"),
    );
    route(
        &transport,
        Method::Get,
        "://www.toutatice.fr/portail?execution=",
        MockReply::text("portail"),
    );
    route(
        &transport,
        Method::Get,
        "://www.toutatice.fr/idp/Authn/RemoteUser",
        MockReply::status(200)
            .with_header("Content-Type", "application/xml")
            .with_body("<resultat><conversation>c-remote</conversation><uidInSession>uid-7</uidInSession></resultat>"),
    );
    let step = login("toutatice", &*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let requests = transport.requests();
    let wayf_body = body_of(&requests[1]);
    assert!(
        wayf_body.contains("entityID=https%3A%2F%2Feduconnect.education.gouv.fr%2Fidp")
            && wayf_body.contains("_saml_idp=educonnect"),
        "{wayf_body}"
    );
    let remote: Vec<&HttpRequest> = requests
        .iter()
        .filter(|r| r.url.path().contains("Authn/RemoteUser"))
        .collect();
    assert_eq!(remote.len(), 2);
    let first = remote[0].url.as_str();
    assert!(
        first.contains("conversation=e1s1")
            && first.contains("redirectToLoaderRemoteUser=0")
            && first.contains("sessionid=tout-1"),
        "{first}"
    );
    assert_eq!(
        remote[0].header("Cookie"),
        Some("IDP_JSESSIONID=tout-1"),
        "the identity provider's own cookie goes back to it"
    );
    let second = remote[1].url.as_str();
    assert!(
        second.contains("conversation=c-remote") && second.contains("uidInSession=uid-7"),
        "{second}"
    );
}

// ---------------------------------------------------------------------------
// Instance delegation
// ---------------------------------------------------------------------------

#[tokio::test]
async fn delegated_login_follows_the_instance_redirect() {
    let transport = new_transport();
    // The instance hands the browser over to the CAS with the espace as
    // service; routes are consulted in order.
    transport.route(
        |request| request.method == Method::Get && request.url.as_str() == ESPACE,
        |_| {
            MockReply::status(302).redirect(
                302,
                "https://cas.ent27.fr/login?selection=ATS_parent_eleve&service=https%3A%2F%2Finst.example.fr",
            )
        },
    );
    route(
        &transport,
        Method::Get,
        "://cas.ent27.fr/login",
        MockReply::text(
            r#"<form class="cas__login-form" method="post" action="/login?selection=ATS_parent_eleve"><input name="username"><input name="password"></form>"#,
        ),
    );
    route(
        &transport,
        Method::Post,
        "://cas.ent27.fr/login",
        MockReply::status(302)
            .redirect(
                302,
                "https://inst.example.fr/pronote/mobile.eleve.html?ticket=ST-9",
            )
            .with_header("Set-Cookie", "CASTGC=TGT-1; Path=/; Secure"),
    );
    route(
        &transport,
        Method::Get,
        "mobile.eleve.html?ticket=",
        espace_page(),
    );
    let step = login_delegated(&*transport, &espace(), "eleve.test", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let requests = transport.requests();
    assert!(!requests[0].follow_redirects);
    assert_eq!(requests[0].header("Cookie"), None);
    // The CAS sees the address the instance handed over, service included.
    assert_eq!(
        requests[1].url.as_str(),
        "https://cas.ent27.fr/login?selection=ATS_parent_eleve&service=https%3A%2F%2Finst.example.fr"
    );
    assert_eq!(body_of(&requests[2]), "username=eleve.test&password=secret");
    assert_eq!(instance_cookies(&transport).as_deref(), Some("session=abc"));
}

#[tokio::test]
async fn delegated_login_answers_a_browser_step_for_an_unknown_ent() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "://inst.example.fr/pronote/mobile.eleve.html",
        MockReply::status(302).redirect(302, "https://sso.unknown.fr/saml/login?RelayState=x"),
    );
    let step = login_delegated(&*transport, &espace(), "a", "b")
        .await
        .unwrap();
    match step {
        EntStep::Browser(BrowserFlow::OpenInBrowser {
            url,
            redirect_url,
            redirect_prefix,
        }) => {
            assert_eq!(
                url.as_str(),
                "https://sso.unknown.fr/saml/login?RelayState=x"
            );
            assert_eq!(redirect_url, Some(espace()));
            assert_eq!(redirect_prefix, None);
        }
        EntStep::Done => panic!("the client cannot sign in to an unknown ENT"),
    }
    // An address that merely looks like an OpenID Connect endpoint is unknown too.
    let transport = new_transport();
    let step = login_at(
        &*transport,
        Url::parse("https://idp.example.fr/oauth2/authorize?client_id=c").unwrap(),
        &espace(),
        "a",
        "b",
    )
    .await
    .unwrap();
    assert!(matches!(step, EntStep::Browser(_)));
    assert_eq!(transport.request_count(), 0, "no credentials were sent");

    // An instance that already knows the browser needs nothing.
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "/pronote/mobile.eleve.html",
        MockReply::text("<body onload='Start ({h:\"5\",a:6,e:\"E\",f:\"F\"})'>"),
    );
    let step = login_delegated(&*transport, &espace(), "a", "b")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    // An instance without delegation says so.
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "/pronote/",
        MockReply::text("<body onload='Start ({h:\"5\",a:6})'>"),
    );
    let error = login_delegated(&*transport, &espace(), "a", "b")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Unsupported(_)));
}

// ---------------------------------------------------------------------------
// The other flow kinds
// ---------------------------------------------------------------------------

#[tokio::test]
async fn flow_kind_browser_opens_the_portal_without_a_request() {
    let transport = new_transport();
    let step = login("au-college-84", &*transport, &espace(), "a", "b")
        .await
        .unwrap();
    match step {
        EntStep::Browser(BrowserFlow::OpenInBrowser {
            url, redirect_url, ..
        }) => {
            assert_eq!(url.as_str(), "https://aucollege84.vaucluse.fr/");
            assert_eq!(redirect_url, Some(espace()));
        }
        EntStep::Done => panic!("a browser is needed"),
    }
    // The ATEN pages and the national ÉduConnect page are of the same kind.
    for (id, url) in [
        ("bordeaux-ent2d", "https://idp-fim-ts.ac-bordeaux.fr/sso/SSO?SPEntityID=https://ent2d.ac-bordeaux.fr/shibboleth"),
        ("educonnect", "https://educonnect.education.gouv.fr/"),
    ] {
        let step = login(id, &*transport, &espace(), "a", "b").await.unwrap();
        assert!(matches!(
            &step,
            EntStep::Browser(BrowserFlow::OpenInBrowser { url: target, .. })
                if target.as_str() == url
        ));
    }
    let error = login("nope", &*transport, &espace(), "a", "b")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Unsupported(_)));
    assert_eq!(transport.request_count(), 0);
}

#[tokio::test]
async fn flow_kind_keycloak_and_oidc_need_a_browser() {
    // Both Keycloak routes and the OpenID Connect route are `unknown` in the
    // catalogue: no Keycloak form on the anonymous pages, or a password step
    // the research did not see. Their exchanges stay available as specs.
    let transport = new_transport();
    for (id, kind, url) in [
        (
            "enc-hauts-de-seine",
            EntFlowKind::Keycloak,
            "https://enc.hauts-de-seine.fr/",
        ),
        (
            "neo-province-sud",
            EntFlowKind::Keycloak,
            "https://ent.province-sud.nc/",
        ),
        (
            "athena-val-doise",
            EntFlowKind::Oidc,
            "https://athena.moncollege-valdoise.fr/",
        ),
    ] {
        assert_eq!(flow_kind(id), Some(kind));
        assert!(matches!(flow(id), None));
        let step = login(id, &*transport, &espace(), "a", "b").await.unwrap();
        assert!(matches!(
            &step,
            EntStep::Browser(BrowserFlow::OpenInBrowser { url: target, redirect_url, .. })
                if target.as_str() == url && *redirect_url == Some(espace())
        ));
    }
    assert_eq!(transport.request_count(), 0, "the credentials are not used");
}

#[tokio::test]
async fn flow_kind_cookies_only_hands_the_browser_cookies_over() {
    // ENT77's portal has no credential form of its own: the user signs in
    // with a browser, and the host hands the instance cookies over before
    // the session opens the espace page.
    let transport = new_transport();
    let step = login("ent-77-portal", &*transport, &espace(), "a", "b")
        .await
        .unwrap();
    match step {
        EntStep::Browser(BrowserFlow::OpenInBrowser {
            url, redirect_url, ..
        }) => {
            assert_eq!(url.as_str(), "https://ent.seine-et-marne.fr/");
            assert_eq!(redirect_url, Some(espace()));
        }
        EntStep::Done => panic!("a browser is needed"),
    }
    assert_eq!(transport.request_count(), 0);
    assert_eq!(flow_kind("ent-77-portal"), Some(EntFlowKind::CookiesOnly));
    // The hand-off: the cookies the browser holds for the instance go into
    // the transport's jar, and the espace page is asked for with them.
    transport.set_cookie(&instance(), "session", "handed-over");
    route(
        &transport,
        Method::Get,
        "/pronote/mobile.eleve.html",
        espace_page(),
    );
    let step = login_delegated(&*transport, &espace(), "a", "b")
        .await
        .unwrap();
    assert!(
        matches!(step, EntStep::Done),
        "the instance knows the browser"
    );
    assert_eq!(
        transport.requests()[0].header("Cookie"),
        Some("session=handed-over")
    );
}

// ---------------------------------------------------------------------------
// The catalogue
// ---------------------------------------------------------------------------

#[test]
fn routes_are_exposed_with_their_flow_kind_and_parameters() {
    let routes = routes();
    assert_eq!(routes.len(), 97);
    // Sorted by id, unique, each one reachable by id.
    let ids: Vec<&str> = routes.iter().map(|route| route.id.as_str()).collect();
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(ids, sorted);
    for entry in routes {
        assert_eq!(
            super::route(entry.id.as_str()).map(|r| r.id.as_str()),
            Some(entry.id.as_str())
        );
        assert!(!entry.name.is_empty(), "{} has no name", entry.id);
        assert!(
            matches!(entry.start_url.scheme(), "http" | "https"),
            "{}",
            entry.id
        );
    }
    let ent27 = super::route("ent-27").unwrap();
    assert_eq!(ent27.name, "ENT 27 (Eure)");
    assert_eq!(ent27.kind, EntRouteKind::Collectivite);
    assert_eq!(ent27.flow, EntFlowKind::Cas);
    assert_eq!(ent27.variant, EntFlowVariant::CasPassword);
    assert_eq!(ent27.headless, EntHeadless::SourceOnly);
    assert_eq!(
        ent27.start_url.as_str(),
        "https://cas.ent27.fr/login?selection=ATS_parent_eleve"
    );
    assert_eq!(ent27.parameter("selection"), Some("ATS_parent_eleve"));
    assert_eq!(ent27.parameter("service"), None, "the service is an object");
    assert!(ent27.parameters["service"].is_object());
    assert!(matches!(flow("ent-27"), Some(EntFlowSpec::Cas { .. })));
    assert_eq!(flow_kind("ent-27"), Some(EntFlowKind::Cas));
    assert_eq!(
        flow_kind("monlycee-idf"),
        Some(EntFlowKind::FormThenRedirect)
    );
    assert_eq!(flow_kind("enc-hauts-de-seine"), Some(EntFlowKind::Keycloak));
    assert_eq!(flow_kind("athena-val-doise"), Some(EntFlowKind::Oidc));
    assert_eq!(flow_kind("ent-77-portal"), Some(EntFlowKind::CookiesOnly));
    assert_eq!(flow_kind("au-college-84"), Some(EntFlowKind::Browser));
    assert_eq!(flow_kind("nope"), None);
    assert_eq!(flow("athena-val-doise"), None);
    assert!(super::route("nope").is_none());
    // Every flow kind has a route.
    let kinds: std::collections::BTreeSet<EntFlowKind> =
        routes.iter().map(|route| route.flow).collect();
    assert_eq!(
        kinds,
        [
            EntFlowKind::Cas,
            EntFlowKind::Keycloak,
            EntFlowKind::Oidc,
            EntFlowKind::FormThenRedirect,
            EntFlowKind::CookiesOnly,
            EntFlowKind::Browser,
        ]
        .into_iter()
        .collect()
    );
    // The flow kinds serialise as the catalogue spells them.
    assert_eq!(
        serde_json::to_string(&EntFlowKind::FormThenRedirect).unwrap(),
        "\"form-then-redirect\""
    );
    assert_eq!(
        serde_json::to_string(&EntHeadless::BrowserRequired).unwrap(),
        "\"required\""
    );
}

#[test]
fn detection_recognises_the_route_of_a_start_url() {
    let detect_at = |text: &str| detect(&Url::parse(text).unwrap()).map(|r| r.id.to_owned());
    assert_eq!(
        detect_at(
            "https://cas.arsene76.fr/login?selection=EDU_parent_eleve&service=https%3A%2F%2Fx"
        )
        .as_deref(),
        Some("arsene-76-educonnect")
    );
    assert_eq!(
        detect_at("https://cas.arsene76.fr/login?selection=ATS_parent_eleve").as_deref(),
        Some("arsene-76")
    );
    assert_eq!(
        detect_at("https://cas.monbureaunumerique.fr/login?selection=EDU&service=https://x")
            .as_deref(),
        Some("mon-bureau-numerique")
    );
    assert_eq!(
        detect_at("https://ent.netocentre.fr/cas/login?token=ce8ae867a0accc0b7577fcc340bb99f4&idpId=parentEleveEN-IdP").as_deref(),
        Some("netocentre-legacy")
    );
    assert_eq!(
        detect_at("https://ent.iledefrance.fr/auth/login").as_deref(),
        Some("monlycee-idf")
    );
    assert_eq!(
        detect_at(
            "https://hubeduconnect.index-education.net/EduConnect/cas/login?service=https://x"
        )
        .as_deref(),
        Some("hub-educonnect")
    );
    // The longest address wins over the national ÉduConnect page, whose
    // address is a prefix of every EduConnect URL.
    assert_eq!(
        detect_at("https://educonnect.education.gouv.fr/idp/profile/SAML2/Unsolicited/SSO?providerId=https%3A%2F%2Fenthdf.fr%2Fauth%2Fsaml%2Fmetadata%2Fidp.xml").as_deref(),
        Some("ent-hdf")
    );
    assert_eq!(
        detect_at(
            "https://educonnect.education.gouv.fr/idp/profile/SAML2/Redirect/SSO?SAMLRequest=x"
        )
        .as_deref(),
        Some("educonnect")
    );
    assert_eq!(
        detect_at("https://cas.kosmoseducation.com/login?selection=MUNICH-SKO_parent_eleve")
            .as_deref(),
        Some("lycee-jean-renoir-munich")
    );
    assert_eq!(
        detect_at("https://cas.kosmoseducation.com/login?service=https://x").as_deref(),
        Some("kosmos")
    );
    assert_eq!(detect_at("https://sso.unknown.fr/login").as_deref(), None);
    assert_eq!(
        detect_at("https://cas.ent27.fr/other").as_deref(),
        None,
        "the path must match"
    );
    assert_eq!(detect_at("https://ent.iledefrance.fr/").as_deref(), None);
}

// ---------------------------------------------------------------------------
// Failures and custom flows
// ---------------------------------------------------------------------------

#[tokio::test]
async fn a_flow_without_a_login_form_is_a_protocol_error() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "://cas.ent27.fr/login",
        MockReply::text("<h1>Maintenance</h1>"),
    );
    let error = login("ent-27", &*transport, &espace(), "a", "b")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Protocol(_)));
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "://cas.ent27.fr/login",
        MockReply::status(503).with_body("down"),
    );
    let error = login("ent-27", &*transport, &espace(), "a", "b")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Http { status: 503, .. }));
}

#[tokio::test]
async fn a_custom_flow_can_run_through_the_trait() {
    let spec = EntFlowSpec::Form {
        url: Url::parse("https://ent.example.fr/login").unwrap(),
        user_field: "login".into(),
        password_field: "password".into(),
    };
    let transport = new_transport();
    let page = r#"<form method="post" action="/do"><input type="hidden" name="csrf" value="t"><input name="login"><input name="password"></form>"#;
    route(
        &transport,
        Method::Get,
        "://ent.example.fr/login",
        MockReply::text(page),
    );
    route(
        &transport,
        Method::Post,
        "://ent.example.fr/do",
        MockReply::status(302).redirect(302, "https://ent.example.fr/home"),
    );
    route(
        &transport,
        Method::Get,
        "://ent.example.fr/home",
        MockReply::text("home"),
    );
    let step = spec.login(&*transport, &espace(), "u", "p").await.unwrap();
    assert!(matches!(step, EntStep::Done));
    assert_eq!(
        body_of(&transport.requests()[1]),
        "csrf=t&login=u&password=p"
    );
    // `login_from` starts at the page the instance handed over.
    let step = spec
        .login_from(
            &*transport,
            &Url::parse("https://ent.example.fr/login?service=s").unwrap(),
            &espace(),
            "u",
            "p",
        )
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    assert_eq!(
        transport.requests()[3].url.as_str(),
        "https://ent.example.fr/login?service=s"
    );
    assert_eq!(
        body_of(&transport.requests()[4]),
        "csrf=t&login=u&password=p"
    );
}
