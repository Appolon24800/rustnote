use std::{
    sync::{Arc, RwLock},
    time::Duration,
};

use anyhow::{bail, Result};
use async_trait::async_trait;
use pronote_core::{
    accounts::{Account, Credential},
    api::SessionApi,
};
use pronote_protocol::{
    discovery, transport, Error, InstanceInfo, Method, Response, Session, SessionConfig, Space,
    Transport,
};
use reqwest::{
    cookie::{CookieStore, Jar},
    header::HeaderValue,
    redirect::Policy,
    Client,
};
use serde_json::Value;
use url::Url;

const USER_AGENT: &str = concat!("Rustnote/", env!("CARGO_PKG_VERSION"));

pub async fn connect(account: &Account, credential: &Credential) -> Result<(SessionApi, String)> {
    let transport: Arc<dyn Transport> = Arc::new(Http::new()?);
    connect_with_transport(account, credential, transport).await
}

async fn connect_with_transport(
    account: &Account,
    credential: &Credential,
    transport: Arc<dyn Transport>,
) -> Result<(SessionApi, String)> {
    if !matches!(credential, Credential::Password(_)) {
        bail!(Error::Unsupported(
            "mobile token enrollment and replacement in the CLI".into()
        ));
    }
    let root = account.root_url()?;
    let discovery_url = discovery::info_url(&root)?;
    let response = transport
        .request(transport::Request::get(discovery_url))
        .await?;
    if !(200..300).contains(&response.status) || response.final_url.origin() != root.origin() {
        bail!(Error::Unsupported(
            "PRONOTE mobile discovery at this address".into()
        ));
    }
    let metadata: Value = serde_json::from_slice(
        response
            .body
            .strip_prefix(b"\xef\xbb\xbf")
            .unwrap_or(&response.body),
    )?;
    let url = mobile_page(
        &root,
        account.space,
        &discovery::parse_instance_info(&metadata)?,
    )?;
    let mut session = Session::open(SessionConfig {
        url,
        space: account.space,
        mobile: true,
        user_agent: USER_AGENT.into(),
        accept_language: "fr-FR,fr;q=0.9".into(),
        transport,
    })
    .await?;
    let auth = match session
        .login(&account.protocol_credentials(credential))
        .await
    {
        Err(Error::PinRequired) => bail!(Error::Unsupported("account PIN continuation".into())),
        result => result?,
    };
    if auth.needs_pin {
        bail!(Error::Unsupported("account PIN continuation".into()));
    }
    Ok((SessionApi::new(session, account.space), auth.label))
}

fn mobile_page(root: &Url, space: Space, metadata: &InstanceInfo) -> Result<Url, Error> {
    let mut spaces = metadata
        .spaces
        .iter()
        .filter(|entry| entry.genre == space.mobile_genre());
    let entry = spaces
        .next()
        .filter(|_| spaces.next().is_none())
        .ok_or_else(|| Error::Unsupported("requested mobile space is not advertised".into()))?;
    let mut url = root
        .join(&entry.page)
        .ok()
        .filter(|url| {
            url.origin() == root.origin() && url.username().is_empty() && url.password().is_none()
        })
        .ok_or_else(|| Error::Unsupported("delegated or invalid mobile sign-in page".into()))?;
    if metadata.raw["CAS"]["actif"].as_bool() == Some(true) || entry.delegated {
        return Err(Error::Unsupported("ENT or CAS sign-in".into()));
    }
    url.set_fragment(None);
    url.set_query(None);
    Ok(url)
}

#[derive(Default)]
struct Cookies(RwLock<Jar>);

impl CookieStore for Cookies {
    fn set_cookies(&self, headers: &mut dyn Iterator<Item = &HeaderValue>, url: &Url) {
        if let Ok(jar) = self.0.read() {
            jar.set_cookies(headers, url);
        }
    }

    fn cookies(&self, url: &Url) -> Option<HeaderValue> {
        self.0.read().ok()?.cookies(url)
    }
}

struct Http {
    following: Client,
    direct: Client,
    cookies: Arc<Cookies>,
}

impl Http {
    fn new() -> Result<Self> {
        let cookies = Arc::new(Cookies::default());
        let client = |policy| {
            Client::builder()
                .user_agent(USER_AGENT)
                .timeout(Duration::from_secs(30))
                .redirect(policy)
                .cookie_provider(cookies.clone())
                .build()
        };
        Ok(Self {
            following: client(Policy::limited(10))?,
            direct: client(Policy::none())?,
            cookies,
        })
    }
}

#[async_trait]
impl Transport for Http {
    async fn request(&self, request: transport::Request) -> pronote_protocol::Result<Response> {
        let client = if request.follow_redirects {
            &self.following
        } else {
            &self.direct
        };
        let mut builder = match request.method {
            Method::Get => client.get(request.url),
            Method::Post => client.post(request.url).body(request.body),
        };
        for (name, value) in request.headers {
            builder = builder.header(name, value);
        }
        let response = builder.send().await.map_err(network_error)?;
        let status = response.status().as_u16();
        let final_url = response.url().clone();
        let headers = response
            .headers()
            .iter()
            .filter_map(|(name, value)| {
                Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
            })
            .collect();
        let body = response.bytes().await.map_err(network_error)?.to_vec();
        Ok(Response {
            status,
            headers,
            body,
            final_url,
        })
    }

    fn cookie_header(&self, url: &Url) -> Option<String> {
        self.cookies.cookies(url)?.to_str().ok().map(str::to_owned)
    }

