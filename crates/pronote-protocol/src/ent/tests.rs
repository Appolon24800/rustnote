//! ENT flows replayed over a mock transport.

use super::*;
use crate::transport::{Method, MockReply, MockTransport, Request as HttpRequest};
use std::sync::Arc;

const INSTANCE: &str = "https://inst.example.fr/pronote";
const ESPACE: &str = "https://inst.example.fr/pronote/mobile.eleve.html";

fn espace() -> Url {
    Url::parse(ESPACE).unwrap()
}

fn instance() -> Url {
    Url::parse(INSTANCE).unwrap()
}

fn new_transport() -> Arc<MockTransport> {
    Arc::new(MockTransport::new())
}

/// Answers every request whose method and URL fragment match. The fragment
/// is matched against the whole URL, so it names the host as well: a bare
/// path would also match another host that ends with the same letters.
fn route(transport: &MockTransport, method: Method, fragment: &str, reply: MockReply) {
    let fragment = fragment.to_owned();
    transport.route(
        move |request| request.method == method && request.url.as_str().contains(&fragment),
        move |_| reply.clone(),
    );
}

/// The instance's espace page, as an ENT hands back to it.
fn espace_page() -> MockReply {
    MockReply::text("<body onload='try { Start ({h:\"77\", a:3, e:\"JETON\", f:\"CLEF\"}) }'>")
        .with_header("Set-Cookie", "session=abc; Path=/pronote")
        .at(espace())
}

fn instance_cookies(transport: &MockTransport) -> Option<String> {
    transport.cookie_header(&instance())
}

/// The CAS of ENT 27: a password form at `/login`, which redirects to the
/// instance once the credentials are accepted.
fn transport_for_cas() -> Arc<MockTransport> {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "https://cas.ent27.fr/login",
        MockReply::text(
            r#"<form class="cas__login-form" method="post" action="/login?selection=ATS_parent_eleve">
                <input type="hidden" name="execution" value="e1s1"><input type="hidden" name="lt" value="LT-1">
                <input type="text" name="username" id="username"><input type="password" name="password" id="password">
                <input type="hidden" name="_eventId" value="submit"></form>"#,
        ),
    );
    route(
        &transport,
        Method::Post,
        "https://cas.ent27.fr/login",
        MockReply::status(302)
            .redirect(302, ESPACE)
            .with_header("Set-Cookie", "CASTGC=TGT-1; Path=/; Secure"),
    );
    route(
        &transport,
        Method::Get,
        "/pronote/mobile.eleve.html",
        espace_page(),
    );
    transport
}

/// EduConnect login page.
const EDUCONNECT_PAGE: &str = r#"<form id="fm" method="post" action="https://educonnect.education.gouv.fr/idp/j_security_check">
    <input type="hidden" name="conversation" value="c1">
    <input type="text" name="j_username"><input type="password" name="j_password">
    <button type="submit" name="_eventId_proceed" value="">Se connecter</button></form>"#;

/// Auto-submit form an identity provider answers with, towards `action`.
fn saml_form(field: &str, action: &str) -> String {
    format!(
        r#"<form method="post" action="{action}"><input type="hidden" name="{field}" value="PHNhbWw+"/><input type="hidden" name="RelayState" value="rs"></form>"#
    )
}

