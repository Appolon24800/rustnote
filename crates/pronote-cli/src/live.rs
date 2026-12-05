use std::{sync::Arc, time::Duration};

use anyhow::{bail, Result};
use pronote_core::{
    accounts::{Account, Credential},
    api::SessionApi,
};
use pronote_protocol::{
    discovery,
    transport::{ReqwestTransport, ReqwestTransportBuilder},
    Error, InstanceInfo, Session, SessionConfig, Space, Transport,
};
use url::Url;

const USER_AGENT: &str = concat!("Rustnote/", env!("CARGO_PKG_VERSION"));

pub async fn connect(account: &Account, credential: &Credential) -> Result<(SessionApi, String)> {
    let transport: Arc<dyn Transport> = Arc::new(http()?);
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
    let metadata = discovery::instance_info(&*transport, &root).await?;
    let url = mobile_page(&root, account.space, &metadata)?;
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

fn http() -> Result<ReqwestTransport, Error> {
    ReqwestTransportBuilder::new()
        .user_agent(USER_AGENT)
        .timeout(Some(Duration::from_secs(30)))
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use pronote_core::{api::PronoteApi, parse, repository::Repository};
    use pronote_protocol::{transport, Response};
    use pronote_store::SqliteCache;
    use serde_json::{json, Value};
    use std::sync::Mutex;

    struct Observed {
        http: ReqwestTransport,
        requests: Mutex<Vec<(String, Value)>>,
    }

    #[test]
    fn resolves_advertised_page_and_rejects_delegated_sign_in() {
        let root = Url::parse("https://school.invalid/pronote/").unwrap();
        let mut document = json!({"CAS": {"actif": false}, "espaces": [
            {"nom": "Student", "genreEspace": 6, "URL": "mobile.eleve.html"},
            {"nom": "Parent", "genreEspace": 7, "URL": "mobile.parent.html"}
        ]});
        let metadata = discovery::parse_instance_info(&document).unwrap();
        assert_eq!(
            mobile_page(&root, Space::Student, &metadata)
                .unwrap()
                .as_str(),
            "https://school.invalid/pronote/mobile.eleve.html"
        );
        let mut foreign = document.clone();
        foreign["espaces"][1]["URL"] = json!("https://sso.invalid/start");
        assert!(discovery::parse_instance_info(&foreign).is_err());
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
                http: http().unwrap(),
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
        // ParametresUtilisateur goes out without data since pronote-protocol
        // commit 973258f; its own test checks the same call.
        assert!(
            with_data.is_empty(),
            "ParametresUtilisateur contained data in {with_data:?}"
        );
    }
}
