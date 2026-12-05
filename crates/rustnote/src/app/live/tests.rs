use std::path::Path;

use pronote_protocol::{
    auth::password_challenge_key,
    crypto::{aes_decrypt, aes_encrypt, base64_decode, from_hex, hex_lower, hex_upper, md5},
    transport::{MockReply, MockTransport, Request as HttpRequest},
};
use serde_json::{json, Value};
use slint::{ComponentHandle, Model};

use super::*;
use crate::{
    preview::Headless,
    ui::{Backend, HomeData, Session as UiSession},
};

const PASSWORD: &str = "replay-only";
const CHALLENGE: &str = "fixture challenge";
const NONCE: &str = "fixture nonce";
const SESSION: i64 = 471;
const REQUESTS: &str = include_str!("../../../../../fixtures/requests.jsonl");

fn capture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/demo")
        .join(format!("{name}.json"));
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

struct Replay {
    key: [u8; 16],
    iv: [u8; 16],
    order: i32,
    users: Value,
    children: [String; 2],
}

impl Replay {
    fn new() -> Self {
        let mut users = capture("ParametresUtilisateur_parent");
        let roster = users["ressource"]["listeRessources"]
            .as_array_mut()
            .unwrap();
        // Both children have the same redacted label and school. Give the
        // second a distinct label so core can validate both identities.
        roster[1]["L"] = "Second student".into();
        let children = std::array::from_fn(|i| roster[i]["N"].as_str().unwrap().to_owned());
        Self {
            key: md5(b""),
            iv: [0; 16],
            order: 1,
            users,
            children,
        }
    }

    fn reply(&mut self, request: &HttpRequest) -> MockReply {
        let frame: Value = serde_json::from_slice(&request.body).unwrap();
        let name = frame["id"].as_str().unwrap();
        let sent = from_hex(frame["no"].as_str().unwrap()).unwrap();
        assert_eq!(frame["session"], SESSION);
        assert_eq!(
            aes_decrypt(&self.key, &self.iv, &sent).unwrap(),
            self.order.to_string().as_bytes()
        );
        let data = &frame["dataSec"]["data"];
        let mut next_key = self.key;
        let payload = match name {
            "FonctionParametres" => {
                self.iv = md5(&base64_decode(data["Uuid"].as_str().unwrap()).unwrap());
                json!({
                    "General": {
                        "PremierLundi": {"_T": 7, "V": "31/08/2026"},
                        "DerniereDate": {"_T": 7, "V": "29/08/2027"},
                        "versionPN": "2026.2.9"
                    },
                    "DateDemo": {"_T": 7, "V": "21/09/2026 10:00:00"}
                })
            }
            "Identification" => json!({"challenge": CHALLENGE, "alea": NONCE}),
            "Authentification" => {
                let challenge_key = password_challenge_key("demo", PASSWORD, NONCE, false, false);
                let solved =
                    hex_upper(&aes_encrypt(&challenge_key, &self.iv, CHALLENGE.as_bytes()));
                assert_eq!(data["challenge"], solved);
                next_key = md5(&[1, 2, 3]);
                let cle = hex_upper(&aes_encrypt(&challenge_key, &self.iv, b"1,2,3"));
                json!({"libelleUtil": self.users["ressource"]["L"], "cle": cle})
            }
            "ParametresUtilisateur" => self.users.clone(),
            "PageAccueil" => {
                let signature = &frame["dataSec"]["Signature"];
                let member = signature["membre"]["N"].as_str().unwrap();
                assert_eq!(signature["membre"]["G"], 4);
                assert!(self.children.iter().any(|id| id == member));
                let entry = REQUESTS
                    .lines()
                    .map(|line| serde_json::from_str::<Value>(line).unwrap())
                    .find(|row| row["function"] == name && row["member"] == member)
                    .expect("captured home request");
                assert_eq!(signature["onglet"], entry["onglet"]);
                assert_eq!(data, &entry["data"]);
                capture(entry["fixture"].as_str().unwrap())
            }
            other => panic!("unexpected replay function {other}"),
        };
        let no = hex_lower(&aes_encrypt(
            &self.key,
            &self.iv,
            (self.order + 1).to_string().as_bytes(),
        ));
        self.order += 2;
        self.key = next_key;
        MockReply::json(
            &json!({"id": name, "session": SESSION, "no": no, "dataSec": {"data": payload}}),
        )
    }
}