/// Installs the EduConnect steps: the login page and its SAML answer, which
/// redirects to the instance with a ticket.
fn educonnect_routes(transport: &MockTransport, cas_action: &str) {
    route(
        transport,
        Method::Get,
        "educonnect.education.gouv.fr/idp/",
        MockReply::text(EDUCONNECT_PAGE)
            .with_header("Set-Cookie", "JSESSIONID=edu-1; Path=/idp; Secure"),
    );
    route(
        transport,
        Method::Post,
        "/idp/j_security_check",
        MockReply::text(saml_form("SAMLResponse", cas_action))
            .with_header("Set-Cookie", "ECSESSION=ec-1; Path=/; Secure"),
    );
    route(
        transport,
        Method::Post,
        cas_action,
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

#[tokio::test]
async fn cas_flow_submits_the_login_form_and_keeps_the_cookies() {
    let transport = transport_for_cas();
    let step = login("ent27", &*transport, &espace(), "eleve.test", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let requests = transport.requests();
    assert_eq!(requests.len(), 3, "login page, submission, instance page");
    assert!(requests[0]
        .url
        .as_str()
        .starts_with("https://cas.ent27.fr/login?selection=ATS_parent_eleve"));
    assert_eq!(requests[1].method, Method::Post);
    let body = String::from_utf8(requests[1].body.clone()).unwrap();
    assert_eq!(
        body,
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
    transport
        .request(HttpRequest::get(espace()))
        .await
        .unwrap();
    assert_eq!(
        transport.requests()[3].header("Cookie"),
        Some("session=abc")
    );
}

#[tokio::test]
async fn cas_flow_reports_refused_credentials() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "https://cas.ent27.fr/login",
        MockReply::text(
            r#"<form class="cas__login-form" method="post" action="/login"><input name="username"><input name="password"></form>"#,
        ),
    );
    route(
        &transport,
        Method::Post,
        "https://cas.ent27.fr/login",
        MockReply::text(
            r#"<div class="errors">Identifiant ou mot de passe incorrect</div><form class="cas__login-form" method="post" action="/login"><input name="username"><input name="password"></form>"#,
        ),
    );
    let error = login("ent27", &*transport, &espace(), "x", "y")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::AuthFailed(_)));
    assert!(instance_cookies(&transport).is_none());
}

#[tokio::test]
async fn cas_educonnect_flow_posts_the_saml_request_then_the_credentials() {
    // Val-de-Marne's CAS answers `/login?selection=EDU_parent_eleve` with a
    // SAML request for EduConnect and consumes the assertion on its own host.
    let cas_action = "https://cas.moncollege.valdemarne.fr/saml/SAMLAssertionConsumer";
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "https://cas.moncollege.valdemarne.fr/login",
        MockReply::text(saml_form(
            "SAMLRequest",
            "https://educonnect.education.gouv.fr/idp/profile/SAML2/POST/SSO",
        ))
        .with_header("Set-Cookie", "CASSESSION=cas-1; Path=/cas"),
    );
    route(
        &transport,
        Method::Post,
        "/idp/profile/SAML2/POST/SSO",
        MockReply::status(302).redirect(
            302,
            "https://educonnect.education.gouv.fr/idp/login?conversation=c1",
        ),
    );
    educonnect_routes(&transport, cas_action);
    let step = login(
        "val_de_marne",
        &*transport,
        &espace(),
        "parent.test",
        "secret",
    )
    .await
    .unwrap();
    assert!(matches!(step, EntStep::Done));
    let requests = transport.requests();
    let posts: Vec<&HttpRequest> = requests
        .iter()
        .filter(|r| r.method == Method::Post)
        .collect();
    assert_eq!(posts.len(), 3, "SAMLRequest, credentials, SAMLResponse");
    let saml_request = String::from_utf8(posts[0].body.clone()).unwrap();
    assert!(
        saml_request.starts_with("SAMLRequest=PHNhbWw%2B&RelayState=rs"),
        "{saml_request}"
    );
    assert!(posts[0]
        .url
        .as_str()
        .contains("educonnect.education.gouv.fr/idp/profile/SAML2/POST/SSO"));
    let credentials = String::from_utf8(posts[1].body.clone()).unwrap();
    // The submit control `_eventId_proceed` is a button in the page, so the
    // flow adds it with an empty value, as the browser would.
    assert_eq!(
        credentials,
        "conversation=c1&j_username=parent.test&j_password=secret&_eventId_proceed="
    );
    // The session cookie EduConnect set with its login page goes back with
    // the credentials.
    assert!(posts[1].url.as_str().contains("/idp/j_security_check"));
    assert_eq!(posts[1].header("Cookie"), Some("JSESSIONID=edu-1"));
    let saml_response = String::from_utf8(posts[2].body.clone()).unwrap();
    assert!(saml_response.starts_with("SAMLResponse="));
    assert_eq!(posts[2].url.as_str(), cas_action);
    // EduConnect's cookies stay on EduConnect's host: the CAS receives none.
    assert_eq!(posts[2].header("Cookie"), None);
    assert!(transport
        .cookie_header(&Url::parse("https://educonnect.education.gouv.fr/idp/x").unwrap())
        .unwrap()
        .contains("ECSESSION=ec-1"));
    assert_eq!(instance_cookies(&transport).as_deref(), Some("session=abc"));
}