    fn set_cookie(&self, url: &Url, name: &str, value: &str) {
        if let Ok(jar) = self.cookies.0.read() {
            jar.add_cookie_str(&format!("{name}={value}"), url);
        }
    }

    fn clear_cookies(&self) {
        if let Ok(mut jar) = self.cookies.0.write() {
            *jar = Jar::default();
        }
    }
}

fn network_error(error: reqwest::Error) -> Error {
    Error::Transport(error.without_url().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pronote_core::{api::PronoteApi, parse, repository::Repository};
    use pronote_store::SqliteCache;
    use serde_json::json;
    use std::sync::Mutex;

    struct Observed {
        http: Http,
        requests: Mutex<Vec<(String, Value)>>,
    }

    #[test]
    fn resolves_advertised_page_and_rejects_delegated_sign_in() {
        let root = Url::parse("https://school.invalid/pronote/").unwrap();
        let mut document = json!({"CAS": {"actif": false}, "espaces": [
            {"nom": "Student", "genreEspace": 6, "URL": "student-custom.html"},
            {"nom": "Parent", "genreEspace": 7, "URL": "https://sso.invalid/start"}
        ]});
        let metadata = discovery::parse_instance_info(&document).unwrap();
        assert_eq!(
            mobile_page(&root, Space::Student, &metadata)
                .unwrap()
                .as_str(),
            "https://school.invalid/pronote/student-custom.html"
        );
        assert!(matches!(
            mobile_page(&root, Space::Parent, &metadata),
            Err(Error::Unsupported(_))
        ));
        document["CAS"]["actif"] = json!(true);
        let metadata = discovery::parse_instance_info(&document).unwrap();
        assert!(matches!(
            mobile_page(&root, Space::Student, &metadata),
            Err(Error::Unsupported(_))
        ));
    }

    #[async_trait]
    impl Transport for Observed {
        async fn request(&self, request: transport::Request) -> pronote_protocol::Result<Response> {
            if let Ok(value) = serde_json::from_slice::<Value>(&request.body) {
                if let Some(function @ ("ParametresUtilisateur" | "PageAccueil")) =
                    value["id"].as_str()
                {
                    self.requests
                        .lock()
                        .unwrap()
                        .push((function.into(), value["dataSec"].clone()));
                }
            }
            self.http.request(request).await
        }

        fn cookie_header(&self, url: &Url) -> Option<String> {
            self.http.cookie_header(url)
        }

        fn set_cookie(&self, url: &Url, name: &str, value: &str) {
            self.http.set_cookie(url, name, value);
        }

        fn clear_cookies(&self) {
            self.http.clear_cookies();
        }
    }

    #[tokio::test]
    #[ignore = "requires PRONOTE_DEMO=1 and an integrated protocol transport"]
    async fn demo_uses_exact_member_signature_for_both_roles() {
        if std::env::var("PRONOTE_DEMO").as_deref() != Ok("1") {
            return;
        }
        let mut with_data = Vec::new();
        for space in [Space::Student, Space::Parent] {
            let observed = Arc::new(Observed {
                http: Http::new().unwrap(),
                requests: Mutex::new(Vec::new()),
            });
            let mut account = Account::new(
                "Public demonstration",
                space,
                "https://demo.index-education.net/pronote/",
                "demonstration",
            );
            let credential = Credential::Password("pronotevs".into());
            let (api, _) = connect_with_transport(&account, &credential, observed.clone())
                .await
                .unwrap();
            let api = Arc::new(api);
            let raw_user = api.user_params().await;
            let user = parse::user(&raw_user);
            let cache = Arc::new(SqliteCache::in_memory().unwrap());
            let mut expected = Vec::new();
            if space == Space::Parent {
                let roster = pronote_protocol::api::children(&raw_user);
                assert_eq!(roster.len(), 2);
                for (index, child) in roster.iter().enumerate() {
                    account.choose_child(&user, index).unwrap();
                    let repo =
                        Repository::new(account.clone(), cache.clone(), api.clone()).unwrap();
                    repo.refresh_home().await.unwrap();
                    let child = pronote_protocol::api::typed::untyped(child);
                    expected
                        .push(json!({"onglet": 7, "membre": {"N": child["N"], "G": child["G"]}}));
                }
            } else {
                Repository::new(account, cache, api)
                    .unwrap()
                    .refresh_home()
                    .await
                    .unwrap();
                expected.push(json!({"onglet": 7}));
            }
            let calls = observed.requests.lock().unwrap();
            assert_eq!(calls[0].0, "ParametresUtilisateur");
            let payload = calls[0].1.as_object().unwrap();
            assert!(!payload.contains_key("Signature"));
            if payload.contains_key("data") {
                with_data.push(space);
            }
            assert_eq!(calls.len(), expected.len() + 1);
            for ((function, payload), expected) in calls[1..].iter().zip(expected) {
                assert_eq!(function, "PageAccueil");
                assert!(
                    payload["Signature"] == expected,
                    "{space:?} incorrect home signature"
                );
            }
            eprintln!(
                "{space:?}: {} home signatures verified, ParametresUtilisateur had no signature",
                calls.len() - 1
            );
        }
        // The protocol owner is removing the empty data object from this call.
        // Keep the strict assertion opt-in until that change is integrated.
        if std::env::var("PRONOTE_DEMO_STRICT_PARAMS").as_deref() == Ok("1") {
            assert!(
                with_data.is_empty(),
                "ParametresUtilisateur contained data in {with_data:?}"
            );
        } else if !with_data.is_empty() {
            eprintln!("ParametresUtilisateur data assertion skipped in {with_data:?}");
        }
    }
}