pub(in crate::app) fn production_boot_replays_scoped_demo_records(headless: &Headless) {
    // The setup and boot use an isolated account index. The test only sends
    // mock HTTP requests, including the protocol handshake and authentication.
    let replay = Arc::new(Mutex::new(Replay::new()));
    let transport = Arc::new(MockTransport::new());
    transport.route_url(
        "mobile.parent.html",
        MockReply::text(format!("<body onload=\"Start({{h:{SESSION},a:7}})\">")),
    );
    transport.route(|request| request.url.path().contains("/appelfonction/"), {
        let replay = replay.clone();
        move |request| replay.lock().unwrap().reply(request)
    });
    let provider = LiveProvider::new(crate::platform::services(), false, {
        let transport = transport.clone();
        move || Ok(transport.clone())
    });
    let cache: Arc<dyn Cache> = Arc::new(SqliteCache::in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::default());
    let stores = Arc::new(Stores {
        accounts: AccountManager::new(cache.clone(), secrets.clone()),
        cache,
        secrets,
    });
    assert!(provider.0.stores.set(Ok(stores.clone())).is_ok());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (parent, first, second) = runtime.block_on(async {
        let stores = provider.stores().await.unwrap();
        let user = parse::user(&replay.lock().unwrap().users);
        let mut account = Account::new(
            "Fixture text",
            Space::Parent,
            "https://fixture.invalid/pronote/",
            "demo",
        );
        account.choose_child(&user, 0).unwrap();
        let first = child_id(&account);
        let account = stores
            .accounts
            .add(account, &Credential::Password(PASSWORD.into()))
            .unwrap();
        let second = child_id(
            &stores
                .accounts
                .account_for_child(&account.id, &user, 1)
                .unwrap(),
        );
        (account.id, first, second)
    });
    let ui = crate::ui::App::new().unwrap();
    crate::app::boot_live(&ui, provider.clone()).unwrap();
    let session = ui.global::<UiSession>();
    let home = ui.global::<HomeData>();
    let deadline = Instant::now() + Duration::from_secs(8);
    headless
        .wait_until(deadline, || {
            Ok(session.get_name() == "Fixture text" && home.get_lessons().row_count() == 6)
        })
        .unwrap();
    assert!(home.get_greeting().contains("Fixture"));
    let first_rows: Vec<_> = home
        .get_lessons()
        .iter()
        .map(|row| (row.title, row.value))
        .collect();
    assert!(first_rows
        .iter()
        .all(|(subject, _)| subject == "Fixture text"));
    assert!(first_rows.iter().any(|(_, time)| time.contains("11:00")));
    let backend = ui.global::<Backend>();
    backend.invoke_action("account".into(), "".into());
    backend.invoke_action("detail-row".into(), format!("child/{second}").into());
    headless
        .wait_until(deadline, || {
            Ok(session.get_name() == "Second student" && home.get_lessons().row_count() == 4)
        })
        .unwrap();
    let second_rows: Vec<_> = home
        .get_lessons()
        .iter()
        .map(|row| (row.title, row.value))
        .collect();
    assert_ne!(first_rows, second_rows);
    assert_ne!(first, second);
    headless
        .wait_until(deadline, || {
            Ok(runtime
                .block_on(provider.startup())
                .unwrap()
                .child
                .as_deref()
                == Some(second.as_str()))
        })
        .unwrap();
    let restored = LiveProvider::new(crate::platform::services(), false, || {
        Err(Error::Transport("fixture offline".into()))
    });
    assert!(restored.0.stores.set(Ok(stores)).is_ok());
    runtime
        .block_on(provider.save_startup(Startup {
            account: Some(parent.clone()),
            child: Some(first),
            route: Some(SchoolRoute::Home),
            language: Some("fr".into()),
            sync_minutes: Some(30),
            ..Startup::default()
        }))
        .unwrap();
    let ui = crate::ui::App::new().unwrap();
    crate::app::boot_live(&ui, restored.clone()).unwrap();
    // Cached data is projected before the first event-loop pump.
    assert_eq!(ui.global::<UiSession>().get_name(), "Fixture text");
    assert_eq!(ui.global::<HomeData>().get_lessons().row_count(), 6);
    assert_eq!(
        runtime.block_on(restored.startup()).unwrap().sync_minutes,
        Some(30)
    );
    headless
        .wait_until(deadline, || {
            let session = ui.global::<UiSession>();
            Ok(!session.get_offline().is_empty() && !session.get_cache_age().is_empty())
        })
        .unwrap();
    let read = transport
        .requests()
        .into_iter()
        .filter(|request| {
            serde_json::from_slice::<Value>(&request.body)
                .is_ok_and(|value| value["id"] == "PageAccueil")
        })
        .count();
    assert_eq!(read, 2, "one home request for each member of {parent}");
}