#[tokio::test]
async fn cas_educonnect_flow_without_a_saml_request_follows_the_redirect() {
    let cas_action = "https://ent.netocentre.fr/cas/login";
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "ent.netocentre.fr/cas/login",
        MockReply::status(302).redirect(
            302,
            "https://educonnect.education.gouv.fr/idp/login?conversation=c1",
        ),
    );
    educonnect_routes(&transport, cas_action);
    let step = login(
        "ac_orleans_tours",
        &*transport,
        &espace(),
        "parent.test",
        "secret",
    )
    .await
    .unwrap();
    assert!(matches!(step, EntStep::Done));
    let requests = transport.requests();
    assert_eq!(requests[0].url.as_str(), "https://ent.netocentre.fr/cas/login?token=ce8ae867a0accc0b7577fcc340bb99f4&idpId=parentEleveEN-IdP");
    assert_eq!(
        requests.iter().filter(|r| r.method == Method::Post).count(),
        2,
        "credentials and SAML answer only"
    );
}

#[tokio::test]
async fn educonnect_refusal_is_reported() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "https://cas.moncollege.valdemarne.fr/login",
        MockReply::text(saml_form(
            "SAMLRequest",
            "https://educonnect.education.gouv.fr/idp/profile/SAML2/POST/SSO",
        )),
    );
    route(
        &transport,
        Method::Post,
        "/idp/profile/SAML2/POST/SSO",
        MockReply::status(302).redirect(
            302,
            "https://educonnect.education.gouv.fr/idp/login?conversation=c1",
        ),
    );
    route(
        &transport,
        Method::Get,
        "educonnect.education.gouv.fr/idp/",
        MockReply::text(EDUCONNECT_PAGE),
    );
    route(
        &transport,
        Method::Post,
        "/idp/j_security_check",
        MockReply::text(format!("<p class=\"error\">Échec</p>{EDUCONNECT_PAGE}")),
    );
    let error = login(
        "val_de_marne",
        &*transport,
        &espace(),
        "parent.test",
        "wrong",
    )
    .await
    .unwrap_err();
    assert!(matches!(error, Error::AuthFailed(_)));
}

#[tokio::test]
async fn open_ent_ng_flow_posts_email_and_password() {
    let transport = new_transport();
    route(
        &transport,
        Method::Post,
        "ent.iledefrance.fr/auth/login",
        MockReply::status(302)
            .redirect(302, "https://ent.iledefrance.fr/")
            .with_header("Set-Cookie", "ENT_SESSION=ent-1; Path=/"),
    );
    route(
        &transport,
        Method::Get,
        "ent.iledefrance.fr/",
        MockReply::text("<h1>Bienvenue</h1>")
            .at(Url::parse("https://ent.iledefrance.fr/").unwrap()),
    );
    let step = login("ile_de_france", &*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let requests = transport.requests();
    assert_eq!(requests[0].method, Method::Post);
    assert_eq!(
        String::from_utf8(requests[0].body.clone()).unwrap(),
        "email=eleve&password=secret"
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
        "ent.iledefrance.fr/auth/login",
        MockReply::status(302).redirect(302, "https://ent.iledefrance.fr/auth/login#invalid"),
    );
    route(
        &transport,
        Method::Get,
        "ent.iledefrance.fr/auth/login",
        MockReply::text("login"),
    );
    let error = login("ile_de_france", &*transport, &espace(), "eleve", "wrong")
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
        "educonnect.education.gouv.fr/idp/profile/SAML2/Unsolicited/SSO",
        MockReply::text(EDUCONNECT_PAGE),
    );
    route(
        &transport,
        Method::Post,
        "/idp/j_security_check",
        MockReply::text(EDUCONNECT_PAGE),
    );
    route(
        &transport,
        Method::Post,
        "enthdf.fr/auth/login",
        MockReply::status(302).redirect(302, "https://enthdf.fr/"),
    );
    route(
        &transport,
        Method::Get,
        "enthdf.fr/",
        MockReply::text("ok").at(Url::parse("https://enthdf.fr/").unwrap()),
    );
    let step = login("ent_hdf", &*transport, &espace(), "eleve", "secret")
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
    assert_eq!(
        ent_login.url.as_str(),
        "https://enthdf.fr/auth/login"
    );
    assert_eq!(
        String::from_utf8(ent_login.body.clone()).unwrap(),
        "email=eleve&password=secret"
    );
    assert_eq!(requests.last().unwrap().method, Method::Get);
}

