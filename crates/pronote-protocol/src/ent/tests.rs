//! ENT flows replayed over a mock transport.
//!
//! The routes and their addresses come from the catalogue. Each fixture
//! installs the pages of one provider under the host and path the catalogue
//! names for it, so a fixture cannot answer a request meant for another host.

use super::*;
use crate::transport::{Method, MockReply, MockTransport, Request as HttpRequest};
use std::sync::Arc;

const ESPACE: &str = "https://inst.example.fr/pronote/mobile.eleve.html";

fn espace() -> Url {
    Url::parse(ESPACE).unwrap()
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
    MockReply::text("<body onload='try { Start ({h:\"77\", a:6, g:3, e:\"JETON\", f:\"CLEF\"}) }'>")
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
    let page = r#"<form class="cas__login-form" method="post" action="/login"><input name="username"><input name="password" type="password"></form>"#;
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
        Error::AuthFailed("the identity provider returned its login form".into())
    );
    assert!(instance_cookies(&transport).is_none());
}

#[tokio::test]
async fn interactive_issuer_routes_do_not_send_credentials_or_assertions() {
    let transport = new_transport();
    for spec in [
        EntFlowSpec::EduConnect {
            url: Url::parse("https://provider.example/login").unwrap(),
        },
        EntFlowSpec::HubEduConnect {
            url: Url::parse("https://hub.example/login").unwrap(),
        },
        EntFlowSpec::OpenEntNgEduConnect {
            provider_id: "https://portal.example/metadata".into(),
            login_url: Url::parse("https://portal.example/auth/login").unwrap(),
        },
        EntFlowSpec::Oze {
            url: Url::parse("https://legacy.example/login").unwrap(),
        },
        EntFlowSpec::Toutatice {
            portal: Url::parse("https://portal.example/").unwrap(),
        },
    ] {
        let result = spec
            .login(&*transport, &espace(), "user", "password")
            .await
            .unwrap();
        assert!(matches!(result, EntStep::Browser(_)));
    }
    assert_eq!(transport.request_count(), 0);
}

#[tokio::test]
async fn caller_cannot_replace_or_duplicate_the_configured_issuer_selection() {
    let transport = new_transport();
    let spec = flow("ent-27").unwrap();
    for query in ["selection=EDU", "selection=ATS_parent_eleve&selection=EDU"] {
        let target = Url::parse(&format!("https://cas.ent27.fr/login?{query}")).unwrap();
        let step = spec
            .login_from(&*transport, &target, &espace(), "user", "password")
            .await
            .unwrap();
        assert!(matches!(step, EntStep::Browser(_)));
    }
    assert_eq!(transport.request_count(), 0);
}

#[tokio::test]
async fn local_portal_credentials_require_a_current_post_form() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "://ent.iledefrance.fr/auth/login",
        MockReply::text(
            r#"<form method="post"><input name="email"><input name="password" type="password"></form>"#,
        ),
    );
    route(
        &transport,
        Method::Post,
        "://ent.iledefrance.fr/auth/login",
        MockReply::status(303).redirect(303, ESPACE),
    );
    route(&transport, Method::Get, ESPACE, espace_page());
    let step = login("monlycee-idf", &*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    assert_eq!(
        body_of(&posts(&transport)[0]),
        "email=eleve&password=secret"
    );
}

#[tokio::test]
async fn form_flow_fills_the_form_it_finds() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "://www.laclasse.com/sso/login",
        MockReply::text(
            r#"<form method="post" action="/sso/login"><input type="hidden" name="state" value="s1"><input type="hidden" name="service" value="https://x"><input name="username"><input name="password" type="password"><input type="hidden" name="keepconnected" value="false"></form>"#,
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
    assert!(matches!(step, EntStep::Browser(_)));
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
    let page = r#"<form method="post" action="/sso/login"><input name="username"><input name="password" type="password"></form>"#;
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
            <input type="hidden" name="session_code" value="s"><input name="username"><input name="password" type="password"><input type="hidden" name="credentialId" value=""></form>"#,
        ),
    );
    route(
        &transport,
        Method::Post,
        "://idp.example.fr/realms/mon-ent/login-actions/authenticate",
        MockReply::status(302)
            .redirect(302, ESPACE)
            .with_header("Set-Cookie", "KEYCLOAK_IDENTITY=k; Path=/"),
    );
    route(&transport, Method::Get, ESPACE, espace_page());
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
async fn explicit_issuer_accepts_the_live_service_url_and_legacy_id() {
    let transport = new_transport();
    let start = "https://cas.ent27.fr/login?selection=ATS_parent_eleve&service=https%3A%2F%2Finst.example.fr";
    let entry = espace().join("?fd=1").unwrap();
    route(
        &transport,
        Method::Get,
        entry.as_str(),
        MockReply::status(302).redirect(302, start),
    );
    cas_password_site(&transport, "cas.ent27.fr", "ATS_parent_eleve");
    let step = login_delegated_for("ent27", &*transport, &entry, "user", "password")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Done));
    assert_eq!(transport.requests()[1].url.as_str(), start);
    let known = super::route("e-lyco-portal").unwrap();
    let step = login("ent_elyco", &*transport, &espace(), "", "")
        .await
        .unwrap();
    assert!(
        matches!(step, EntStep::Browser(BrowserFlow::OpenInBrowser { url, .. }) if url == known.start_url)
    );
}