#[tokio::test]
async fn wayf_flow_selects_educonnect() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "cas3.e-lyco.fr/discovery/WAYF",
        MockReply::text(saml_form(
            "SAMLRequest",
            "https://educonnect.education.gouv.fr/idp/profile/SAML2/POST/SSO",
        )),
    );
    route(
        &transport,
        Method::Post,
        "/idp/profile/SAML2/POST/SSO",
        MockReply::status(302).redirect(
            302,
            "https://educonnect.education.gouv.fr/idp/login?conversation=c1",
        ),
    );
    educonnect_routes(
        &transport,
        "https://cas3.e-lyco.fr/Shibboleth.sso/SAML2/POST",
    );
    let step = login("ent_elyco", &*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let url = transport.requests()[0].url.clone();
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
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "hubeduconnect.index-education.net/EduConnect/cas/login",
        MockReply::text(saml_form(
            "SAMLRequest",
            "https://educonnect.education.gouv.fr/idp/profile/SAML2/POST/SSO",
        )),
    );
    route(
        &transport,
        Method::Post,
        "/idp/profile/SAML2/POST/SSO",
        MockReply::status(302).redirect(
            302,
            "https://educonnect.education.gouv.fr/idp/login?conversation=c1",
        ),
    );
    educonnect_routes(
        &transport,
        "https://hubeduconnect.index-education.net/EduConnect/cas/login?service=x",
    );
    let step = login("bordeaux", &*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let first = transport.requests()[0].url.clone();
    assert_eq!(first.path(), "/EduConnect/cas/login");
    assert_eq!(
        first.host_str(),
        Some("hubeduconnect.index-education.net")
    );
    // The service travels encoded as one query value, as the CAS protocol asks.
    let service: Vec<(String, String)> = first
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    assert_eq!(service, [("service".to_owned(), ESPACE.to_owned())]);
}

#[tokio::test]
async fn hub_educonnect_reports_an_untrusted_instance() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "hubeduconnect.index-education.net/EduConnect/cas/login",
        MockReply::text("<label id=\"zone_msgDetail\">L'url de service est vide</label>"),
    );
    let error = login("bordeaux", &*transport, &espace(), "eleve", "secret")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Unsupported(_)));
}

#[tokio::test]
async fn simple_auth_flow_fills_the_form_it_finds() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "atrium-sud.fr/connexion/login",
        MockReply::text(
            r#"<form id="fm1" method="post" action="/connexion/login"><input type="hidden" name="csrf" value="t"><input name="username"><input name="password"></form>"#,
        ),
    );
    route(
        &transport,
        Method::Post,
        "atrium-sud.fr/connexion/login",
        MockReply::status(302)
            .redirect(302, "https://www.atrium-sud.fr/")
            .with_header("Set-Cookie", "ATRIUM=a; Path=/"),
    );
    route(
        &transport,
        Method::Get,
        "atrium-sud.fr/",
        MockReply::text("accueil").at(Url::parse("https://www.atrium-sud.fr/").unwrap()),
    );
    let step = login("atrium_sud", &*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let body = String::from_utf8(transport.requests()[1].body.clone()).unwrap();
    assert_eq!(body, "csrf=t&username=eleve&password=secret");
    assert!(
        instance_cookies(&transport).is_none(),
        "this provider sets no instance cookie by itself"
    );
}

#[tokio::test]
async fn simple_auth_flow_reports_the_login_form_shown_again() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "atrium-sud.fr/connexion/login",
        MockReply::text(
            r#"<form id="fm1" method="post" action="/connexion/login"><input name="username"><input name="password"></form>"#,
        ),
    );
    route(
        &transport,
        Method::Post,
        "atrium-sud.fr/connexion/login",
        MockReply::text(
            r#"<form id="fm1" method="post" action="/connexion/login"><input name="username"><input name="password"></form>"#,
        ),
    );
    let error = login("atrium_sud", &*transport, &espace(), "eleve", "wrong")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::AuthFailed(_)));
}

#[tokio::test]
async fn oze_flow_opens_the_pronote_entry_of_the_account() {
    let transport = new_transport();
    // The portal root is matched exactly: a fragment would also match the
    // proxy entry and the API host below.
    let root = "https://oze.example.fr/";
    transport.route(
        move |request| request.method == Method::Get && request.url.as_str() == root,
        |_| {
            MockReply::text(
                r#"<form id="kc-form-login" method="post" action="https://oze.example.fr/auth/realms/oze/login-actions/authenticate?session_code=s">
            <input type="hidden" name="session_code" value="s"><input name="username"><input name="password"><input type="hidden" name="credentialId" value=""></form>"#,
            )
        },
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
    // The API lives on another host: the fragments name the scheme so that
    // they cannot match the portal's host as well.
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
        "/cas/proxySSO/",
        MockReply::status(302).redirect(302, ESPACE),
    );
    route(
        &transport,
        Method::Get,
        "/pronote/mobile.eleve.html",
        espace_page(),
    );
    let spec = EntFlowSpec::Oze {
        url: "https://oze.example.fr/".into(),
    };
    let step = spec
        .login(&*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let requests = transport.requests();
    let credentials = String::from_utf8(requests[1].body.clone()).unwrap();
    assert!(
        credentials.contains("username=eleve%40oze.example.fr"),
        "{credentials}"
    );
    assert!(credentials.contains("password=secret"));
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
    assert!(requests
        .iter()
        .any(|r| r
            .url
            .as_str()
            .starts_with("https://oze.example.fr/cas/proxySSO/AB")));
    assert_eq!(instance_cookies(&transport).as_deref(), Some("session=abc"));
}

#[tokio::test]
async fn oze_flow_reports_a_refusal() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "oze.example.fr/",
        MockReply::text(
            r#"<form id="kc-form-login" method="post" action="/login"><input name="username"><input name="password"></form>"#,
        ),
    );
    route(
        &transport,
        Method::Post,
        "/login",
        MockReply::text(r#"<div id="auth_form">Invalid</div>"#),
    );
    let spec = EntFlowSpec::Oze {
        url: "https://oze.example.fr/".into(),
    };
    let error = spec
        .login(&*transport, &espace(), "eleve", "wrong")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::AuthFailed(_)));
}