#[tokio::test]
async fn delegated_login_requires_an_issuer_choice_even_for_a_known_ent() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        ESPACE,
        MockReply::status(302)
            .redirect(302, "https://cas.ent27.fr/login?selection=ATS_parent_eleve"),
    );
    let step = login_delegated(&*transport, &espace(), "eleve", "secret")
        .await
        .unwrap();
    assert!(
        matches!(step, EntStep::Browser(BrowserFlow::OpenInBrowser { url, .. }) if url == espace())
    );
    assert_eq!(transport.request_count(), 1);
}

#[tokio::test]
async fn unfamiliar_documents_actions_and_methods_never_get_credentials() {
    let start = super::route("ent-27").unwrap().start_url.as_str();
    let form = |method, action| {
        MockReply::text(format!(
        "<form {method} action='{action}'><input name='username'><input name='password' type='password'></form>"
    ))
    };
    for response in [
        form("method='post'", "https://other.example/login"),
        form("method='post'", "http://cas.ent27.fr/login"),
        form("method='post'", "https://cas.ent27.fr:444/login"),
        form("method='get'", "/login"),
        form("", "/login"),
        form("method='post'", "/login").at(Url::parse("https://other.example/login").unwrap()),
        MockReply::status(302).redirect(302, "https://other.example/login"),
        MockReply::status(302).redirect(302, "https://cas.ent27.fr/unrecognized"),
    ] {
        let transport = new_transport();
        route(&transport, Method::Get, start, response);
        route(
            &transport,
            Method::Get,
            "/unrecognized",
            form("method='post'", "/login"),
        );
        let step = login("ent-27", &*transport, &espace(), "eleve", "secret")
            .await
            .unwrap();
        assert!(matches!(step, EntStep::Browser(_)));
        assert!(posts(&transport).is_empty());
        assert!(transport
            .requests()
            .iter()
            .all(|request| request.url.host_str() == Some("cas.ent27.fr")));
    }
}

#[tokio::test]
async fn delegated_login_ignores_location_on_error_status_and_rejects_http_catalogue() {
    let transport = new_transport();
    transport.push(MockReply::status(403).with_header("Location", "https://cas.ent27.fr/login"));
    assert!(matches!(
        login_delegated(&*transport, &espace(), "x", "y").await,
        Err(Error::Http { status: 403, .. })
    ));
    assert_eq!(
        login("extranet-colleges-somme", &*transport, &espace(), "x", "y")
            .await
            .unwrap_err(),
        Error::UnsafeDestination
    );
    assert_eq!(transport.request_count(), 1);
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
            assert_eq!(url, espace());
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
        MockReply::text("<body onload='Start ({h:\"5\",a:6,g:3,e:\"E\",f:\"F\"})'>"),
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
        assert!(flow(id).is_none());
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
async fn callback_requires_the_instance_space_and_complete_delegated_mode() {
    let EntStep::Browser(flow) = browser_step(espace(), Some(espace())) else {
        unreachable!()
    };
    assert!(flow.validate_callback(&espace()).is_ok());
    for bad in [
        "https://inst.example.fr:444/pronote/mobile.eleve.html",
        "https://inst.example.fr/pronote/mobile.eleve.html-extra",
        "https://inst.example.fr/pronote/mobile.parent.html",
        "http://inst.example.fr/pronote/mobile.eleve.html",
    ] {
        assert_eq!(
            flow.validate_callback(&Url::parse(bad).unwrap()),
            Err(Error::UnsafeDestination)
        );
    }
    for attributes in [
        "h:17,a:7,g:3,e:'x',f:'y'",
        "h:17,a:6,g:0,e:'x',f:'y'",
        "h:17,a:6,g:3,e:'x'",
        "h:17,a:6,e:'x',f:'y'",
    ] {
        let transport = new_transport();
        transport.push(MockReply::text(format!(
            r#"<body onload="Start({{{attributes}}})">"#
        )));
        assert!(matches!(
            login_delegated(&*transport, &espace(), "", "").await,
            Err(Error::Unsupported(_))
        ));
    }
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
async fn a_missing_login_form_needs_a_browser_but_http_errors_still_fail() {
    let transport = new_transport();
    route(
        &transport,
        Method::Get,
        "://cas.ent27.fr/login",
        MockReply::text("<h1>Maintenance</h1>"),
    );
    let step = login("ent-27", &*transport, &espace(), "a", "b")
        .await
        .unwrap();
    assert!(matches!(step, EntStep::Browser(_)));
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
    let page = r#"<form method="post" action="/do"><input type="hidden" name="csrf" value="t"><input name="login"><input name="password" type="password"></form>"#;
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
        MockReply::status(302).redirect(302, ESPACE),
    );
    route(&transport, Method::Get, ESPACE, espace_page());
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