#[tokio::test]
async fn toutatice_flow_binds_the_educonnect_session() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "toutatice.fr/portail/auth/MonEspace",
        MockReply::text(
            r#"<form method="post" action="https://www.toutatice.fr/wayf/Ctrl"><input type="hidden" name="entityID" value="https://educonnect.education.gouv.fr/idp"><input type="hidden" name="return" value="https://www.toutatice.fr/Shibboleth.sso/Login"><input type="hidden" name="_saml_idp" value="educonnect"></form>"#,
        ),
    );
    route(
        &transport,
        Method::Post,
        "toutatice.fr/wayf/Ctrl",
        MockReply::status(302).redirect(
            302,
            "https://educonnect.education.gouv.fr/idp/login?conversation=c1",
        ),
    );
    route(
        &transport,
        Method::Get,
        "educonnect.education.gouv.fr/idp/",
        MockReply::text(EDUCONNECT_PAGE),
    );
    route(
        &transport,
        Method::Post,
        "/idp/j_security_check",
        MockReply::text(saml_form(
            "SAMLResponse",
            "https://www.toutatice.fr/idp/profile/SAML2/POST/SSO",
        )),
    );
    // The session cookie of Toutatice's own identity provider is set by
    // Toutatice, when it consumes EduConnect's assertion; EduConnect's cookies
    // stay on EduConnect's host.
    route(
        &transport,
        Method::Post,
        "://www.toutatice.fr/idp/profile/SAML2/POST/SSO",
        MockReply::status(302)
            .redirect(
                302,
                "https://www.toutatice.fr/portail?execution=e1s1",
            )
            .with_header("Set-Cookie", "IDP_JSESSIONID=tout-1; Path=/idp; Secure"),
    );
    route(
        &transport,
        Method::Get,
        "portail?execution=",
        MockReply::text("portail"),
    );
    route(
        &transport,
        Method::Get,
        "toutatice.fr/idp/Authn/RemoteUser",
        MockReply::status(200)
            .with_header("Content-Type", "application/xml")
            .with_body("<resultat><conversation>c-remote</conversation><uidInSession>uid-7</uidInSession></resultat>"),
    );
    let step = login("toutatice", &*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let requests = transport.requests();
    let wayf_body = String::from_utf8(requests[1].body.clone()).unwrap();
    assert!(
        wayf_body.contains("entityID=https%3A%2F%2Feduconnect.education.gouv.fr%2Fidp")
            && wayf_body.contains("_saml_idp=educonnect")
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
    let second = remote[1].url.as_str();
    assert!(
        second.contains("conversation=c-remote") && second.contains("uidInSession=uid-7"),
        "{second}"
    );
}

#[tokio::test]
async fn oidc_flow_submits_the_authorization_endpoint_login_form() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "idp.example.fr/realms/mon-ent/protocol/openid-connect/auth",
        MockReply::text(
            r#"<form id="kc-form-login" method="post" action="https://idp.example.fr/realms/mon-ent/login-actions/authenticate?session_code=s&client_id=pronote">
            <input type="hidden" name="session_code" value="s"><input name="username"><input name="password"><input type="hidden" name="credentialId" value=""></form>"#,
        ),
    );
    route(
        &transport,
        Method::Post,
        "/login-actions/authenticate",
        MockReply::status(302)
            .redirect(302, "https://inst.example.fr/pronote/?code=abc&state=st")
            .with_header("Set-Cookie", "KEYCLOAK_IDENTITY=k; Path=/"),
    );
    route(
        &transport,
        Method::Get,
        "inst.example.fr/pronote/?code=",
        MockReply::text("hand-off")
            .at(Url::parse("https://inst.example.fr/pronote/?code=abc&state=st").unwrap()),
    );
    let start = Url::parse("https://idp.example.fr/realms/mon-ent/protocol/openid-connect/auth?client_id=pronote&response_type=code&redirect_uri=https%3A%2F%2Finst.example.fr").unwrap();
    let step = login_at(&*transport, start, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    let credentials = String::from_utf8(transport.requests()[1].body.clone()).unwrap();
    assert_eq!(
        credentials,
        "session_code=s&credentialId=&username=eleve&password=secret"
    );
    assert!(flows::looks_like_oidc(
        &Url::parse("https://x.fr/realms/a/protocol/openid-connect/auth").unwrap()
    ));
    assert!(flows::looks_like_oidc(
        &Url::parse("https://x.fr/oauth2/authorize?client_id=c").unwrap()
    ));
    assert!(!flows::looks_like_oidc(
        &Url::parse("https://x.fr/cas/login").unwrap()
    ));
}

#[tokio::test]
async fn oidc_flow_reports_a_refusal() {
    let transport = new_transport();
    let page =
        r#"<form method="post" action="/login"><input name="email"><input name="password"></form>"#;
    route(
        &transport,
        Method::Get,
        "idp.example.fr/authorize",
        MockReply::text(page),
    );
    route(&transport, Method::Post, "/login", MockReply::text(page));
    let start =
        Url::parse("https://idp.example.fr/authorize?client_id=c&response_type=code").unwrap();
    let error = login_at(&*transport, start, &espace(), "eleve", "wrong")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::AuthFailed(_)));
}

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
        "https://cas.ent27.fr/login",
        MockReply::text(
            r#"<form class="cas__login-form" method="post" action="/login?selection=ATS_parent_eleve"><input name="username"><input name="password"></form>"#,
        ),
    );
    route(
        &transport,
        Method::Post,
        "https://cas.ent27.fr/login",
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
    assert_eq!(requests[0].follow_redirects, false);
    assert_eq!(requests[0].header("Cookie"), None);
    assert_eq!(
        String::from_utf8(requests[2].body.clone()).unwrap(),
        "username=eleve.test&password=secret"
    );
    assert_eq!(instance_cookies(&transport).as_deref(), Some("session=abc"));
}

#[tokio::test]
async fn delegated_login_answers_a_browser_step_for_an_unknown_ent() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "inst.example.fr/pronote/mobile.eleve.html",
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
    // An instance that already knows the browser needs nothing.
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "/pronote/mobile.eleve.html",
        MockReply::text("<body onload='Start ({h:\"5\",a:3,e:\"E\",f:\"F\"})'>"),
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
        MockReply::text("<body onload='Start ({h:\"5\",a:3})'>"),
    );
    let error = login_delegated(&*transport, &espace(), "a", "b")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Unsupported(_)));
}

#[test]
fn the_provider_table_is_sorted_unique_and_complete() {
    let providers = providers();
    assert!(providers.len() >= 40, "{} providers", providers.len());
    let mut names: Vec<&str> = providers.iter().map(|p| p.name.as_str()).collect();
    let sorted = names.clone();
    names.sort();
    assert_eq!(names, sorted);
    let ids: Vec<&str> = providers.iter().map(|p| p.id.as_str()).collect();
    let unique: std::collections::BTreeSet<&str> = ids.iter().copied().collect();
    assert_eq!(ids.len(), unique.len());
    for provider in providers {
        assert!(!provider.url.is_empty(), "{} has no URL", provider.id);
        assert!(
            Url::parse(&provider.url).is_ok(),
            "{} has a bad URL",
            provider.id
        );
        assert!(flow(&provider.id).is_some());
    }
    // Every family of the reference list has a provider.
    let kinds: std::collections::BTreeSet<EntFlowKind> =
        ids.iter().filter_map(|id| flow_kind(id)).collect();
    for kind in [
        EntFlowKind::Cas,
        EntFlowKind::CasEduConnect,
        EntFlowKind::OpenEntNg,
        EntFlowKind::OpenEntNgEduConnect,
        EntFlowKind::Wayf,
        EntFlowKind::HubEduConnect,
        EntFlowKind::SimpleAuth,
        EntFlowKind::Toutatice,
        EntFlowKind::Browser,
    ] {
        assert!(kinds.contains(&kind), "{kind:?} missing");
    }
    assert_eq!(
        flow_kind("monbureaunumerique"),
        Some(EntFlowKind::CasEduConnect)
    );
    assert_eq!(flow_kind("ile_de_france"), Some(EntFlowKind::OpenEntNg));
    assert_eq!(flow_kind("ent_elyco"), Some(EntFlowKind::Wayf));
    assert_eq!(flow_kind("bordeaux"), Some(EntFlowKind::HubEduConnect));
    assert_eq!(flow_kind("toutatice"), Some(EntFlowKind::Toutatice));
    assert_eq!(flow_kind("enc_hauts_de_seine"), Some(EntFlowKind::Browser));
    assert_eq!(
        provider_by_id("val_doise").unwrap().url,
        "https://cas.moncollege.valdoise.fr/login?selection=eleveparent"
    );
    assert!(provider_by_id("nope").is_none());
    assert_eq!(flow_kind("nope"), None);
}

#[tokio::test]
async fn browser_only_providers_answer_a_browser_step() {
    let step = login("enc_hauts_de_seine", &*new_transport(), &espace(), "a", "b")
        .await
        .unwrap();
    match step {
        EntStep::Browser(BrowserFlow::OpenInBrowser {
            url, redirect_url, ..
        }) => {
            assert_eq!(url.as_str(), "https://enc.hauts-de-seine.fr/");
            assert_eq!(redirect_url, Some(espace()));
        }
        EntStep::Done => panic!("a browser is needed"),
    }
    let error = login("nope", &*new_transport(), &espace(), "a", "b")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Unsupported(_)));
}

#[test]
fn detection_recognises_the_provider_of_a_start_url() {
    let detect_at = |text: &str| detect(&Url::parse(text).unwrap()).map(|p| p.id.to_owned());
    assert_eq!(
        detect_at(
            "https://cas.arsene76.fr/login?selection=EDU_parent_eleve&service=https%3A%2F%2Fx"
        )
        .as_deref(),
        Some("arsene76_educonnect")
    );
    assert_eq!(
        detect_at("https://cas.arsene76.fr/login?selection=ATS_parent_eleve").as_deref(),
        Some("arsene76")
    );
    assert_eq!(
        detect_at("https://cas.monbureaunumerique.fr/login?selection=EDU&service=https://x")
            .as_deref(),
        Some("monbureaunumerique")
    );
    assert_eq!(detect_at("https://ent.netocentre.fr/cas/login?token=ce8ae867a0accc0b7577fcc340bb99f4&idpId=parentEleveEN-IdP").as_deref(), Some("ac_orleans_tours"));
    assert_eq!(
        detect_at("https://ent.iledefrance.fr/auth/login").as_deref(),
        Some("ile_de_france")
    );
    assert_eq!(
        detect_at(
            "https://hubeduconnect.index-education.net/EduConnect/cas/login?service=https://x"
        )
        .as_deref(),
        Some("bordeaux")
    );
    assert_eq!(detect_at("https://sso.unknown.fr/login").as_deref(), None);
    assert_eq!(
        detect_at("https://cas.ent27.fr/other").as_deref(),
        None,
        "the path must match"
    );
}

#[tokio::test]
async fn a_flow_without_a_login_form_is_a_protocol_error() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "https://cas.ent27.fr/login",
        MockReply::text("<h1>Maintenance</h1>"),
    );
    let error = login("ent27", &*transport, &espace(), "a", "b")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Protocol(_)));
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "https://cas.ent27.fr/login",
        MockReply::status(503).with_body("down"),
    );
    let error = login("ent27", &*transport, &espace(), "a", "b")
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Http { status: 503, .. }));
}

#[tokio::test]
async fn a_custom_flow_can_run_through_the_trait() {
    let spec = EntFlowSpec::SimpleAuth {
        url: "https://ent.example.fr/login".into(),
        form_attribute: Some(("id".into(), "login-form".into())),
    };
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "ent.example.fr/login",
        MockReply::text(
            r#"<form id="login-form" method="post" action="/do"><input name="username"><input name="password"></form>"#,
        ),
    );
    route(
        &transport,
        Method::Post,
        "/do",
        MockReply::status(302).redirect(302, "https://ent.example.fr/home"),
    );
    route(&transport, Method::Get, "/home", MockReply::text("home"));
    let step = spec.login(&*transport, &espace(), "u", "p").await.unwrap();
    assert!(matches!(step, EntStep::Done));
    let body = String::from_utf8(transport.requests()[1].body.clone()).unwrap();
    assert_eq!(body, "username=u&password=p");
    // The default `login_from` ignores the start URL.
    let step = spec
        .login_from(&*transport, &espace(), &espace(), "u", "p")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
}
