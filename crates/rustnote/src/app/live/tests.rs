//! The production controller over the real protocol session, a mock transport
//! that answers with the captured demonstration pages, the repository and the
//! live provider. Nothing here opens a network connection.

use std::{
    collections::{HashMap, HashSet},
    future::Future,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering},
        Arc, Mutex, OnceLock,
    },
};

use pronote_protocol::{
    auth::{password_challenge_key, QrCode},
    crypto::{aes_decrypt, aes_encrypt, base64_decode, from_hex, hex_lower, hex_upper, md5},
    ent::ENROLLMENT_WINDOW,
    transport::{
        Method, MockReply, MockTransport, Request as HttpRequest, ReqwestTransport,
        ReqwestTransportBuilder, Response,
    },
};
use serde_json::{json, Value};
use slint::{ComponentHandle, Model};

use super::*;
use crate::{
    app::tests::PlatformServices,
    platform::{
        Notification, PortalCallback, PortalFailure, PortalSession, PortalSignIn, ServiceResult,
        Services,
    },
    preview::Headless,
    ui::{App, Backend, DetailKind, Entry, HomeData, PageData, Session as UiSession, WeekData},
};

const PASSWORD: &str = "replay-only";
const PIN: &str = "1234";
const CHALLENGE: &str = "fixture challenge";
const NONCE: &str = "fixture nonce";
const ADDRESS: &str = "https://fixture.invalid/pronote/";
const QR_LOGIN: &str = "fixture-qr-login";
const QR_JETON: &str = "fixture-qr-jeton";
/// The token a delegated instance publishes for its mobile enrollment.
const CAS_TOKEN: &str = "fixture-cas-token";
/// The login and the mobile token the web client of a delegated espace
/// exposes in its hand-off.
const PORTAL_LOGIN: &str = "fixture-portal-login";
const PORTAL_TOKEN: &str = "fixture-portal-token";
const TEACHER: &str = "Mme DUPAS M.";
const OTHER_TEACHER: &str = "M. PROFESSEUR M.";
const STAFF: &str = "HURAULT S.";
const REQUESTS: &str = include_str!("../../../../../fixtures/requests.jsonl");

/// How a session authenticates.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Login {
    Password,
    Qr,
    Token,
}

/// Request numbers and keys of one open session.
struct Wire {
    space: Space,
    key: [u8; 16],
    iv: [u8; 16],
    order: i32,
    login: Option<(Login, [u8; 16])>,
}

#[derive(Default)]
struct Lines {
    wires: HashMap<i64, Wire>,
    next: i64,
}

/// One write as the instance received it.
#[derive(Clone, Debug, PartialEq)]
struct Write {
    function: String,
    tab: u64,
    data: Value,
}

/// Platform services of the scenario. They record what the provider asks for.
#[derive(Default)]
struct RecordingServices {
    scheduled: Mutex<Vec<Duration>>,
    /// How many times the provider stopped the periodic sync.
    cancelled: AtomicUsize,
    /// Where the downloads of this scenario go: a directory of their own, so
    /// that they meet neither those of another scenario nor those of a
    /// desktop run.
    downloads: OnceLock<PathBuf>,
    portal: Mutex<PortalLog>,
}

/// The portal sign-ins the provider started, and what the browser answers.
#[derive(Default)]
struct PortalLog {
    started: Vec<PortalSignIn>,
    answer: Option<PortalAnswer>,
}

/// What the browser of a portal sign-in answers in a scenario.
#[derive(Clone, Debug)]
enum PortalAnswer {
    /// The platform has no in-app browser.
    Unavailable,
    /// The browser read a hand-off, on the page the scenario names.
    Session(PortalSession),
    /// The transaction ended without a hand-off.
    Failure(PortalFailure),
}

impl RecordingServices {
    /// The directory the downloads of the scenario go to.
    fn downloads(&self) -> &Path {
        self.downloads.get_or_init(|| {
            let root = std::env::temp_dir().join("rustnote-tests").join(new_uuid());
            let downloads = root.join("downloads");
            std::fs::create_dir_all(&downloads).expect("the downloads of the scenario");
            downloads
        })
    }

    /// Makes the browser answer the next portal sign-in with `answer`.
    fn portal_answers(&self, answer: PortalAnswer) {
        self.portal.lock().unwrap().answer = Some(answer);
    }

    /// The transactions the browser was asked to run.
    fn portal_started(&self) -> Vec<PortalSignIn> {
        self.portal.lock().unwrap().started.clone()
    }
}

impl Drop for RecordingServices {
    fn drop(&mut self) {
        if let Some(downloads) = self.downloads.get() {
            let _ = std::fs::remove_dir_all(downloads.parent().unwrap());
        }
    }
}

impl Services for RecordingServices {
    fn secret_store(&self) -> Arc<dyn SecretStore> {
        Arc::new(MemorySecretStore::default())
    }

    fn cache(&self) -> Result<Arc<dyn Cache>, pronote_store::StoreError> {
        Ok(Arc::new(SqliteCache::in_memory().map_err(|error| {
            pronote_store::StoreError::Unavailable(error.to_string())
        })?))
    }

    fn notify(&self, _notification: Notification) -> ServiceResult {
        Ok(())
    }

    fn open_url(&self, _url: &str) -> ServiceResult {
        Ok(())
    }

    fn share_text(&self, _text: &str) -> ServiceResult {
        Ok(())
    }

    fn set_badge(&self, _count: u32) -> ServiceResult {
        Ok(())
    }

    fn accent_color_argb(&self) -> Option<u32> {
        None
    }

    fn is_dark_mode(&self) -> bool {
        std::env::var("RUSTNOTE_DARK").is_ok_and(|value| value != "0")
    }

    fn system_locale(&self) -> String {
        "fr".into()
    }

    fn app_version(&self) -> String {
        "replay".into()
    }

    fn schedule_background_sync(&self, interval: Duration) -> ServiceResult {
        self.scheduled.lock().unwrap().push(interval);
        Ok(())
    }

    fn cancel_background_sync(&self) -> ServiceResult {
        self.cancelled.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn cache_file_path(&self, name: &str) -> PathBuf {
        self.downloads().join(crate::platform::download_name(name))
    }

    fn open_portal(&self, request: PortalSignIn, on_result: PortalCallback) {
        let mut portal = self.portal.lock().unwrap();
        portal.started.push(request);
        // The answer comes before the call returns, as a platform without
        // a browser does; the provider goes on from it either way.
        on_result(
            match portal.answer.clone().unwrap_or(PortalAnswer::Unavailable) {
                PortalAnswer::Unavailable => Err(PortalFailure::Unavailable),
                PortalAnswer::Session(session) => Ok(session),
                PortalAnswer::Failure(failure) => Err(failure),
            },
        );
    }
}

/// The challenge as a client seals it with `key`.
fn solved(key: &[u8; 16], iv: &[u8; 16]) -> String {
    hex_upper(&aes_encrypt(key, iv, CHALLENGE.as_bytes()))
}

/// The replayed instance: every session it opened, the pages it serves and
/// what was written to it.
struct Instance {
    catalog: Vec<Value>,
    lines: Mutex<Lines>,
    /// The `Identification` data of every sign-in, with whether it used a
    /// QR code or a token.
    identifications: Mutex<Vec<(bool, Value)>>,
    writes: Mutex<Vec<Write>>,
    /// Done state by assignment reference, as the writes left it.
    done: Mutex<HashMap<String, bool>>,
    /// Read state by news reference.
    read: Mutex<HashMap<String, bool>>,
    /// The rank each answer gave a question, by survey and question.
    answers: Mutex<HashMap<(String, String), i64>>,
    /// Answer the next homework or news write with a refusal report.
    refuse: AtomicBool,
    /// Answer a sent message with a list of disabled recipients.
    block: AtomicBool,
    /// Serve an assignment the student can mark done inside the homework window.
    window_work: AtomicBool,
    /// Serve a received survey, without its questions, in the student news.
    survey: AtomicBool,
    /// Serve a discussion that takes replies in the student inbox.
    thread: AtomicBool,
    /// Publish the right to messaging in the user parameters.
    messaging: AtomicBool,
    /// Leave the message a reply names out of the messages of the discussion.
    no_reply_context: AtomicBool,
    /// Possessions the read-state writes marked read.
    threads_read: Mutex<HashSet<String>>,
    /// The replies sent to the discussion, as its messages list them.
    replies: Mutex<Vec<Value>>,
    qr_logins: AtomicUsize,
    /// Which espaces delegate their login to an ENT, as
    /// [`DELEGATED_STUDENT`] and [`DELEGATED_PARENT`] say.
    delegated: AtomicU8,
    /// The mobile tokens the web client of a delegated espace exposed in its
    /// hand-off, by login.
    portal_tokens: Mutex<Vec<(String, String)>>,
    /// Answer the sign-in with a mobile token of the portal with a refusal.
    refuse_portal_token: AtomicBool,
    rotated_token: Mutex<Option<String>>,
}

/// The instance delegates the login of its student espace to an ENT and
/// publishes the token of a mobile enrollment.
const DELEGATED_STUDENT: u8 = 1;
/// The same for its parent espace.
const DELEGATED_PARENT: u8 = 2;
/// The instance delegates the login of its student espace but publishes no
/// token of a mobile enrollment.
const DELEGATED_WITHOUT_TOKEN: u8 = 4;

impl Instance {
    fn new() -> Self {
        let catalog = REQUESTS
            .lines()
            .map(|line| serde_json::from_str(line).expect("request catalogue"))
            .collect();
        Self {
            catalog,
            lines: Mutex::new(Lines::default()),
            identifications: Mutex::new(Vec::new()),
            writes: Mutex::new(Vec::new()),
            done: Mutex::new(HashMap::new()),
            read: Mutex::new(HashMap::new()),
            answers: Mutex::new(HashMap::new()),
            refuse: AtomicBool::new(false),
            block: AtomicBool::new(false),
            window_work: AtomicBool::new(false),
            survey: AtomicBool::new(false),
            thread: AtomicBool::new(false),
            messaging: AtomicBool::new(true),
            no_reply_context: AtomicBool::new(false),
            threads_read: Mutex::new(HashSet::new()),
            replies: Mutex::new(Vec::new()),
            qr_logins: AtomicUsize::new(0),
            delegated: AtomicU8::new(0),
            portal_tokens: Mutex::new(Vec::new()),
            refuse_portal_token: AtomicBool::new(false),
            rotated_token: Mutex::new(None),
        }
    }

    /// What the information file says of delegation, as the scenario set it.
    fn delegation(&self) -> (bool, bool, bool) {
        let flags = self.delegated.load(Ordering::SeqCst);
        (
            flags & (DELEGATED_STUDENT | DELEGATED_WITHOUT_TOKEN) != 0,
            flags & DELEGATED_PARENT != 0,
            flags & DELEGATED_WITHOUT_TOKEN == 0,
        )
    }

    /// Every mobile token the instance issued: one per sign-in by QR code,
    /// and those the web client of a delegated espace exposed.
    fn issued_tokens(&self) -> Vec<(String, String)> {
        let mut tokens: Vec<_> = (1..=self.qr_logins.load(Ordering::SeqCst))
            .map(|index| (QR_LOGIN.to_owned(), format!("fixture-token-{index}")))
            .collect();
        tokens.extend(self.portal_tokens.lock().unwrap().iter().cloned());
        tokens
    }

    /// A transport over which every session, page and write reaches this instance.
    fn transport(self: &Arc<Self>) -> Arc<MockTransport> {
        self.serve_on(Arc::new(MockTransport::new()))
    }

    /// Answers on `transport`, after the routes it has: a test can put a
    /// failure of the network in front of the instance.
    fn serve_on(self: &Arc<Self>, transport: Arc<MockTransport>) -> Arc<MockTransport> {
        transport.route(
            |request| request.url.path().ends_with("InfoMobileApp.json"),
            {
                let instance = self.clone();
                move |_| {
                    let (student, parent, token) = instance.delegation();
                    // From version 2022 on, an espace says with
                    // `avecDelegation` that the instance delegates its login.
                    let espace = |delegated: bool, nom: &str, page: &str, genre: i64| {
                        let mut espace = json!({"nom": nom, "URL": page, "genreEspace": genre});
                        if delegated {
                            espace["avecDelegation"] = json!(true);
                        }
                        espace
                    };
                    let mut cas = json!({"actif": false, "casURL": ""});
                    if student || parent {
                        cas = json!({"actif": true, "casURL": ""});
                        if token {
                            cas["jetonCAS"] = json!(CAS_TOKEN);
                        }
                    }
                    MockReply::json(&json!({
                        "version": [2026, 2, 9],
                        "espaces": [
                            espace(student, "Espace Élèves", "mobile.eleve.html", 6),
                            espace(parent, "Espace Parents", "mobile.parent.html", 7)
                        ],
                        "CAS": cas
                    }))
                }
            },
        );
        transport.route(|request| request.method == Method::Get, {
            let instance = self.clone();
            move |request| instance.document(request)
        });
        transport.route(|request| request.url.path().contains("/appelfonction/"), {
            let instance = self.clone();
            move |request| instance.call(request)
        });
        transport
    }

    /// Every `GET` but the information file: an espace page, which opens a
    /// session, or a file the instance generated.
    fn document(&self, request: &HttpRequest) -> MockReply {
        let path = request.url.path();
        if path.contains("UrlUnique/") {
            return MockReply::status(200).with_body(b"%PDF-1.7 fixture report".to_vec());
        }
        let space = [Space::Student, Space::Parent]
            .into_iter()
            .find(|space| path.ends_with(space.page(true)))
            .unwrap_or_else(|| panic!("no page for {path}"));
        let mut lines = self.lines.lock().unwrap();
        let id = lines.next + 1;
        lines.next = id;
        lines.wires.insert(
            id,
            Wire {
                space,
                key: md5(b""),
                iv: [0; 16],
                order: 1,
                login: None,
            },
        );
        MockReply::text(format!(
            "<body onload=\"Start({{h:{id},a:{}}})\">",
            space.mobile_genre()
        ))
    }

    fn call(&self, request: &HttpRequest) -> MockReply {
        let frame: Value = serde_json::from_slice(&request.body).expect("a plain JSON frame");
        let name = frame["id"].as_str().expect("function name");
        let id = frame["session"].as_i64().expect("session number");
        let mut lines = self.lines.lock().unwrap();
        let wire = lines
            .wires
            .get_mut(&id)
            .unwrap_or_else(|| panic!("{name} on unknown session {id}"));
        let sent = from_hex(frame["no"].as_str().unwrap()).unwrap();
        assert_eq!(
            aes_decrypt(&wire.key, &wire.iv, &sent).unwrap(),
            wire.order.to_string().as_bytes(),
            "{name}: the request number"
        );
        let signature = frame["dataSec"]["Signature"].clone();
        let data = frame["dataSec"]["data"].clone();
        // `RUSTNOTE_REPLAY_TRACE=1` lists every call the instance answers.
        if std::env::var_os("RUSTNOTE_REPLAY_TRACE").is_some() {
            eprintln!("replay {id} {name} order {} data {data}", wire.order);
        }
        let (payload, next_key, report) = self.answer(wire, name, &data, &signature);
        // The number of the answer proves the key of the stage that is ending.
        let no = hex_lower(&aes_encrypt(
            &wire.key,
            &wire.iv,
            (wire.order + 1).to_string().as_bytes(),
        ));
        wire.order += 2;
        wire.key = next_key;
        // The report of a write travels in the secured section, beside the
        // data: the session refuses the write from there.
        let mut reply = json!({"id": name, "session": id, "no": no, "dataSec": {"data": payload}});
        if let Some(report) = report {
            reply["dataSec"]["RapportSaisie"] = report;
        }
        MockReply::json(&reply)
    }

    /// The data of the answer, the key of the next stage and an optional
    /// refusal report inside the decoded dataSec object.
    fn answer(
        &self,
        wire: &mut Wire,
        name: &str,
        data: &Value,
        signature: &Value,
    ) -> (Value, [u8; 16], Option<Value>) {
        match name {
            "FonctionParametres" => {
                // The answer already travels under the new IV.
                wire.iv = md5(&base64_decode(data["Uuid"].as_str().unwrap()).unwrap());
                (
                    json!({
                        "General": {
                            "PremierLundi": {"_T": 7, "V": "31/08/2026"},
                            "DerniereDate": {"_T": 7, "V": "29/08/2027"},
                            "versionPN": "2026.2.9"
                        },
                        "DateDemo": {"_T": 7, "V": "21/09/2026 10:00:00"}
                    }),
                    wire.key,
                    None,
                )
            }
            "Identification" => {
                let login = match (
                    data["demandeConnexionAppliMobile"].as_bool() == Some(true),
                    data["enConnexionAppliMobile"].as_bool() == Some(true),
                ) {
                    (true, false) => Login::Qr,
                    (false, true) => Login::Token,
                    (false, false) => Login::Password,
                    _ => panic!("a login is a QR-code one or a token one"),
                };
                // The token of a saved account travels inside the solved
                // challenge only, so the answer checks every token it issued.
                let secret = match login {
                    Login::Password => {
                        assert_eq!(data["identifiant"], "demo");
                        PASSWORD.to_owned()
                    }
                    Login::Qr => {
                        self.qr_logins.fetch_add(1, Ordering::SeqCst);
                        QR_JETON.to_owned()
                    }
                    Login::Token => String::new(),
                };
                if login != Login::Password {
                    // The login is the one of the QR code, or the one of a
                    // token the web client of a delegated espace exposed.
                    let login = data["identifiant"].as_str().unwrap();
                    assert!(
                        login == QR_LOGIN
                            || self
                                .portal_tokens
                                .lock()
                                .unwrap()
                                .iter()
                                .any(|(issued, _)| issued == login),
                        "the login of a token the instance issued: {login}"
                    );
                    assert!(!data["uuidAppliMobile"].as_str().unwrap().is_empty());
                }
                assert_eq!(data["pourENT"], false);
                wire.login = Some((
                    login,
                    password_challenge_key(
                        data["identifiant"].as_str().unwrap(),
                        &secret,
                        NONCE,
                        false,
                        false,
                    ),
                ));
                self.identifications
                    .lock()
                    .unwrap()
                    .push((login != Login::Password, data.clone()));
                let mut identification = json!({"challenge": CHALLENGE, "alea": NONCE});
                if login == Login::Qr {
                    // The instance names the login of a QR code again.
                    identification["login"] = json!(QR_LOGIN);
                }
                (identification, wire.key, None)
            }
            "Authentification" => {
                let (login, mut challenge) = wire.login.take().expect("an identification first");
                if login == Login::Token {
                    // Find the saved token that solved the challenge.
                    if self.refuse_portal_token.load(Ordering::SeqCst) {
                        // The instance refuses the application of a portal.
                        return (
                            json!({"Acces": 5, "AccesMessage": {"message": "Identifiant ou mot de passe incorrect"}}),
                            wire.key,
                            None,
                        );
                    }
                    challenge = self
                        .issued_tokens()
                        .into_iter()
                        .find_map(|(login, token)| {
                            let key = password_challenge_key(&login, &token, NONCE, false, false);
                            (solved(&key, &wire.iv) == data["challenge"]).then_some(key)
                        })
                        .expect("a token the instance issued solves the challenge");
                } else {
                    assert_eq!(data["challenge"], solved(&challenge, &wire.iv));
                }
                let mut authentication = json!({
                    "libelleUtil": "Fixture text",
                    "cle": hex_upper(&aes_encrypt(&challenge, &wire.iv, b"1,2,3"))
                });
                if login == Login::Qr {
                    // The QR secret expires; the token replaces it.
                    authentication["jetonConnexionAppliMobile"] = json!(self.latest_token());
                } else if login == Login::Token {
                    if let Some(token) = self.rotated_token.lock().unwrap().take() {
                        authentication["jetonConnexionAppliMobile"] = json!(token);
                    }
                }
                (authentication, md5(&[1, 2, 3]), None)
            }
            "ParametresUtilisateur" => (self.user(wire.space), wire.key, None),
            "ListeRessourcesPourCommunication" => {
                let kind = data["onglet"]["G"].as_i64();
                let rows: Vec<Value> = match kind {
                    Some(3) => vec![
                        json!({"N": "3#dupas", "G": 3, "L": TEACHER, "avecDiscussion": true}),
                        json!({"N": "3#professeur", "G": 3, "L": OTHER_TEACHER, "avecDiscussion": true}),
                        // Without the flag, the account may not write to this teacher.
                        json!({"N": "3#brown", "G": 3, "L": "Mme BROWN J."}),
                    ],
                    Some(34) => vec![
                        json!({"N": "34#hurault", "G": 34, "L": STAFF, "avecDiscussion": true}),
                        json!({"N": "34#olivera", "G": 34, "L": "OLIVERA G.", "avecDiscussion": true}),
                    ],
                    other => panic!("unexpected recipient kind {other:?}"),
                };
                (
                    json!({"listeRessourcesPourCommunication": rows}),
                    wire.key,
                    None,
                )
            }
            "GenerationPDF" => (
                json!({"url": {"_T": 23, "V": "UrlUnique/fixture.pdf?S=0&ID=fixture-redacted"}}),
                wire.key,
                None,
            ),
            "ListeMessages" if self.thread.load(Ordering::SeqCst) => {
                // A discussion is read without marking it read: its read
                // state is a write of its own.
                assert_eq!(data["marquerCommeLu"], false);
                let mut listed = vec![thread_message(
                    "Bonjour, la sortie au musée est confirmée.",
                    false,
                )];
                listed.extend(self.replies.lock().unwrap().iter().cloned());
                let mut messages = json!({
                    "listeMessages": {"_T": 24, "V": listed},
                    "nbPossessionsMessage": 1,
                });
                if !self.no_reply_context.load(Ordering::SeqCst) {
                    messages["messagePourReponse"] = json!({
                        "_T": 24, "V": {"N": THREAD_MESSAGE, "G": 0, "nbDestinataires": 1}
                    });
                }
                (messages, wire.key, None)
            }
            "PageActualites" if data["genreRequeteActualite"] == 1 => {
                // The detail of an item carries its text, and the questions of
                // its survey with the answers given so far; the list leaves
                // them out.
                assert_eq!(data["modeAffActu"], 0);
                let questions = match data["actualite"]["N"].as_str().unwrap() {
                    "70#fixture-news" => json!({"_T": 24, "V": [
                        {"N": "question", "genreReponse": 0, "texte": "<p>Rendez-vous à 8 h au CDI.</p>"}
                    ]}),
                    "70#fixture-survey" => {
                        let answered = self
                            .answers
                            .lock()
                            .unwrap()
                            .get(&("70#fixture-survey".into(), "fixture-question".into()))
                            .copied();
                        survey_questions(answered)
                    }
                    other => panic!("no detail for {other}"),
                };
                (
                    json!({"genreRequeteActualite": 1, "detailsActualite": {"listeQuestions": questions}}),
                    wire.key,
                    None,
                )
            }
            "SaisieTAFFaitEleve" | "SaisieActualites" | "SaisieAccueil" => {
                let refused = self.refuse.load(Ordering::SeqCst);
                if !refused {
                    self.remember(name, data);
                }
                self.write(name, signature, data, refused)
            }
            "SaisieMessage" => {
                self.writes.lock().unwrap().push(Write {
                    function: "SaisieMessage".into(),
                    tab: signature["onglet"].as_u64().unwrap(),
                    data: data.clone(),
                });
                // The instance keeps the state an acknowledged write gave the thread.
                if !self.block.load(Ordering::SeqCst) {
                    self.keep_thread_state(data);
                }
                // The instance reports disabled recipients inside the data.
                let payload = if self.block.load(Ordering::SeqCst) {
                    json!({"RapportSaisie": {"listeMessagesDesactivation": [
                        {"titre": "Messagerie", "message": "La messagerie est fermée."}
                    ]}})
                } else {
                    json!({})
                };
                (payload, wire.key, None)
            }
            other => {
                let member = signature["membre"]["N"].as_str();
                assert!(
                    member.is_none() || wire.space == Space::Parent,
                    "{other}: the student space signs without a member"
                );
                if let Some(member) = member {
                    assert_eq!(signature["membre"]["G"], 4);
                    assert!(
                        self.children(wire.space)
                            .iter()
                            .any(|child| child == member),
                        "{other}: the member is a child of the current roster"
                    );
                }
                let tab = signature["onglet"].as_u64();
                let page = self.page(wire.space, other, tab, data, member);
                (page, wire.key, None)
            }
        }
    }

    /// Keeps the read state a write gave the discussion it names, and the
    /// reply it sent to it.
    fn keep_thread_state(&self, data: &Value) {
        if data["commande"] == "pourLu" && data["lu"] == true {
            let mut read = self.threads_read.lock().unwrap();
            for possession in data["listePossessionsMessages"].as_array().unwrap() {
                read.insert(possession["N"].as_str().unwrap().to_owned());
            }
        }
        if let Some(body) = data["contenu"].as_str() {
            if data["messagePourReponse"].is_object() {
                let mut replies = self.replies.lock().unwrap();
                replies.push(thread_message(body, true));
            }
        }
    }

    /// Keeps the state an acknowledged write gave its records.
    fn remember(&self, name: &str, data: &Value) {
        if name == "SaisieTAFFaitEleve" {
            let mut done = self.done.lock().unwrap();
            for row in data["listeTAF"].as_array().unwrap() {
                done.insert(
                    row["N"].as_str().unwrap().to_owned(),
                    row["TAFFait"].as_bool().unwrap(),
                );
            }
            return;
        }
        if name == "SaisieAccueil" {
            let mut answers = self.answers.lock().unwrap();
            for row in data["listeActualites"].as_array().unwrap() {
                for question in row["listeQuestions"].as_array().unwrap() {
                    let Some(rank) = rank(&question["reponse"]["valeurReponse"]) else {
                        continue;
                    };
                    answers.insert(
                        (
                            row["N"].as_str().unwrap().to_owned(),
                            question["N"].as_str().unwrap().to_owned(),
                        ),
                        rank,
                    );
                }
            }
        }
        let mut read = self.read.lock().unwrap();
        for row in data["listeActualites"].as_array().unwrap() {
            read.insert(
                row["N"].as_str().unwrap().to_owned(),
                row["lue"].as_bool().unwrap(),
            );
        }
    }

    /// Records a write and answers it, with a refusal report when asked.
    fn write(
        &self,
        name: &str,
        signature: &Value,
        data: &Value,
        refused: bool,
    ) -> (Value, [u8; 16], Option<Value>) {
        self.writes.lock().unwrap().push(Write {
            function: name.to_owned(),
            tab: signature["onglet"].as_u64().unwrap(),
            data: data.clone(),
        });
        let report = refused.then(|| {
            json!({"_erreurSaisie_": true, "_messagesErreur_": ["Le serveur a refusé la saisie."]})
        });
        (json!({}), md5(&[1, 2, 3]), report)
    }

    fn latest_token(&self) -> String {
        format!("fixture-token-{}", self.qr_logins.load(Ordering::SeqCst))
    }

    /// The `N` of every child of the parent space.
    fn children(&self, space: Space) -> Vec<String> {
        if space != Space::Parent {
            return Vec::new();
        }
        self.user(space)["ressource"]["listeRessources"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|child| child["N"].as_str().map(str::to_owned))
            .collect()
    }

    /// The user parameters of a space, with the names the capture redacted.
    fn user(&self, space: Space) -> Value {
        let name = match space {
            Space::Parent => "ParametresUtilisateur_parent",
            _ => "ParametresUtilisateur_student",
        };
        let mut user = captured(name);
        for child in list_mut(&mut user["ressource"]["listeRessources"])
            .into_iter()
            .flatten()
        {
            distinct_periods(child);
        }
        distinct_periods(&mut user["ressource"]);
        if space == Space::Parent {
            // Both children have the same redacted label and school. Give the
            // second a distinct label so core can validate both identities.
            user["ressource"]["listeRessources"][1]["L"] = json!("Second student");
        }
        user["autorisations"]["AvecDiscussion"] = json!(self.messaging.load(Ordering::SeqCst));
        user
    }

    /// The captured answer closest to a request of the same function and tab.
    fn page(
        &self,
        space: Space,
        function: &str,
        tab: Option<u64>,
        data: &Value,
        member: Option<&str>,
    ) -> Value {
        let parent = space == Space::Parent;
        let mut best: Option<(Vec<i64>, &Value)> = None;
        for row in &self.catalog {
            let fixture = row["fixture"].as_str().unwrap();
            let recorded_parent = fixture.ends_with("_parent") || fixture.contains("_parent_");
            if recorded_parent != parent
                || row["function"] != function
                || row["onglet"].as_u64() != tab
            {
                continue;
            }
            let recorded = &row["data"];
            let shape = ["NumeroSemaine", "DateDebut", "periode"]
                .iter()
                .filter(|key| recorded.get(*key).is_some() == data.get(*key).is_some())
                .count();
            let keys = recorded
                .as_object()
                .map(|object| {
                    object
                        .iter()
                        .filter(|(key, value)| data.get(*key) == Some(*value))
                        .count()
                })
                .unwrap_or(0);
            let score = vec![
                i64::from(row["member"].as_str() == member),
                i64::from(recorded == data),
                shape as i64,
                keys as i64,
                i64::from(!fixture.contains("_child2")),
            ];
            if best.as_ref().is_none_or(|(best, _)| score > *best) {
                best = Some((score, row));
            }
        }
        let row = best
            .unwrap_or_else(|| {
                panic!("no capture for {function} on tab {tab:?} in the {space} space")
            })
            .1;
        if function == "PageAccueil" {
            assert_eq!(
                row["data"], *data,
                "the home request keeps the captured shape"
            );
        }
        self.serve(row["fixture"].as_str().unwrap())
    }

    /// A captured page, with the names, the rows and the state the scenario
    /// needs.
    fn serve(&self, name: &str) -> Value {
        let mut value = captured(name);
        let assignments = match name {
            "PageEquipePedagogique_student" => {
                for (index, row) in value["liste"]["V"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .enumerate()
                {
                    row["L"] = json!(match index {
                        0 => TEACHER.to_owned(),
                        1 => OTHER_TEACHER.to_owned(),
                        other => format!("Mme TEACHER {other}"),
                    });
                }
                None
            }
            "PageCahierDeTexte_homework_student" => {
                if self.window_work.load(Ordering::SeqCst) {
                    let row = &mut value["ListeTravauxAFaire"]["V"][0];
                    row["PourLe"] = json!({"_T": 7, "V": "23/09/2026"});
                    hand_toggleable(row);
                }
                Some(&mut value["ListeTravauxAFaire"]["V"])
            }
            "PageAccueil_student" => {
                // Distinct subjects tell the assignments of the home page apart.
                for (index, row) in value["travailAFaire"]["listeTAF"]["V"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .enumerate()
                {
                    row["matiere"]["V"]["L"] = json!(format!("Subject {index}"));
                }
                hand_toggleable(&mut value["travailAFaire"]["listeTAF"]["V"][0]);
                Some(&mut value["travailAFaire"]["listeTAF"]["V"])
            }
            "ListeMessagerie_student" if self.thread.load(Ordering::SeqCst) => {
                let mut row = discussion_row();
                let read = self.threads_read.lock().unwrap();
                let read = row["listePossessionsMessages"]["V"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|possession| read.contains(possession["N"].as_str().unwrap()));
                if read {
                    row["nbNonLus"] = json!(0);
                    row["lu"] = json!(true);
                }
                value["listeMessagerie"]["V"] = json!([row]);
                value["messagerieDesactivee"] = json!(false);
                None
            }
            "PageActualites_student" => {
                let mut items = vec![news_row()];
                if self.survey.load(Ordering::SeqCst) {
                    items.push(survey_row());
                }
                value["listeModesAff"][0]["listeActualites"] = json!({"_T": 24, "V": items});
                Some(&mut value["listeModesAff"][0]["listeActualites"]["V"])
            }
            _ => None,
        };
        if let Some(rows) = assignments {
            let done = self.done.lock().unwrap();
            let read = self.read.lock().unwrap();
            for row in rows.as_array_mut().unwrap() {
                let id = row["N"].as_str().unwrap().to_owned();
                if let Some(done) = done.get(&id) {
                    row["TAFFait"] = json!(done);
                }
                if let Some(read) = read.get(&id) {
                    row["lue"] = json!(read);
                }
            }
        }
        value
    }

    fn writes(&self, function: &str) -> Vec<Write> {
        self.writes
            .lock()
            .unwrap()
            .iter()
            .filter(|write| write.function == function)
            .cloned()
            .collect()
    }

    /// The espace pages requested, and whether each asked for a direct sign-in.
    fn direct_sign_in_pages(transport: &MockTransport) -> Vec<bool> {
        transport
            .requests()
            .iter()
            .filter(|request| request.url.path().ends_with(".html"))
            .map(|request| {
                request
                    .url
                    .query()
                    .is_some_and(|query| query.contains("login=true"))
            })
            .collect()
    }

    fn requests(transport: &MockTransport, function: &str) -> usize {
        transport
            .requests()
            .iter()
            .filter(|request| {
                serde_json::from_slice::<Value>(&request.body)
                    .is_ok_and(|frame| frame["id"] == function)
            })
            .count()
    }
}

/// A captured page of the demonstration instance.
fn captured(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/demo")
        .join(format!("{name}.json"));
    serde_json::from_slice(&std::fs::read(path).unwrap()).expect("a captured page")
}

/// The items of a list, typed or plain, to change them.
fn list_mut(value: &mut Value) -> Option<&mut Vec<Value>> {
    if value.get("_T").is_some() {
        value["V"].as_array_mut()
    } else {
        value.as_array_mut()
    }
}

/// Gives the periods of one resource distinct labels. The redactor gives every
/// period the same label and no dates, which would merge their identities.
fn distinct_periods(resource: &mut Value) {
    for map in list_mut(&mut resource["listeOngletsPourPeriodes"])
        .into_iter()
        .flatten()
    {
        for (index, period) in list_mut(&mut map["listePeriodes"])
            .into_iter()
            .flatten()
            .enumerate()
        {
            if period["L"] == "Fixture text" {
                period["L"] = json!(format!("Fixture period {}", index + 1));
            }
        }
    }
}

/// Removes the submission a captured assignment asks for, so the student may
/// mark it done by hand.
fn hand_toggleable(row: &mut Value) {
    for key in ["avecRendu", "peuRendre", "genreRendu"] {
        row.as_object_mut().unwrap().remove(key);
    }
}

/// A received news item without a survey.
fn news_row() -> Value {
    json!({
        "N": "70#fixture-news", "G": 0, "L": "Photo de classe", "estInformation": true,
        "dateDebut": {"_T": 7, "V": "18/09/2026 08:00:00"},
        "informationListeContenu": {"_T": 21, "V": "<p>Rendez-vous à 8 h au CDI.</p>"},
        "elmauteur": "M. PROFESSEUR M.",
        "genrePublic": 0,
        "public": {"_T": 24, "V": {"N": "audience"}},
        "listeQuestions": {"_T": 24, "V": [{"N": "question", "genreReponse": 0}]}
    })
}

/// A received survey. As on an instance, the list names it without its
/// questions: those come with its detail, as `survey_questions` writes them.
fn survey_row() -> Value {
    json!({
        "N": "70#fixture-survey", "G": 0, "L": "Sortie au musée", "estSondage": true,
        "dateDebut": {"_T": 7, "V": "18/09/2026 08:00:00"},
        "informationListeContenu": {"_T": 21, "V": "<p>Choisissez le créneau de visite.</p>"},
        "elmauteur": "M. PROFESSEUR M.",
        "genrePublic": 0,
        "public": {"_T": 24, "V": {"N": "audience"}}
    })
}

/// The question of the survey: one choice among three slots, answered with
/// the rank of the chosen slot when the account answered it.
fn survey_questions(answered: Option<i64>) -> Value {
    let mut reponse = json!({"N": "fixture-answer", "avecReponse": false});
    if let Some(rank) = answered {
        reponse["avecReponse"] = json!(true);
        reponse["valeurReponse"] = json!({"_T": 26, "V": format!("[{rank}]")});
    }
    json!({"_T": 24, "V": [{
        "N": "fixture-question", "G": 0, "titre": "Créneau",
        "texte": "Quel créneau préférez-vous ?", "genreReponse": 2,
        "listeChoix": {"_T": 24, "V": [
            {"N": "slot-1", "L": "Lundi 10 h"},
            {"N": "slot-2", "L": "Mardi 14 h"},
            {"N": "slot-3", "L": "Vendredi 9 h"}
        ]},
        "reponse": reponse
    }]})
}

/// The rank a choice answer names, out of the set of numbers a client sends.
fn rank(value: &Value) -> Option<i64> {
    let value = pronote_core::parse::typed(value);
    match value {
        Value::Array(items) => items.first()?.as_i64(),
        Value::String(text) => text
            .trim_matches(|character| character == '[' || character == ']')
            .split("..")
            .next()?
            .parse()
            .ok(),
        Value::Number(_) => value.as_i64(),
        _ => None,
    }
}

/// The message of the discussion that a reply names.
const THREAD_MESSAGE: &str = "85#fixture-message";

/// A discussion of the student inbox that takes replies and holds a message
/// not read yet. As on the instance captured, its reference is the
/// placeholder every discussion shares: its possessions tell it apart.
fn discussion_row() -> Value {
    json!({
        "N": "0",
        "estUneDiscussion": true,
        "nombreMessages": 1,
        "objet": "Sortie au musée",
        "listePossessionsMessages": {"_T": 24, "V": [{"N": "108#fixture-possession"}]},
        "avecReponse": true,
        "messagePourParticipants": {"_T": 24, "V": {"N": "85#fixture-participants"}},
        "initiateur": "M. PROFESSEUR M.",
        "dernierPossessionMessage": {"_T": 24, "V": {"N": "108#fixture-possession"}},
        "messageFenetre": {"_T": 24, "V": {"N": THREAD_MESSAGE, "G": 0}},
        "nbNonLus": 1,
        "public": "M. PROFESSEUR M.",
        "libelleDate": "21/09/26",
        "estNonPossede": false,
        "profondeur": 0
    })
}

/// A message of the discussion: `mine` tells whether the student sent it.
fn thread_message(text: &str, mine: bool) -> Value {
    json!({
        "N": if mine { "85#fixture-reply" } else { THREAD_MESSAGE },
        "contenu": text,
        "estHTML": false,
        "libelleDate": "lun. 21/09/26 10h00",
        "date": {"_T": 7, "V": "21/09/2026 10:00:00"},
        "estUnAparte": false,
        "emetteur": mine,
        "public_gauche": if mine { "Fixture text" } else { "M. PROFESSEUR M." }
    })
}

/// A QR code as PRONOTE prints it: both fields sealed with the four-digit code.
fn qr_code(with_login_page: bool) -> String {
    let seal = |text: &str| {
        hex_upper(&aes_encrypt(
            &md5(PIN.as_bytes()),
            &[0; 16],
            text.as_bytes(),
        ))
    };
    serde_json::to_string(&QrCode {
        login: seal(QR_LOGIN),
        jeton: seal(QR_JETON),
        url: format!("{ADDRESS}{}", Space::Student.page(true)),
        with_login_page,
    })
    .unwrap()
}

/// The text of a message in the active catalogue.
fn text(key: &str) -> String {
    pronote_i18n::tr(key)
}

/// Runs a provider call with a deadline: a call that waits for the test thread
/// fails instead of hanging the process.
fn call<T>(runtime: &tokio::runtime::Runtime, work: impl Future<Output = T>) -> T {
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(30), work)
            .await
            .expect("the provider call ends")
    })
}

fn isolated_stores() -> Arc<Stores> {
    let cache: Arc<dyn Cache> = Arc::new(SqliteCache::in_memory().unwrap());
    let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::default());
    Arc::new(Stores {
        accounts: AccountManager::new(cache.clone(), secrets.clone()),
        cache,
        secrets,
    })
}

/// A provider over the replayed instance, with the given stores.
fn provider(
    transport: Arc<MockTransport>,
    services: &Arc<RecordingServices>,
    stores: Arc<Stores>,
) -> Arc<LiveProvider> {
    let provider = LiveProvider::new(services.clone(), false, move || Ok(transport.clone()));
    assert!(provider.0.stores.set(Ok(stores)).is_ok());
    Arc::new(provider)
}

/// A controller on a student account of the replayed instance, with the
/// provider it reads and the scope of the student.
struct Student {
    screen: Screen,
    online: Arc<LiveProvider>,
    scope: Scope,
}

/// Boots a controller on a student account of the replayed instance. The
/// account is saved beforehand, and the start opens `route` in its scope.
fn student_screen(
    instance: &Arc<Instance>,
    services: &Arc<RecordingServices>,
    runtime: &tokio::runtime::Runtime,
    route: SchoolRoute,
) -> Student {
    let stores = isolated_stores();
    let online = provider(instance.transport(), services, stores.clone());
    let account = call(runtime, async {
        stores
            .accounts
            .add(
                Account::new("Fixture text", Space::Student, ADDRESS, "demo"),
                &Credential::Password(PASSWORD.into()),
            )
            .unwrap()
    });
    call(
        runtime,
        online.save_startup(Startup {
            account: Some(account.id.clone()),
            child: Some("student".into()),
            route: Some(route),
            language: Some("fr".into()),
            ..Startup::default()
        }),
    )
    .unwrap();
    let screen = Screen::boot(online.clone(), None);
    Student {
        screen,
        online,
        scope: Scope {
            account: account.id,
            child: "student".into(),
        },
    }
}

/// A controller booted with a provider.
struct Screen {
    ui: App,
}

impl Screen {
    fn boot(provider: Arc<LiveProvider>, target: Option<NotificationTarget>) -> Self {
        let ui = App::new().unwrap();
        crate::app::boot_with_target(&ui, provider, target).unwrap();
        Self { ui }
    }

    /// Pumps until no request is pending and `ready` holds, with no error shown.
    fn settle(&self, headless: &Headless, ready: impl Fn(&Self) -> bool) {
        let settled = headless.wait_until(Instant::now() + Duration::from_secs(15), || {
            let session = self.ui.global::<UiSession>();
            anyhow::ensure!(
                session.get_setup_error().is_empty() && session.get_error().is_empty(),
                "{} / {}",
                session.get_setup_error(),
                session.get_error()
            );
            Ok(!self.busy() && ready(self))
        });
        if let Err(error) = settled {
            let session = self.ui.global::<UiSession>();
            panic!(
                "{error:#}: setup {:?} notice {:?} destination {} issue {:?} detail {:?} sheet open {} kind {:?} rows {:?} records {:?}",
                self.setup(),
                self.ui.global::<UiSession>().get_setup_notice(),
                self.destination(),
                session.get_resource_issue(),
                session.get_detail_page(),
                session.get_sheet_open(),
                session.get_sheet().kind,
                session.get_sheet().rows.iter().map(|row| row.title.to_string()).collect::<Vec<_>>(),
                self.records().iter().map(|row| row.title.to_string()).collect::<Vec<_>>(),
            );
        }
    }

    /// A read or a write is in flight.
    fn busy(&self) -> bool {
        let session = self.ui.global::<UiSession>();
        session.get_loading() || session.get_refreshing() || session.get_sending()
    }

    fn setup(&self) -> String {
        self.ui.global::<UiSession>().get_setup().to_string()
    }

    fn destination(&self) -> String {
        self.ui.global::<UiSession>().get_destination().to_string()
    }

    fn open(&self, headless: &Headless, page: &str) {
        self.ui
            .global::<Backend>()
            .invoke_finish_navigation(page.into());
        self.settle(headless, |view| view.destination() == page);
    }

    /// Rows of the records page that name a record.
    fn records(&self) -> Vec<Entry> {
        self.ui
            .global::<PageData>()
            .get_rows()
            .iter()
            .filter(|row| !row.id.is_empty())
            .collect()
    }

    fn snackbar(&self) -> String {
        self.ui.global::<UiSession>().get_snackbar().to_string()
    }

    /// Opens the picker of the accounts, when it is not open, and waits until
    /// it lists `count` of them. The rows name the accounts.
    fn pick_accounts(self: &Screen, headless: &Headless, count: usize) -> Vec<Entry> {
        let session = self.ui.global::<UiSession>();
        if !session.get_sheet_open() {
            self.ui
                .global::<Backend>()
                .invoke_action("account".into(), "".into());
        }
        headless
            .wait_until(Instant::now() + Duration::from_secs(15), || {
                Ok(session.get_sheet_open() && self.account_rows().len() == count)
            })
            .unwrap_or_else(|error| {
                panic!(
                    "{error:#}: the picker lists {:?}",
                    self.account_rows()
                        .iter()
                        .map(|row| row.id.to_string())
                        .collect::<Vec<_>>()
                )
            });
        let rows = self.account_rows();
        self.ui.global::<Backend>().invoke_back();
        rows
    }

    /// The rows of the open picker that name an account.
    fn account_rows(&self) -> Vec<Entry> {
        self.ui
            .global::<UiSession>()
            .get_sheet()
            .rows
            .iter()
            .filter(|row| row.id.starts_with("account/"))
            .collect()
    }
}

/// Replays a parent account with two children through the production start,
/// switches child and restores the selection with the network down.
pub(in crate::app) fn production_boot_replays_scoped_demo_records(headless: &Headless) {
    // The setup and boot use an isolated account index. The scenario only
    // sends mock HTTP requests, including the handshake and the authentication.
    let instance = Arc::new(Instance::new());
    let transport = instance.transport();
    let services = Arc::new(RecordingServices::default());
    let stores = isolated_stores();
    let online = provider(transport.clone(), &services, stores.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let (parent, first, second) = call(&runtime, async {
        let user = parse::user(&instance.user(Space::Parent));
        let mut account = Account::new("Fixture text", Space::Parent, ADDRESS, "demo");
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
    let (first_rows, second_rows) = {
        let screen = Screen::boot(online.clone(), None);
        let ui = &screen.ui;
        let session = ui.global::<UiSession>();
        screen.settle(headless, |view| {
            let home = view.ui.global::<HomeData>();
            session.get_name() == "Fixture text" && home.get_lessons().row_count() == 6
        });
        let home = ui.global::<HomeData>();
        assert!(home.get_greeting().contains("Fixture"));
        assert!(home
            .get_notices()
            .iter()
            .any(|notice| notice == text("school-restricted-hours").as_str()));
        assert!(home
            .get_school_links()
            .iter()
            .any(|row| row.id == "https://example.invalid/fixture"));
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
        screen.settle(headless, |view| {
            let home = view.ui.global::<HomeData>();
            session.get_name() == "Second student" && home.get_lessons().row_count() == 4
        });
        let second_rows: Vec<_> = home
            .get_lessons()
            .iter()
            .map(|row| (row.title, row.value))
            .collect();
        // The chosen child is what the next start restores, and the account
        // index keeps it for the background sync, although a read of the
        // new scope holds the connection of the account.
        screen.settle(headless, |view| {
            call(&runtime, online.startup()).unwrap().child.as_deref() == Some(second.as_str())
                && stores
                    .accounts
                    .get(&parent)
                    .is_ok_and(|account| child_id(&account) == second)
                && !view.busy()
        });
        (first_rows, second_rows)
    };
    assert_ne!(first_rows, second_rows);
    assert_ne!(first, second);
    call(
        &runtime,
        online.save_startup(Startup {
            account: Some(parent.clone()),
            child: Some(first.clone()),
            route: Some(SchoolRoute::Home),
            language: Some("fr".into()),
            sync_minutes: Some(30),
            ..Startup::default()
        }),
    )
    .unwrap();
    // A later process finds the network down.
    let offline = Arc::new(LiveProvider::new(services.clone(), false, || {
        Err(Error::Transport("fixture offline".into()))
    }));
    assert!(offline.0.stores.set(Ok(stores)).is_ok());
    let screen = Screen::boot(offline.clone(), None);
    let session = screen.ui.global::<UiSession>();
    // Cached data is projected before the first event-loop pump.
    assert_eq!(session.get_name(), "Fixture text");
    assert_eq!(screen.ui.global::<HomeData>().get_lessons().row_count(), 6);
    assert_eq!(
        call(&runtime, offline.startup()).unwrap().sync_minutes,
        Some(30)
    );
    // The data was saved a moment before: its age is worth no line, and
    // the network is.
    screen.settle(headless, |view| {
        let session = view.ui.global::<UiSession>();
        !session.get_offline().is_empty() && session.get_cache_age().is_empty()
    });
    let read = Instance::requests(&transport, "PageAccueil");
    assert_eq!(read, 2, "one home request for each member of {parent}");
}

/// Signs a student in by address through the welcome screen, reads every page
/// from the captures, writes through the repository, follows notification
/// routes, enrolls by QR code and restores by token.
pub(in crate::app) fn production_student_records_writes_and_routes(
    headless: &Headless,
    platform: &PlatformServices,
) {
    let instance = Arc::new(Instance::new());
    let transport = instance.transport();
    let services = Arc::new(RecordingServices::default());
    let stores = isolated_stores();
    let online = provider(transport.clone(), &services, stores.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let home_assignment =
        captured("PageAccueil_student")["travailAFaire"]["listeTAF"]["V"][0]["N"].clone();
    let window_assignment =
        captured("PageCahierDeTexte_homework_student")["ListeTravauxAFaire"]["V"][0]["N"].clone();

    let account = {
        let screen = Screen::boot(online.clone(), None);
        let ui = &screen.ui;
        let backend = ui.global::<Backend>();
        let session = ui.global::<UiSession>();
        let record = |title: &str| {
            screen
                .records()
                .into_iter()
                .find(|row| row.title == title)
                .unwrap_or_else(|| panic!("a row named {title}"))
        };
        // Whether the open sheet offers a person to write to.
        let offers = |view: &Screen, name: &str| {
            view.ui
                .global::<UiSession>()
                .get_sheet()
                .rows
                .iter()
                .any(|row| row.title == name)
        };

        // The address typed by the user names the spaces; the credentials follow.
        screen.settle(headless, |view| view.setup() == "welcome");
        assert!(session.get_can_connect());
        assert!(!session.get_can_scan() && !session.get_can_discover());
        backend.invoke_action("setup".into(), "address".into());
        backend.invoke_edit("address".into(), ADDRESS.into());
        backend.invoke_action("submit-address".into(), "".into());
        screen.settle(headless, |view| view.setup() == "space");
        assert!(session.get_student_space() && session.get_parent_space());
        backend.invoke_action("space".into(), "student".into());
        screen.settle(headless, |view| view.setup() == "credentials");
        backend.invoke_edit("username".into(), "demo".into());
        backend.invoke_edit("password".into(), PASSWORD.into());
        backend.invoke_edit("remember".into(), "yes".into());
        backend.invoke_action("connect".into(), "".into());
        screen.settle(headless, |view| view.setup() == "success");
        let account = stores.accounts.selected().unwrap().unwrap().id;
        assert_eq!(session.get_name(), "Fixture text");
        // Desktop services report no system bars.
        assert_eq!((ui.get_safe_top(), ui.get_safe_bottom()), (0.0, 0.0));
        assert!(session.get_can_send() && session.get_can_mark_homework());
        assert!(
            online.can_reply(),
            "the repository answers a discussion from its messages"
        );
        let access = &call(&runtime, online.accounts()).unwrap().data[0].children[0].access;
        assert_eq!(
            access.writes,
            [
                WriteKind::Homework,
                WriteKind::ReadThread,
                WriteKind::ReadNews,
                WriteKind::Vote,
                WriteKind::Send,
            ]
            .into_iter()
            .collect()
        );
        // A remembered account schedules the background sync.
        assert_eq!(
            *services.scheduled.lock().unwrap(),
            vec![Duration::from_secs(60 * 60)]
        );
        assert_eq!(
            stores.accounts.credential(&account).unwrap(),
            Credential::Password(PASSWORD.into())
        );
        let identifications = instance.identifications.lock().unwrap();
        assert_eq!(identifications.len(), 1);
        assert!(!identifications[0].0);
        drop(identifications);

        backend.invoke_action("setup".into(), "finish".into());
        screen.settle(headless, |view| {
            view.ui.global::<HomeData>().get_lessons().row_count() == 6
        });
        let home = ui.global::<HomeData>();
        assert!(home.get_greeting().contains("Fixture"));
        // An assignment without a theme shows its subject as the title and
        // the first line of its text under it.
        let coming = home.get_homework();
        assert_eq!(coming.row_count(), 3);
        assert_eq!(coming.row_data(0).unwrap().title, "Subject 0");
        assert_eq!(coming.row_data(0).unwrap().subtitle, "Fixture text");

        // Every page the interface opens reads its capture.
        for (page, rows) in [
            ("homework", 5),
            ("grades", 1),
            ("skills", 1),
            ("reports", 1),
            ("attendance", 1),
            ("messages", 0),
            ("news", 1),
            ("teachers", 1),
            ("identity", 0),
            ("lesson-log", 0),
            ("digital-textbooks", 1),
            ("pedagogical-forums", 1),
            ("contents-resources", 1),
        ] {
            screen.open(headless, page);
            assert!(screen.records().len() >= rows, "{page} keeps its records");
        }
        screen.open(headless, "timetable");
        assert!(screen.ui.global::<WeekData>().get_lessons().row_count() > 0);
        screen.open(headless, "menus");
        assert!(screen.ui.global::<PageData>().get_days().row_count() >= 1);

        // A report opens from its page. The interface downloads it under its
        // name, where the platform serves files, and opens a link to it.
        screen.open(headless, "reports");
        let report = screen.records()[0].id.clone();
        backend.invoke_action("row".into(), report);
        assert_eq!(session.get_detail_page(), DetailKind::Report);
        assert!(!session.get_detail().action.is_empty());
        let opened = platform.urls().len();
        backend.invoke_action("detail-primary".into(), "".into());
        assert!(session.get_file_loading());
        screen.settle(headless, |view| {
            !view.ui.global::<UiSession>().get_file_loading() && platform.urls().len() == opened + 1
        });
        let downloaded = services.downloads().join("report.pdf");
        assert_eq!(
            platform.urls().last().unwrap(),
            url::Url::from_file_path(&downloaded).unwrap().as_str()
        );
        assert!(std::fs::read(&downloaded).unwrap().starts_with(b"%PDF-"));
        assert!(session.get_snackbar().is_empty());
        assert!(backend.invoke_back());
        screen.settle(headless, |view| {
            view.ui.global::<UiSession>().get_detail_page() == DetailKind::None
        });

        // Homework: the dated window brought nothing on this clock, so the
        // assignments of the home page stand in, bound to the home tab.
        screen.open(headless, "homework");
        let rows = screen.records();
        assert_eq!(rows.len(), 5);
        assert!(rows.iter().all(|row| !row.title.trim().is_empty()));
        assert!(!record("Subject 0").locked && !record("Subject 1").locked);
        // An assignment handed in online shows its state and no switch.
        assert!(record("Subject 3").locked);
        let assignment = record("Subject 0").id;
        backend.invoke_action("toggle-homework".into(), assignment.clone());
        screen.settle(headless, |view| view.snackbar() == text("homework-done"));
        assert!(record("Subject 0").checked);
        let writes = instance.writes("SaisieTAFFaitEleve");
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].tab, 7);
        assert_eq!(
            writes[0].data,
            json!({"listeTAF": [{"N": home_assignment, "G": 0, "E": 2, "TAFFait": true}]})
        );
        backend.invoke_action("toggle-homework".into(), assignment.clone());
        screen.settle(headless, |view| view.snackbar() == text("homework-undone"));
        assert!(!record("Subject 0").checked);
        assert_eq!(
            instance.writes("SaisieTAFFaitEleve")[1].data["listeTAF"][0]["TAFFait"],
            false
        );
        // A refusal leaves the assignment as it was.
        instance.refuse.store(true, Ordering::SeqCst);
        backend.invoke_action("toggle-homework".into(), assignment);
        screen.settle(headless, |view| view.snackbar() == text("access-denied"));
        assert!(!record("Subject 0").checked);
        assert_eq!(instance.writes("SaisieTAFFaitEleve").len(), 3);
        instance.refuse.store(false, Ordering::SeqCst);
        // With an assignment inside the window, the window itself is shown.
        instance.window_work.store(true, Ordering::SeqCst);
        backend.invoke_refresh();
        screen.settle(headless, |view| view.records().len() == 1);
        let in_window = screen.records()[0].id.clone();
        backend.invoke_action("toggle-homework".into(), in_window);
        screen.settle(headless, |view| view.snackbar() == text("homework-done"));
        assert!(screen.records()[0].checked);
        let writes = instance.writes("SaisieTAFFaitEleve");
        assert_eq!(writes.last().unwrap().tab, 88);
        assert_eq!(
            writes.last().unwrap().data["listeTAF"][0]["N"],
            window_assignment
        );

        // News: opening an unread item marks it read.
        screen.open(headless, "news");
        assert!(screen.records()[0].highlighted);
        backend.invoke_action("row".into(), screen.records()[0].id.clone());
        screen.settle(headless, |view| view.snackbar() == text("marked-read"));
        assert_eq!(session.get_detail_page(), DetailKind::Article);
        let writes = instance.writes("SaisieActualites");
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].tab, 8);
        assert_eq!(writes[0].data["genreSaisie"], 0);
        assert_eq!(writes[0].data["listeActualites"][0]["lue"], true);
        assert_eq!(
            writes[0].data["listeActualites"][0]["marqueLueSeulement"],
            true
        );
        assert!(backend.invoke_back());
        screen.settle(headless, |view| {
            view.ui.global::<UiSession>().get_detail_page() == DetailKind::None
        });
        assert!(!screen.records()[0].highlighted);

        // Messages: only the recipients of the session get the write action.
        screen.open(headless, "teachers");
        let writable = screen.records();
        assert!(writable
            .iter()
            .all(|row| [TEACHER, OTHER_TEACHER].contains(&row.title.as_str())));
        let teacher = writable
            .iter()
            .find(|row| row.title == TEACHER)
            .unwrap()
            .id
            .clone();
        backend.invoke_action("row".into(), teacher);
        assert_eq!(session.get_detail_page(), DetailKind::Compose);
        assert_eq!(session.get_recipient(), TEACHER);
        backend.invoke_edit("subject".into(), "Carnet de liaison".into());
        backend.invoke_edit("message".into(), "Bonjour, voici la question.".into());
        backend.invoke_action("send".into(), "".into());
        screen.settle(headless, |view| {
            view.destination() == "messages" && view.snackbar() == text("message-sent")
        });
        let sent = instance.writes("SaisieMessage");
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].tab, 131);
        assert_eq!(
            sent[0].data,
            json!({
                "objet": "Carnet de liaison",
                "contenu": "Bonjour, voici la question.",
                "listeDestinataires": [{"N": "3#dupas", "G": 3, "L": TEACHER}]
            })
        );
        // The other staff of the school is offered in the recipient picker.
        backend.invoke_action("compose".into(), "".into());
        backend.invoke_action("pick-recipient".into(), "".into());
        // The list was left with the teachers page; the live read lists recipients again.
        screen.settle(headless, |view| offers(view, STAFF));
        // The row names the recipient by its durable ID.
        let staff = session
            .get_sheet()
            .rows
            .iter()
            .find(|row| row.title == STAFF)
            .expect("a staff recipient")
            .id
            .clone();
        assert_eq!(
            staff,
            format!("recipient/{}", super::mapping::record_id(STAFF))
        );
        backend.invoke_action("detail-row".into(), staff);
        assert_eq!(session.get_recipient(), STAFF);
        backend.invoke_edit("subject".into(), "Absence".into());
        backend.invoke_edit(
            "message".into(),
            "Bonjour, je préviens de l'absence.".into(),
        );
        backend.invoke_action("send".into(), "".into());
        screen.settle(headless, |view| view.snackbar() == text("message-sent"));
        let sent = instance.writes("SaisieMessage");
        assert_eq!(sent.len(), 2);
        assert_eq!(
            sent[1].data["listeDestinataires"],
            json!([{"N": "34#hurault", "G": 34, "L": STAFF}])
        );
        // A refusal keeps the draft and names the refusal.
        instance.block.store(true, Ordering::SeqCst);
        backend.invoke_action("compose".into(), "".into());
        backend.invoke_action("pick-recipient".into(), "".into());
        screen.settle(headless, |view| offers(view, OTHER_TEACHER));
        let other = session
            .get_sheet()
            .rows
            .iter()
            .find(|row| row.title == OTHER_TEACHER)
            .unwrap()
            .id
            .clone();
        backend.invoke_action("detail-row".into(), other);
        backend.invoke_edit("subject".into(), "Refus".into());
        backend.invoke_edit("message".into(), "Ce message ne part pas.".into());
        backend.invoke_action("send".into(), "".into());
        screen.settle(headless, |view| {
            view.ui.global::<UiSession>().get_compose_error() == text("access-denied")
        });
        assert_eq!(session.get_detail_page(), DetailKind::Compose);
        assert_eq!(session.get_message(), "Ce message ne part pas.");
        assert!(backend.invoke_back());
        instance.block.store(false, Ordering::SeqCst);
        account
    };

    let scope = Scope {
        account: account.clone(),
        child: "student".into(),
    };
    {
        // A cold notification target opens its destination before any input.
        let screen = Screen::boot(
            online.clone(),
            Some(NotificationTarget {
                scope: scope.clone(),
                route: SchoolRoute::Grades(None),
            }),
        );
        screen.settle(headless, |view| {
            view.destination() == "grades" && view.records().len() >= 5
        });
        // A warm one opens a record of the same scope.
        screen.open(headless, "homework");
        let assignment = screen.records()[0].id.clone();
        crate::app::deliver_notification(
            &screen.ui,
            &NotificationTarget {
                scope: scope.clone(),
                route: SchoolRoute::Homework(Some(assignment.to_string())),
            },
        )
        .unwrap();
        let session = screen.ui.global::<UiSession>();
        screen.settle(headless, |view| {
            let session = view.ui.global::<UiSession>();
            session.get_sheet_open() && session.get_sheet().kind == DetailKind::Homework
        });
        assert!(!session.get_sheet().body.is_empty());
        // A page link opens in the active account; an unknown page changes nothing.
        crate::app::open_page(&screen.ui, "menus");
        screen.settle(headless, |view| view.destination() == "menus");
        crate::app::open_page(&screen.ui, "report");
        screen.settle(headless, |view| view.destination() == "menus");
        // Settings persist for the next start and reach the background sync.
        screen.open(headless, "settings");
        let backend = screen.ui.global::<Backend>();
        backend.invoke_action("row".into(), "notification-categories".into());
        backend.invoke_action("detail-row".into(), "notification/grades".into());
        assert!(backend.invoke_back());
        backend.invoke_action("row".into(), "sync-interval".into());
        backend.invoke_action("detail-row".into(), "sync-interval/30".into());
        screen.settle(headless, |view| {
            let startup = call(&runtime, online.startup()).unwrap();
            startup.sync_minutes == Some(30) && !view.busy()
        });
        let startup = call(&runtime, online.startup()).unwrap();
        let categories = startup.notification_categories.unwrap();
        assert!(!categories.contains("grades") && categories.contains("homework"));
        assert_eq!(
            services.scheduled.lock().unwrap().last(),
            Some(&Duration::from_secs(30 * 60))
        );
    }

    // A payload that is not a QR code, or a code that is not four digits, is
    // refused before any request.
    let logins = instance.identifications.lock().unwrap().len();
    for (payload, pin) in [("{}{}", PIN), (qr_code(false).as_str(), "12a4")] {
        assert!(matches!(
            call(
                &runtime,
                online.connect_qr(payload.into(), pin.into(), true)
            ),
            Err(ProviderError::InvalidCode)
        ));
    }
    assert_eq!(instance.identifications.lock().unwrap().len(), logins);
    // Two enrollments keep one application UUID and store the latest token.
    let first = call(
        &runtime,
        online.connect_qr(qr_code(false), PIN.into(), true),
    )
    .unwrap()
    .data;
    let uuid = stores.secrets.try_get(UUID_KEY).unwrap().unwrap();
    assert_eq!(uuid.len(), 36);
    assert_eq!(
        stores.accounts.credential(&first.id).unwrap(),
        Credential::MobileToken {
            token: "fixture-token-1".into(),
            application_uuid: uuid.clone(),
        }
    );
    let second = call(&runtime, online.connect_qr(qr_code(true), PIN.into(), true))
        .unwrap()
        .data;
    assert_eq!(stores.secrets.try_get(UUID_KEY).unwrap().unwrap(), uuid);
    assert_eq!(
        stores.accounts.credential(&second.id).unwrap(),
        Credential::MobileToken {
            token: "fixture-token-2".into(),
            application_uuid: uuid.clone(),
        }
    );
    // The sign-in, the interval change and the two enrollments asked for a
    // background sync, each with the interval saved at that time.
    assert_eq!(
        *services.scheduled.lock().unwrap(),
        [3600, 1800, 1800, 1800].map(Duration::from_secs).to_vec()
    );
    // The QR code asked for the espace page with its own option; the token
    // of a later start always asks for a direct sign-in.
    let enrolled: Vec<Value> = instance
        .identifications
        .lock()
        .unwrap()
        .iter()
        .filter(|(enrolled, _)| *enrolled)
        .map(|(_, data)| data.clone())
        .collect();
    assert_eq!(enrolled[0]["demandeConnexionAppliMobile"], true);
    assert_eq!(enrolled[0]["uuidAppliMobile"], uuid);
    let pages = Instance::direct_sign_in_pages(&transport);
    assert_eq!(pages, [false, false, true], "the espace pages so far");
    let fresh = provider(transport.clone(), &services, stores.clone());
    let client = call(&runtime, fresh.refresh_account(first.id.clone()))
        .unwrap()
        .expect("the token signs the saved account in again");
    assert_eq!(client.name, "Fixture text");
    let token = instance
        .identifications
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .1
        .clone();
    assert_eq!(token["enConnexionAppliMobile"], true);
    assert_eq!(token["uuidAppliMobile"], uuid);
    let pages = Instance::direct_sign_in_pages(&transport);
    assert_eq!(
        pages,
        [false, false, true, true],
        "the token signs in directly"
    );

    // The platform can save an account while the interface shows its welcome
    // screen. A page link then makes the controller read the saved accounts
    // again and open the page in what the start restores.
    {
        let late = isolated_stores();
        let screen = Screen::boot(provider(transport.clone(), &services, late.clone()), None);
        screen.settle(headless, |view| view.setup() == "welcome");
        call(&runtime, async {
            late.accounts
                .add(
                    Account::new("Fixture text", Space::Student, ADDRESS, "demo"),
                    &Credential::Password(PASSWORD.into()),
                )
                .unwrap()
        });
        let session = screen.ui.global::<UiSession>();
        assert_eq!(session.get_name(), "");
        crate::app::open_page(&screen.ui, "grades");
        screen.settle(headless, |view| {
            view.destination() == "grades" && session.get_name() == "Fixture text"
        });
        assert!(screen.records().len() >= 5);

        // The parent space takes the same form. Its account names several
        // children, so the sign-in ends on the child picker.
        let backend = screen.ui.global::<Backend>();
        backend.invoke_action("account".into(), "".into());
        backend.invoke_action("detail-primary".into(), "".into());
        screen.settle(headless, |view| view.setup() == "welcome");
        backend.invoke_action("setup".into(), "address".into());
        backend.invoke_edit("address".into(), ADDRESS.into());
        backend.invoke_action("submit-address".into(), "".into());
        screen.settle(headless, |view| view.setup() == "space");
        backend.invoke_action("space".into(), "parent".into());
        screen.settle(headless, |view| view.setup() == "credentials");
        backend.invoke_edit("username".into(), "demo".into());
        backend.invoke_edit("password".into(), PASSWORD.into());
        backend.invoke_edit("remember".into(), "yes".into());
        backend.invoke_action("connect".into(), "".into());
        screen.settle(headless, |view| {
            let session = view.ui.global::<UiSession>();
            session.get_sheet_open() && session.get_sheet().kind == DetailKind::Account
        });
        assert!(session.get_setup().is_empty());
        let child = session
            .get_sheet()
            .rows
            .iter()
            .find(|row| row.title == "Second student" && row.id.starts_with("child/"))
            .expect("the picker lists the children of the parent")
            .id
            .clone();
        backend.invoke_action("detail-row".into(), child);
        screen.settle(headless, |view| {
            session.get_name() == "Second student"
                && view.ui.global::<HomeData>().get_lessons().row_count() == 4
        });
    }

    // The document inbox is served by the live provider and keeps each source
    // row as a durable document record.
    let documents = call(
        &runtime,
        online.read(scope.clone(), ReadKey::Documents, ReadMode::Force),
    )
    .unwrap();
    let SchoolResource::Documents(documents) = documents.data else {
        panic!("the document read lists inbox documents")
    };
    assert_eq!(documents.len(), 4);
    assert!(documents.iter().all(|document| !document.id.is_empty()));
    assert!(documents.iter().all(|document| !document.title.is_empty()));
    assert!(documents.iter().any(|document| document.unread));
    assert!(documents
        .iter()
        .all(|document| document.attachment.name.is_empty()));
    assert_eq!(Instance::requests(&transport, "Casier"), 1);

    // A published report downloads through the authenticated session.
    let periods = call(
        &runtime,
        online.read(
            scope.clone(),
            ReadKey::Periods(PeriodTab::Reports),
            ReadMode::Force,
        ),
    )
    .unwrap();
    let SchoolResource::Periods(periods) = periods.data else {
        panic!("the period read lists periods")
    };
    let reference = periods[0].id.clone();
    let reports = call(
        &runtime,
        online.read(
            scope.clone(),
            ReadKey::Reports(Some(reference)),
            ReadMode::Force,
        ),
    )
    .unwrap();
    let SchoolResource::Reports(reports) = reports.data else {
        panic!("the report read lists reports")
    };
    let reference = reports[0]
        .document
        .as_ref()
        .expect("the captured report is published")
        .reference
        .clone()
        .expect("a report has a durable reference");
    let OpenFile::PrivatePath(path) = call(
        &runtime,
        online.file(scope.clone(), FileRequest::Report(reference)),
    )
    .unwrap() else {
        panic!("the provider answers with the file it downloaded")
    };
    assert_eq!(path, services.downloads().join("report.pdf"));
    let pdf = std::fs::read(&path).unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    // Only this application reads the download, on a desktop too.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    // Once from the interface, once from the provider itself.
    assert_eq!(Instance::requests(&transport, "GenerationPDF"), 2);
}

#[test]
fn a_long_download_name_is_cut_and_keeps_its_extension() {
    use super::reads::cache_name;

    assert_eq!(cache_name("notes.pdf"), "notes.pdf");
    let accented = format!("{}.pdf", "é".repeat(200));
    let kept = cache_name(&accented);
    assert!(kept.len() <= 255 && kept.ends_with(".pdf"), "{kept}");
    assert_eq!(cache_name(&"x".repeat(300)).len(), 255);
    // An extension as long as the limit leaves no stem: the name is cut whole.
    let long_extension = format!("a.{}", "x".repeat(255));
    assert_eq!(cache_name(&long_extension).len(), 255);
}

/// A row of a detail as the replays compare it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Row {
    group: String,
    title: String,
    subtitle: String,
    tag: String,
    id: String,
    outgoing: bool,
}

impl Row {
    fn new(group: &str, title: &str, subtitle: &str, tag: &str, id: &str) -> Self {
        Self {
            group: group.into(),
            title: title.into(),
            subtitle: subtitle.into(),
            tag: tag.into(),
            id: id.into(),
            outgoing: false,
        }
    }
}

/// The rows of the open detail.
fn rows(screen: &Screen) -> Vec<Row> {
    screen
        .ui
        .global::<UiSession>()
        .get_detail()
        .rows
        .iter()
        .map(|row| Row {
            group: row.group.to_string(),
            title: row.title.to_string(),
            subtitle: row.subtitle.to_string(),
            tag: row.tag.to_string(),
            id: row.id.to_string(),
            outgoing: row.outgoing,
        })
        .collect()
}

/// What the open article shows: its introduction, its paragraphs and its rows.
fn article(screen: &Screen) -> (String, String, Vec<Row>) {
    let detail = screen.ui.global::<UiSession>().get_detail();
    (
        detail.lead.to_string(),
        detail.body.to_string(),
        rows(screen),
    )
}

/// The answer the interface sends for the second slot of the survey.
fn survey_answer(rank: i64) -> Write {
    Write {
        function: "SaisieAccueil".into(),
        tab: 7,
        data: json!({"listeActualites": [{
            "N": "70#fixture-survey", "G": 0, "L": "Sortie au musée", "E": 2,
            "genrePublic": 0, "public": {"_T": 24, "V": {"N": "audience"}}, "lue": true,
            "listeQuestions": [{
                "N": "fixture-question", "G": 0, "E": 2, "genreReponse": 2,
                "reponse": {
                    "N": "fixture-answer", "avecReponse": true,
                    "valeurReponse": {"_T": 26, "V": format!("[{rank}]")}
                }
            }]
        }]}),
    }
}

/// Replays a student account whose news page holds a survey. As on an
/// instance, the list names the survey without its questions: the live read
/// asks for its detail, from the server and again from a page read out of the
/// cache, and the interface shows the question it can answer. Choosing an
/// option sends the answer the data layer builds, which acknowledges the
/// survey, and the page read again shows the answer saved.
pub(in crate::app) fn production_survey_shows_its_question_and_takes_an_answer(
    headless: &Headless,
) {
    let instance = Arc::new(Instance::new());
    instance.survey.store(true, Ordering::SeqCst);
    let services = Arc::new(RecordingServices::default());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let student = student_screen(&instance, &services, &runtime, SchoolRoute::News(None));
    let screen = &student.screen;
    let ui = &screen.ui;
    let backend = ui.global::<Backend>();
    let opened =
        |view: &Screen| view.ui.global::<UiSession>().get_detail_page() == DetailKind::Article;
    screen.settle(headless, |view| {
        view.destination() == "news" && view.records().len() == 2
    });
    let mut listed = screen.records();
    let survey = listed.remove(1);
    let news = listed.remove(0);
    assert_eq!(news.tag, text("unread"));
    assert_eq!(survey.tag, text("survey"));
    assert!(survey.highlighted, "the survey is not answered yet");
    let survey = survey.id;
    let questions = (
        "Choisissez le créneau de visite.".to_owned(),
        "Quel créneau préférez-vous ?".to_owned(),
        vec![
            Row::new(&text("survey"), "Créneau", &text("survey-hint"), "", ""),
            Row::new("", "Lundi 10 h", "", "", "vote-0"),
            Row::new("", "Mardi 14 h", "", "", "vote-1"),
            Row::new("", "Vendredi 9 h", "", "", "vote-2"),
        ],
    );
    let mut saved = questions.2.clone();
    saved[2].tag = text("selected");

    // A survey is acknowledged by its answers, never by opening it.
    backend.invoke_action("row".into(), survey.clone());
    screen.settle(headless, opened);
    assert_eq!(article(screen), questions);
    assert!(instance.writes("SaisieActualites").is_empty());
    assert!(screen.snackbar().is_empty());

    // A refused answer leaves the survey as it was.
    instance.refuse.store(true, Ordering::SeqCst);
    backend.invoke_action("detail-row".into(), "vote-0".into());
    screen.settle(headless, |view| view.snackbar() == text("access-denied"));
    assert_eq!(article(screen), questions);
    instance.refuse.store(false, Ordering::SeqCst);

    // The answer names the question and gives the rank of the option, from one.
    backend.invoke_action("detail-row".into(), "vote-1".into());
    screen.settle(headless, |view| view.snackbar() == text("vote-saved"));
    assert_eq!(
        instance.writes("SaisieAccueil"),
        vec![survey_answer(1), survey_answer(2)]
    );
    // The page read again shows the answer saved.
    assert_eq!(rows(screen), saved);

    // The answer acknowledged the survey.
    assert!(backend.invoke_back());
    screen.settle(headless, |view| {
        view.ui.global::<UiSession>().get_detail_page() == DetailKind::None
    });
    let mut listed = screen.records();
    let row = listed.remove(1);
    assert_eq!(row.tag, text("survey"));
    assert!(!row.highlighted);

    // Out of the cache, the page names the survey the same way: its
    // questions are asked for again, and the answer with them.
    screen.open(headless, "home");
    screen.open(headless, "news");
    assert_eq!(screen.records().len(), 2);
    backend.invoke_action("row".into(), survey.clone());
    screen.settle(headless, opened);
    assert_eq!(article(screen).2, saved);
    assert!(instance.writes("SaisieActualites").is_empty());

    // An item without a survey the interface can answer takes no answer.
    assert!(matches!(
        call(
            &runtime,
            student.online.write(
                student.scope.clone(),
                Mutation::Vote {
                    id: news.id.to_string(),
                    option: 0,
                }
            )
        ),
        Ok(WriteOutcome::Failed(ProviderError::Unsupported))
    ));
    assert_eq!(instance.writes("SaisieAccueil").len(), 2);
}

/// Replays a student account that opens a discussion it has not read and
/// answers it. Opening marks the discussion read with the request the data
/// layer builds; the reply names the message the server offers for it.
pub(in crate::app) fn production_thread_is_marked_read_and_answered(headless: &Headless) {
    let instance = Arc::new(Instance::new());
    instance.thread.store(true, Ordering::SeqCst);
    let services = Arc::new(RecordingServices::default());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let student = student_screen(&instance, &services, &runtime, SchoolRoute::Messages(None));
    let screen = &student.screen;
    let ui = &screen.ui;
    let backend = ui.global::<Backend>();
    let session = ui.global::<UiSession>();
    let read_state = Write {
        function: "SaisieMessage".into(),
        tab: 131,
        data: json!({
            "commande": "pourLu",
            "lu": true,
            "listePossessionsMessages": [{"N": "108#fixture-possession"}],
        }),
    };
    let teacher = Row {
        title: "M. PROFESSEUR M.".into(),
        subtitle: "Bonjour, la sortie au musée est confirmée.".into(),
        ..Row::default()
    };
    let mine = Row {
        title: "Fixture text".into(),
        subtitle: "Merci, nous serons là.".into(),
        outgoing: true,
        ..Row::default()
    };
    screen.settle(headless, |view| {
        view.destination() == "messages" && view.records().len() == 1
    });
    let mut listed = screen.records();
    let thread = listed.remove(0);
    assert_eq!(thread.title, "Sortie au musée");
    assert_eq!(thread.tag, "1", "one message is not read yet");
    assert!(thread.highlighted);

    // Opening the discussion marks it read, without a message sent for that.
    backend.invoke_action("row".into(), thread.id.clone());
    assert_eq!(session.get_detail_page(), DetailKind::Thread);
    assert_eq!(session.get_detail().action, text("reply"));
    screen.settle(headless, |view| {
        view.snackbar() == text("marked-read") && rows(view).len() == 1
    });
    assert_eq!(instance.writes("SaisieMessage"), vec![read_state.clone()]);
    assert_eq!(rows(screen), vec![teacher.clone()]);

    // The reply answers the message the server names for this session.
    backend.invoke_action("detail-primary".into(), "".into());
    assert_eq!(session.get_detail_page(), DetailKind::Compose);
    assert!(session.get_replying());
    assert_eq!(session.get_recipient(), "M. PROFESSEUR M.");
    assert_eq!(session.get_subject(), "Sortie au musée");
    backend.invoke_edit("message".into(), "Merci, nous serons là.".into());
    backend.invoke_action("send".into(), "".into());
    screen.settle(headless, |view| {
        view.destination() == "messages" && view.snackbar() == text("message-sent")
    });
    assert_eq!(
        instance.writes("SaisieMessage"),
        vec![
            read_state,
            Write {
                function: "SaisieMessage".into(),
                tab: 131,
                data: json!({
                    "contenu": "Merci, nous serons là.",
                    "messagePourReponse": {"N": THREAD_MESSAGE, "G": 0},
                }),
            },
        ]
    );
    // The discussion is read now, and lists the reply among its messages.
    screen.settle(headless, |view| !view.busy());
    let mut listed = screen.records();
    let row = listed.remove(0);
    assert!(!row.highlighted && row.tag.is_empty());
    backend.invoke_action("row".into(), thread.id.clone());
    screen.settle(headless, |view| !view.busy() && rows(view).len() == 2);
    assert_eq!(rows(screen), vec![teacher, mine]);
    assert_eq!(instance.writes("SaisieMessage").len(), 2);

    // A discussion whose messages name nothing to answer takes no reply.
    instance.no_reply_context.store(true, Ordering::SeqCst);
    let reply = |target: &str| Mutation::Send {
        target: MessageTarget::Reply(target.into()),
        subject: String::new(),
        body: "Sans réponse.".into(),
    };
    let scope = &student.scope;
    assert!(matches!(
        call(
            &runtime,
            student.online.write(scope.clone(), reply(&thread.id))
        ),
        Ok(WriteOutcome::Failed(ProviderError::Unsupported))
    ));
    assert_eq!(instance.writes("SaisieMessage").len(), 2);
    // Nor does a discussion the inbox does not hold, for a reply or for its
    // read state.
    assert!(matches!(
        call(
            &runtime,
            student.online.write(scope.clone(), reply("missing"))
        ),
        Ok(WriteOutcome::Failed(ProviderError::Unavailable))
    ));
    assert!(matches!(
        call(
            &runtime,
            student.online.write(
                scope.clone(),
                Mutation::ReadThread {
                    id: "missing".into(),
                }
            )
        ),
        Ok(WriteOutcome::Failed(ProviderError::Unavailable))
    ));

    // Without the right to messaging, the session offers neither the read
    // state of a discussion nor a reply.
    instance.messaging.store(false, Ordering::SeqCst);
    let silent = student_screen(&instance, &services, &runtime, SchoolRoute::Home);
    let session = silent.screen.ui.global::<UiSession>();
    silent.screen.settle(headless, |view| {
        view.ui.global::<UiSession>().get_name() == "Fixture text"
    });
    let roster = call(&runtime, silent.online.accounts()).unwrap().data;
    let access = &roster[0].children[0].access;
    assert_eq!(
        access.writes,
        [WriteKind::Homework, WriteKind::ReadNews, WriteKind::Vote]
            .into_iter()
            .collect()
    );
    assert!(!access.tabs.contains("messages"));
    assert!(!session.get_can_send());
}

/// A question of a survey as an instance writes it, with the answer given
/// so far.
fn question(mode: i64, answer: Value) -> Value {
    json!({
        "N": "question", "G": 0, "titre": "Short title",
        "texte": "<p>Which slot do you prefer?</p>", "genreReponse": mode,
        "listeChoix": {"_T": 24, "V": [{"L": "Monday"}, {"L": "Tuesday"}, {"L": "Wednesday"}]},
        "reponse": answer
    })
}

/// The questions of a survey, as a list that carries them already writes them.
fn questions(questions: Vec<Value>) -> Value {
    json!({"_T": 24, "V": questions})
}

/// An item of the news as the parser reads it from a list that carries
/// `questions` already, when it has any.
fn item(is_survey: bool, questions: Option<Value>) -> pronote_core::model::NewsItem {
    let mut row = survey_row();
    row["estSondage"] = json!(is_survey);
    if let Some(questions) = questions {
        row["listeQuestions"] = questions;
    }
    let mut news = parse::news(&json!({"listeModesAff": [
        {"G": 0, "listeActualites": [row]}
    ]}));
    news.modes.remove(0).items.remove(0)
}

#[test]
fn a_survey_shows_only_the_question_the_interface_can_answer() {
    let article = |is_survey: bool, questions: Option<Value>| {
        mapping::news(vec![item(is_survey, questions)])
            .pop()
            .expect("a published item")
    };
    let unanswered = json!({"avecReponse": false, "valeurReponse": {"_T": 26, "V": "[2]"}});

    // One single-choice question beside an introduction: the interface
    // answers it, and the article keeps both texts.
    let information = article(
        true,
        Some(questions(vec![
            json!({"N": "text", "texte": "<p>Choose a slot for the visit.</p>", "genreReponse": 0}),
            question(
                2,
                json!({"avecReponse": true, "valeurReponse": {"_T": 26, "V": "[2]"}}),
            ),
        ])),
    );
    let survey = information.survey.as_ref().expect("an answerable survey");
    assert_eq!(survey.question, "Short title");
    assert_eq!(survey.options, ["Monday", "Tuesday", "Wednesday"]);
    assert_eq!(survey.response, Some(1));
    assert_eq!(
        information.paragraphs,
        ["Choose a slot for the visit.", "Which slot do you prefer?"]
    );

    // The ranks of an answer arrive typed or plain, and start at one.
    for (answer, response) in [
        (json!({"avecReponse": true, "valeurReponse": [3]}), Some(2)),
        (json!({"avecReponse": true, "valeurReponse": 1}), Some(0)),
        (json!({"avecReponse": true, "valeurReponse": "2"}), Some(1)),
        // No answer, or a rank outside the choices, selects nothing.
        (unanswered.clone(), None),
        (
            json!({"avecReponse": true, "valeurReponse": {"_T": 26, "V": "[4]"}}),
            None,
        ),
        (
            json!({"avecReponse": true, "valeurReponse": {"_T": 26, "V": "[1..2]"}}),
            None,
        ),
        (Value::Null, None),
    ] {
        let shown = answer.to_string();
        assert_eq!(
            article(true, Some(questions(vec![question(2, answer)])))
                .survey
                .expect("one single-choice question")
                .response,
            response,
            "for {shown}"
        );
    }

    // Without a short title, the text of the question stands above the
    // options and is not repeated in the article.
    let untitled = {
        let mut untitled = question(2, unanswered.clone());
        untitled["titre"] = json!("");
        untitled
    };
    let information = article(true, Some(questions(vec![untitled])));
    assert_eq!(
        information
            .survey
            .as_ref()
            .map(|survey| survey.question.as_str()),
        Some("Which slot do you prefer?")
    );
    assert!(information.paragraphs.is_empty());

    // Everything the interface has no form for stays plain content.
    let without_choice = {
        let mut without_choice = question(2, unanswered.clone());
        without_choice["listeChoix"] = Value::Null;
        without_choice
    };
    for components in [
        // Several questions.
        vec![question(1, Value::Null), question(2, unanswered.clone())],
        // A free-text answer.
        vec![question(1, Value::Null)],
        // Several allowed choices.
        vec![question(3, unanswered.clone())],
        // No option to choose from.
        vec![without_choice],
    ] {
        let texts = components.len();
        let information = article(true, Some(questions(components)));
        assert!(information.survey.is_none());
        assert_eq!(information.paragraphs.len(), texts);
    }
    // The same question in an item that is not a survey.
    assert!(article(
        false,
        Some(questions(vec![question(2, unanswered.clone())]))
    )
    .survey
    .is_none());
    // A survey whose detail was not read yet.
    assert!(article(true, None).survey.is_none());
}

#[test]
fn an_answer_names_the_question_and_ranks_the_option_from_one() {
    use pronote_core::repository::SurveyAnswer;

    let single = || item(true, Some(questions(vec![question(2, Value::Null)])));
    for (option, rank) in [(0, 1), (2, 3)] {
        let answer = mapping::answer(&single(), option).expect("an answer");
        assert_eq!(answer.question.id, "question");
        assert_eq!(answer.answer, SurveyAnswer::Choice(vec![rank]));
    }
    // An option the survey does not list gives no answer.
    for option in [3, usize::MAX] {
        assert!(mapping::answer(&single(), option).is_none());
    }
    // Nor does an item the interface has no form for.
    assert!(mapping::answer(
        &item(true, Some(questions(vec![question(3, Value::Null)]))),
        0
    )
    .is_none());
    assert!(mapping::answer(
        &item(false, Some(questions(vec![question(2, Value::Null)]))),
        0
    )
    .is_none());
    assert!(mapping::answer(&item(true, None), 0).is_none());
}

#[test]
fn a_quiz_assignment_shows_no_done_switch() {
    let row = |quiz: bool| {
        let mut value = json!({
            "N": "147#a", "descriptif": "Exercises", "TAFFait": false, "PourLe": "22/09/2026"
        });
        if quiz {
            value["executionQCM"] = json!({"N": "105#q", "G": 0});
        }
        parse::homework(&json!({"ListeTravauxAFaire": {"_T": 24, "V": [value]}})).remove(0)
    };

    assert!(mapping::homework(vec![row(false)])[0].manual_switch);
    // The school takes no done state from the student for a quiz.
    assert!(!mapping::homework(vec![row(true)])[0].manual_switch);
}

#[test]
fn report_comments_keep_their_title_and_drop_repeats() {
    use pronote_core::text::RichText;

    fn comment(title: Option<&str>, text: &str) -> core::Appreciation {
        core::Appreciation {
            title: title.map(str::to_owned),
            text: RichText::from_plain(text),
            ..Default::default()
        }
    }
    // The demonstration account publishes the same comment twice for a
    // subject, and its two general comments under different titles.
    let card = core::ReportCard {
        rows: vec![core::ReportRow {
            appreciations: vec![
                comment(None, "Dans la moyenne."),
                comment(None, "Dans la moyenne."),
                comment(None, ""),
            ],
            ..Default::default()
        }],
        comments: vec![
            comment(Some("Appréciation CPE"), "Bons résultats."),
            comment(Some("Appréciation globale"), "Bons résultats."),
        ],
        ..Default::default()
    };

    let report = mapping::report(card, "157".into(), None, true);

    assert_eq!(report.subjects[0].comment, "Dans la moyenne.");
    assert_eq!(
        report.comment,
        "Appréciation CPE : Bons résultats.\nAppréciation globale : Bons résultats."
    );
}

/// A failure before a write goes out has a known outcome: nothing was sent.
/// The controller treats only a lost reply as uncertain, and an uncertain
/// message closes the messaging of its account.
#[test]
fn a_failure_before_the_write_went_out_is_not_uncertain() {
    let instance = Arc::new(Instance::new());
    let transport = Arc::new(MockTransport::new());
    // While it is set, every numbered request fails as on an instance that
    // cannot be reached.
    let down = Arc::new(AtomicBool::new(false));
    transport.route(
        {
            let down = down.clone();
            move |request| {
                request.method == Method::Post
                    && request.url.path().contains("/appelfonction/")
                    && down.load(Ordering::SeqCst)
            }
        },
        |_| MockReply::status(503),
    );
    instance.serve_on(transport.clone());
    // The provider alone: the writes go through it, with no interface.
    let services = Arc::new(RecordingServices::default());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let stores = isolated_stores();
    let online = provider(transport.clone(), &services, stores.clone());
    let account = call(&runtime, async {
        stores
            .accounts
            .add(
                Account::new("Fixture text", Space::Student, ADDRESS, "demo"),
                &Credential::Password(PASSWORD.into()),
            )
            .unwrap()
    });
    let scope = Scope {
        account: account.id,
        child: "student".into(),
    };
    let assignment = || Mutation::Homework {
        id: "not-an-assignment".into(),
        done: true,
    };

    down.store(true, Ordering::SeqCst);
    let outcome = call(&runtime, online.write(scope.clone(), assignment()));
    down.store(false, Ordering::SeqCst);

    assert!(
        matches!(outcome, Ok(WriteOutcome::Failed(ProviderError::Offline))),
        "{outcome:?}"
    );
    assert_eq!(
        Instance::requests(&transport, "SaisieTAFFaitEleve"),
        0,
        "nothing was sent while the instance could not be reached"
    );

    // With the instance back, the same write gets past its lookups.
    let outcome = call(&runtime, online.write(scope, assignment()));
    assert!(
        matches!(outcome, Ok(WriteOutcome::Failed(_))),
        "{outcome:?}"
    );
}

#[test]
fn restoring_a_saved_account_keeps_the_rotated_token_and_the_account_id() {
    let instance = Arc::new(Instance::new());
    let services = Arc::new(RecordingServices::default());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let stores = isolated_stores();
    let online = provider(instance.transport(), &services, stores.clone());
    let account = call(
        &runtime,
        online.connect_qr(qr_code(false), PIN.into(), true),
    )
    .unwrap()
    .data;
    let Credential::MobileToken {
        application_uuid, ..
    } = stores.accounts.credential(&account.id).unwrap()
    else {
        panic!("QR login saves a mobile token");
    };
    drop(online);
    *instance.rotated_token.lock().unwrap() = Some("rotated-token".into());
    let reopened = provider(instance.transport(), &services, stores.clone());
    call(&runtime, reopened.refresh_account(account.id.clone())).unwrap();
    assert_eq!(
        stores.accounts.credential(&account.id).unwrap(),
        Credential::MobileToken {
            token: "rotated-token".into(),
            application_uuid
        }
    );
    assert_eq!(stores.accounts.list().unwrap().len(), 1);
}

/// The background sync opens the page of an account with a mobile token with
/// the flag of a direct sign-in, as the interface does: an instance that
/// delegates its login to an ENT would otherwise send the session away.
#[test]
fn the_background_sync_opens_a_token_account_with_the_direct_sign_in_flag() {
    let instance = Arc::new(Instance::new());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let account = Account::new("Fixture text", Space::Student, ADDRESS, "demo");
    let token = Credential::MobileToken {
        token: "token".into(),
        application_uuid: "application".into(),
    };
    let password = Credential::Password("password".into());
    for (credential, direct) in [(&token, true), (&password, false)] {
        let transport = instance.transport();
        call(
            &runtime,
            crate::platform::sync::open_session(&account, credential, transport.clone()),
        )
        .unwrap();

        assert_eq!(
            Instance::direct_sign_in_pages(&transport),
            vec![direct],
            "{credential:?}"
        );
    }
}

/// A session the user chose not to keep has no entry in the account index.
/// Its copy of the records serves the reads of the cache, and once it ends
/// it reports its records as unavailable, not as refused.
#[test]
fn a_session_that_is_not_kept_keeps_its_copy_and_ends_as_unavailable() {
    let instance = Arc::new(Instance::new());
    let services = Arc::new(RecordingServices::default());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let online = provider(instance.transport(), &services, isolated_stores());
    let client = call(
        &runtime,
        online.connect(Credentials {
            address: ADDRESS.into(),
            username: "demo".into(),
            password: PASSWORD.into(),
            parent: false,
            remember: false,
        }),
    )
    .unwrap()
    .data;
    let scope = Scope {
        account: client.id,
        child: "student".into(),
    };
    let home = ReadKey::Home;

    call(
        &runtime,
        online.read(scope.clone(), home.clone(), ReadMode::Force),
    )
    .unwrap();
    // The account index does not know the account, and the copy of the
    // session still answers the reads of the cache.
    let stores = call(&runtime, online.stores()).unwrap();
    assert!(stores.accounts.get(&scope.account).is_err());
    let copy = call(&runtime, online.cached(&scope, &home)).unwrap();
    assert!(matches!(copy.data, SchoolResource::Home(_)));

    // Once the session ends, its records are unavailable.
    call(&runtime, async {
        online.connection(&scope.account).lock().await.signed = None;
    });
    assert!(matches!(
        call(&runtime, online.read(scope, home, ReadMode::Force)),
        Err(ProviderError::Unavailable)
    ));
}

/// A stored page kept after a failed refresh carries the cause. An instance
/// that could not serve it makes the copy offline for the interface, and any
/// other failure keeps its own meaning.
#[test]
fn a_stored_page_kept_after_a_failed_refresh_names_the_cause() {
    let cause = |error: &str| {
        super::reads::projected(
            pronote_core::repository::Fetched {
                data: (),
                freshness: pronote_core::repository::Freshness::Fresh,
                fetched_at: Utc::now(),
                refresh_error: Some(error.to_owned()),
                cache_error: None,
            },
            ReadMode::Normal,
            |_| SchoolResource::Teachers(Vec::new()),
        )
        .freshness
    };
    let offline = |freshness: Freshness| {
        matches!(
            freshness,
            Freshness::Stale {
                cause: Some(ProviderError::Offline),
                ..
            }
        )
    };

    // The text of an HTTP error is in capitals.
    assert!(offline(cause("HTTP 503")));
    assert!(offline(cause("network error: connection reset")));
    assert!(offline(cause("this account is offline")));
    assert!(matches!(
        cause("missing or invalid period reference"),
        Freshness::Stale {
            cause: Some(ProviderError::Unavailable),
            ..
        }
    ));
}

/// The transport of a live run, letting one identification through: a lost
/// session ends the run instead of signing in again.
struct SingleLogin(ReqwestTransport, AtomicUsize);

impl Transport for SingleLogin {
    fn request<'life0, 'async_trait>(
        &'life0 self,
        request: HttpRequest,
    ) -> std::pin::Pin<
        Box<dyn Future<Output = pronote_protocol::Result<Response>> + Send + 'async_trait>,
    >
    where
        'life0: 'async_trait,
    {
        Box::pin(async move {
            if request.method == Method::Post
                && request.url.path().contains("/appelfonction/")
                && serde_json::from_slice::<Value>(&request.body)
                    .is_ok_and(|frame| frame["id"] == "Identification")
                && self.1.fetch_add(1, Ordering::SeqCst) > 0
            {
                return Err(Error::Transport("the run already signed in once".into()));
            }
            self.0.request(request).await
        })
    }

    fn cookie_header(&self, url: &Url) -> Option<String> {
        self.0.cookie_header(url)
    }

    fn set_cookie(&self, url: &Url, name: &str, value: &str) {
        self.0.set_cookie(url, name, value);
    }

    fn clear_cookies(&self) {
        self.0.clear_cookies();
    }
}

/// Signs in to the public demonstration instance as the published student and
/// switches one assignment done and back, the only change its rules allow.
/// An assignment that asks for a submission has no manual switch, as in the
/// official client; when every assignment to do asks for one, nothing is
/// written and the run says so.
#[test]
#[ignore = "signs in to the public demonstration instance and switches one assignment; run with PRONOTE_DEMO=1 with --nocapture"]
fn the_demonstration_student_switches_one_assignment_and_back() {
    if std::env::var("PRONOTE_DEMO").as_deref() != Ok("1") {
        return;
    }
    let transport = Arc::new(SingleLogin(
        ReqwestTransportBuilder::new()
            .user_agent(DEFAULT_USER_AGENT)
            .accept_language(pronote_i18n::accept_language())
            .timeout(Some(Duration::from_secs(20)))
            .build()
            .unwrap(),
        AtomicUsize::new(0),
    ));
    let services = Arc::new(RecordingServices::default());
    let provider = Arc::new(LiveProvider::new(services.clone(), false, {
        let transport = transport.clone();
        move || Ok(transport.clone())
    }));
    assert!(provider.0.stores.set(Ok(isolated_stores())).is_ok());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let client = call(
        &runtime,
        provider.connect(Credentials {
            address: DEMO_ADDRESS.into(),
            username: "demonstration".into(),
            password: "pronotevs".into(),
            parent: false,
            remember: true,
        }),
    )
    .unwrap()
    .data;
    let scope = Scope {
        account: client.id.clone(),
        child: "student".into(),
    };
    eprintln!(
        "signed in as {} in {} on {}",
        client.name,
        client.establishment,
        provider.school_now(Some(&scope)).date()
    );
    assert!(client.children[0]
        .access
        .writes
        .contains(&WriteKind::Homework));
    // The assignments of the window around the school date, read again.
    let assignments = |today| match call(
        &runtime,
        provider.read(scope.clone(), ReadKey::Homework { today }, ReadMode::Force),
    )
    .unwrap()
    .data
    {
        SchoolResource::Homework(rows) => rows,
        _ => unreachable!("the homework read lists assignments"),
    };
    let today = provider.school_now(Some(&scope)).date();
    let rows = assignments(today);
    let mut switched = None;
    for row in rows.iter().filter(|row| !row.done) {
        let outcome = call(
            &runtime,
            provider.write(
                scope.clone(),
                Mutation::Homework {
                    id: row.id.clone(),
                    done: true,
                },
            ),
        );
        match outcome {
            Ok(WriteOutcome::Committed { .. }) => {
                eprintln!("marked done and acknowledged: {}", row.subject.name);
                switched = Some(row.id.clone());
                break;
            }
            // The repository offers no manual switch for this assignment.
            Ok(WriteOutcome::Failed(ProviderError::Forbidden)) => continue,
            other => panic!("marking {} done ended as {other:?}", row.subject.name),
        }
    }
    let pending = rows.iter().filter(|row| !row.done).count();
    let Some(id) = switched else {
        eprintln!(
            "none of the {pending} assignments to do has a manual switch; nothing was written"
        );
        assert_eq!(transport.1.load(Ordering::SeqCst), 1, "one sign-in");
        return;
    };
    let outcome = call(
        &runtime,
        provider.write(
            scope.clone(),
            Mutation::Homework {
                id: id.clone(),
                done: false,
            },
        ),
    );
    assert!(
        matches!(outcome, Ok(WriteOutcome::Committed { .. })),
        "putting the assignment back ended as {outcome:?}"
    );
    let done = assignments(today)
        .iter()
        .find(|row| row.id == id)
        .map(|row| row.done);
    eprintln!("done state of that assignment after the two writes: {done:?}");
    assert_eq!(transport.1.load(Ordering::SeqCst), 1, "one sign-in");
}

/// A provider over the replayed instance on a platform that opens the
/// browser of a portal sign-in.
fn portal_provider(
    transport: Arc<MockTransport>,
    services: &Arc<RecordingServices>,
    stores: Arc<Stores>,
) -> LiveProvider {
    let mut online = LiveProvider::new(services.clone(), false, move || Ok(transport.clone()));
    Arc::get_mut(&mut online.0)
        .expect("the provider is owned here")
        .portal = true;
    assert!(online.0.stores.set(Ok(stores)).is_ok());
    online
}

/// The mobile page of `space` on the replayed instance.
fn espace(space: Space) -> String {
    format!("{ADDRESS}{}", space.page(true))
}

/// What the browser read on `page`: the hand-off of a successful web
/// session for `login`.
fn signed_on(page: &str, login: &str, token: &str) -> PortalAnswer {
    PortalAnswer::Session(PortalSession {
        url: page.into(),
        cookies: "ielang=1036".into(),
        handoff: json!({
            "status": 0, "libelle": "PARENT Fanny", "login": login, "mdp": token
        })
        .to_string(),
    })
}

/// A successful hand-off for `login`, on the page of `space` after the
/// portal returned to it.
fn signed_in(space: Space, login: &str, token: &str) -> PortalAnswer {
    signed_on(&format!("{}?fd=1&ticket=ST-1", espace(space)), login, token)
}

/// What the browser read on the page of `space`: the hand-off `value`.
fn read_on(space: Space, value: &Value) -> PortalAnswer {
    PortalAnswer::Session(PortalSession {
        url: format!("{}?fd=1&ticket=ST-1", espace(space)),
        cookies: String::new(),
        handoff: value.to_string(),
    })
}

/// The cookies of a transaction, with their life in whole seconds.
fn cookies(transaction: &PortalSignIn) -> Vec<(&str, &str, &str, Option<u64>)> {
    transaction
        .cookies
        .iter()
        .map(|cookie| {
            (
                cookie.url.as_str(),
                cookie.name.as_str(),
                cookie.value.as_str(),
                cookie.lifetime.map(|life| life.as_secs()),
            )
        })
        .collect()
}

fn credentials(parent: bool, remember: bool) -> Credentials {
    Credentials {
        address: ADDRESS.into(),
        username: "demo".into(),
        password: PASSWORD.into(),
        parent,
        remember,
    }
}

/// Signs in through the portal for each way the browser can end. Every
/// failure is a distinct outcome and stores no account, and a page that is
/// not the espace gives none of its hand-off. A success signs in with the
/// token of the page under the identifier it names, as a QR code does.
#[test]
fn a_portal_sign_in_ends_with_a_distinct_outcome() {
    let instance = Arc::new(Instance::new());
    instance
        .delegated
        .store(DELEGATED_STUDENT, Ordering::SeqCst);
    instance
        .portal_tokens
        .lock()
        .unwrap()
        .push((PORTAL_LOGIN.into(), PORTAL_TOKEN.into()));
    let transport = instance.transport();
    let services = Arc::new(RecordingServices::default());
    let stores = isolated_stores();
    let online = portal_provider(transport.clone(), &services, stores.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    assert!(online.can_connect_portal());
    let student = Space::Student;
    for (answer, expected) in [
        // The browser ended without a hand-off.
        (
            PortalAnswer::Failure(PortalFailure::Closed),
            ProviderError::PortalCancelled,
        ),
        (
            PortalAnswer::Failure(PortalFailure::TimedOut),
            ProviderError::PortalTimedOut,
        ),
        (PortalAnswer::Unavailable, ProviderError::PortalUnavailable),
        (
            PortalAnswer::Failure(PortalFailure::Failed("the page renderer ended".into())),
            ProviderError::PortalFailed,
        ),
        // The instance refused its web session, or gave no token.
        (
            read_on(
                student,
                &json!({"status": 1, "message": "Identifiant ou mot de passe incorrect"}),
            ),
            ProviderError::PortalRefused,
        ),
        (
            read_on(student, &json!({"status": 0, "libelle": "PARENT Fanny"})),
            ProviderError::PortalNoToken,
        ),
        (
            read_on(
                student,
                &json!({"status": 0, "login": PORTAL_LOGIN, "mdp": ""}),
            ),
            ProviderError::PortalNoToken,
        ),
        (
            read_on(
                student,
                &json!({"status": 0, "login": "", "mdp": PORTAL_TOKEN}),
            ),
            ProviderError::PortalNoToken,
        ),
        (
            read_on(
                student,
                &json!({"status": 2, "login": PORTAL_LOGIN, "mdp": PORTAL_TOKEN}),
            ),
            ProviderError::PortalNoToken,
        ),
        (
            read_on(student, &json!("signed in")),
            ProviderError::PortalNoToken,
        ),
        (
            read_on(student, &json!(["status", 0])),
            ProviderError::PortalNoToken,
        ),
        (read_on(student, &json!(null)), ProviderError::PortalNoToken),
        // The hand-off came from another page: another origin, another
        // espace, a suffix of the path, plain HTTP, or no address.
        (
            signed_on(
                "https://ent.invalid/pronote/mobile.eleve.html",
                PORTAL_LOGIN,
                PORTAL_TOKEN,
            ),
            ProviderError::PortalPage,
        ),
        (
            signed_on(
                "https://fixture.invalid/pronote/mobile.parent.html",
                PORTAL_LOGIN,
                PORTAL_TOKEN,
            ),
            ProviderError::PortalPage,
        ),
        (
            signed_on(
                "https://fixture.invalid/pronote/mobile.eleve.html/",
                PORTAL_LOGIN,
                PORTAL_TOKEN,
            ),
            ProviderError::PortalPage,
        ),
        (
            signed_on(
                "http://fixture.invalid/pronote/mobile.eleve.html",
                PORTAL_LOGIN,
                PORTAL_TOKEN,
            ),
            ProviderError::PortalPage,
        ),
        (
            signed_on("about:blank", PORTAL_LOGIN, PORTAL_TOKEN),
            ProviderError::PortalPage,
        ),
        (
            signed_on("", PORTAL_LOGIN, PORTAL_TOKEN),
            ProviderError::PortalPage,
        ),
        // Not JSON.
        (
            PortalAnswer::Session(PortalSession {
                url: espace(student),
                cookies: String::new(),
                handoff: "<html>Signé</html>".into(),
            }),
            ProviderError::PortalNoToken,
        ),
    ] {
        services.portal_answers(answer);
        let outcome = call(&runtime, online.connect_portal(ADDRESS.into(), false, true));
        assert_eq!(outcome.err(), Some(expected), "{expected:?}");
        assert!(
            stores.accounts.list().unwrap().is_empty(),
            "{expected:?}: no account is stored"
        );
        assert!(
            services.scheduled.lock().unwrap().is_empty(),
            "{expected:?}: no sync is scheduled"
        );
    }
    // Each attempt opened the browser once, with the enrollment of the
    // official client: three cookies on the instance root, the espace with
    // `fd=1`, and a window that outlasts the cookies by a few seconds.
    let started = services.portal_started();
    assert!(started.len() > 10);
    let first = &started[0];
    let first_cookies = cookies(first);
    assert_eq!(first_cookies.len(), 3);
    assert_eq!(
        first_cookies[0],
        (
            "https://fixture.invalid/pronote/",
            "validationAppliMobile",
            CAS_TOKEN,
            Some(300_u64)
        )
    );
    assert_eq!(first_cookies[1].0, "https://fixture.invalid/pronote/");
    assert_eq!(first_cookies[1].1, "uuidAppliMobile");
    assert_eq!(first_cookies[1].3, Some(300));
    // The language cookie names the language of the interface as a number
    // the instance knows, and lasts a year.
    assert_eq!(first_cookies[2].0, "https://fixture.invalid/pronote/");
    assert_eq!(first_cookies[2].1, "ielang");
    assert!(first_cookies[2].2.bytes().all(|byte| byte.is_ascii_digit()));
    assert_eq!(first_cookies[2].3, Some(365_u64 * 24 * 60 * 60));
    assert_eq!(first.url, format!("{}?fd=1", espace(student)));
    assert_eq!(first.callback, espace(student));
    assert_eq!(
        first.timeout,
        ENROLLMENT_WINDOW.saturating_add(PORTAL_GRACE)
    );
    first.checked().unwrap();
    // Every attempt is the same enrollment.
    for transaction in &started {
        assert_eq!(transaction.url, first.url);
        assert_eq!(transaction.callback, first.callback);
        assert_eq!(transaction.timeout, first.timeout);
        assert_eq!(cookies(transaction)[..2], first_cookies[..2]);
    }
    let uuid = first.cookies[1].value.clone();

    // A successful hand-off signs the application in with the token of the
    // page, and the account keeps that token.
    services.portal_answers(signed_in(student, PORTAL_LOGIN, PORTAL_TOKEN));
    let client = call(&runtime, online.connect_portal(ADDRESS.into(), false, true))
        .unwrap()
        .data;
    let account = stores.accounts.selected().unwrap().unwrap();
    assert_eq!(account.id, client.id);
    assert_eq!(account.login, PORTAL_LOGIN);
    assert_eq!(account.space, student);
    assert_eq!(account.instance_url, ADDRESS);
    assert_eq!(account.display_name, "Fixture text");
    assert!(!client.parent && client.children.len() == 1);
    assert_eq!(
        stores.accounts.credential(&account.id).unwrap(),
        Credential::MobileToken {
            token: PORTAL_TOKEN.into(),
            application_uuid: uuid.clone()
        }
    );
    let identifications = instance.identifications.lock().unwrap();
    assert_eq!(identifications.len(), 1);
    let identification = &identifications[0].1;
    assert_eq!(identification["identifiant"], PORTAL_LOGIN);
    assert_eq!(identification["enConnexionAppliMobile"], true);
    assert_eq!(identification["demandeConnexionAppliMobile"], false);
    assert_eq!(identification["pourENT"], false);
    assert_eq!(identification["uuidAppliMobile"], uuid.as_str());
    drop(identifications);
    // The page of the account opened with the flag of a direct sign-in,
    // which a token needs on an instance that delegates its login.
    assert_eq!(Instance::direct_sign_in_pages(&transport), vec![true]);
    assert_eq!(
        *services.scheduled.lock().unwrap(),
        vec![Duration::from_secs(60 * 60)],
        "a kept account schedules the background sync"
    );

    // The instance refuses the application of the portal: the sign-in is
    // refused, and nothing is stored.
    instance.refuse_portal_token.store(true, Ordering::SeqCst);
    let refused = isolated_stores();
    let online = portal_provider(transport.clone(), &services, refused.clone());
    services.portal_answers(signed_in(student, PORTAL_LOGIN, PORTAL_TOKEN));
    assert_eq!(
        call(&runtime, online.connect_portal(ADDRESS.into(), false, true)).err(),
        Some(ProviderError::PortalRefused)
    );
    assert!(refused.accounts.list().unwrap().is_empty());
    instance.refuse_portal_token.store(false, Ordering::SeqCst);

    // A parent space of the portal ends on the child picker, as a password
    // sign-in does.
    instance.delegated.store(DELEGATED_PARENT, Ordering::SeqCst);
    let parent_login = "fixture-portal-parent";
    let parent_token = "fixture-portal-parent-token";
    instance
        .portal_tokens
        .lock()
        .unwrap()
        .push((parent_login.into(), parent_token.into()));
    let stores = isolated_stores();
    let online = portal_provider(transport.clone(), &services, stores.clone());
    services.portal_answers(signed_in(Space::Parent, parent_login, parent_token));
    let client = call(&runtime, online.connect_portal(ADDRESS.into(), true, true))
        .unwrap()
        .data;
    assert!(client.parent && client.children.len() == 2);
    let transaction = services.portal_started().pop().unwrap();
    assert_eq!(transaction.url, format!("{}?fd=1", espace(Space::Parent)));
    assert_eq!(transaction.callback, espace(Space::Parent));
    assert_eq!(
        stores.accounts.credential(&client.id).unwrap(),
        Credential::MobileToken {
            token: parent_token.into(),
            application_uuid: transaction.cookies[1].value.clone()
        }
    );
    // Beside the espace of the portal, the other espace takes a password
    // as before, and a sign-in through the portal is refused for it.
    instance
        .delegated
        .store(DELEGATED_STUDENT, Ordering::SeqCst);
    assert_eq!(
        call(&runtime, online.login_spaces(ADDRESS.into())).unwrap(),
        SignInSpaces {
            direct: vec![true],
            delegated: vec![false]
        }
    );
    assert_eq!(
        call(&runtime, online.connect(credentials(false, true))).unwrap_err(),
        ProviderError::Unsupported
    );
    assert!(
        call(&runtime, online.connect(credentials(true, true)))
            .unwrap()
            .data
            .parent
    );
    assert_eq!(
        call(&runtime, online.connect_portal(ADDRESS.into(), true, true)).unwrap_err(),
        ProviderError::DelegatedSignIn
    );

    // An instance that delegates its login but publishes no token for a
    // mobile enrollment offers no way through the portal.
    instance
        .delegated
        .store(DELEGATED_WITHOUT_TOKEN, Ordering::SeqCst);
    assert_eq!(
        call(&runtime, online.login_spaces(ADDRESS.into())).unwrap(),
        SignInSpaces {
            direct: vec![true],
            delegated: vec![]
        }
    );
    assert_eq!(
        call(&runtime, online.connect_portal(ADDRESS.into(), false, true)).unwrap_err(),
        ProviderError::DelegatedSignIn
    );
    instance
        .delegated
        .store(DELEGATED_WITHOUT_TOKEN | DELEGATED_PARENT, Ordering::SeqCst);
    assert_eq!(
        call(&runtime, online.login_spaces(ADDRESS.into())).unwrap_err(),
        ProviderError::DelegatedSignIn
    );
    let before = services.portal_started().len();
    assert_eq!(
        call(&runtime, online.connect_portal(ADDRESS.into(), true, true)).unwrap_err(),
        ProviderError::DelegatedSignIn,
        "and no browser opens for it"
    );
    assert_eq!(services.portal_started().len(), before);
}

/// Drives the welcome screen to the portal of the student espace.
fn to_portal(headless: &Headless, screen: &Screen) {
    screen.settle(headless, |view| view.setup() == "welcome");
    let backend = screen.ui.global::<Backend>();
    backend.invoke_action("setup".into(), "address".into());
    backend.invoke_edit("address".into(), ADDRESS.into());
    backend.invoke_action("submit-address".into(), "".into());
    screen.settle(headless, |view| view.setup() == "space");
    backend.invoke_action("space".into(), "student".into());
    screen.settle(headless, |view| view.setup() == "portal");
}

/// Signs in through the portal from the welcome screen. The account opens
/// again at a later start with its token alone, as a QR account does.
pub(in crate::app) fn production_portal_sign_in_enrolls_and_reopens_by_token(headless: &Headless) {
    let instance = Arc::new(Instance::new());
    instance
        .delegated
        .store(DELEGATED_STUDENT, Ordering::SeqCst);
    instance
        .portal_tokens
        .lock()
        .unwrap()
        .push((PORTAL_LOGIN.into(), PORTAL_TOKEN.into()));
    let transport = instance.transport();
    let services = Arc::new(RecordingServices::default());
    let stores = isolated_stores();
    let online = Arc::new(portal_provider(
        transport.clone(),
        &services,
        stores.clone(),
    ));
    {
        let screen = Screen::boot(online.clone(), None);
        let session = screen.ui.global::<UiSession>();
        to_portal(headless, &screen);
        // Both espaces are offered. The student one is marked as signing in
        // through the portal, and the parent one takes a password as before.
        assert!(session.get_student_space() && session.get_student_delegated());
        assert!(session.get_parent_space() && !session.get_parent_delegated());
        assert!(session.get_portal());
        assert!(session.get_setup_error().is_empty());
        services.portal_answers(signed_in(Space::Student, PORTAL_LOGIN, PORTAL_TOKEN));
        let backend = screen.ui.global::<Backend>();
        backend.invoke_edit("remember".into(), "yes".into());
        backend.invoke_action("connect-portal".into(), "".into());
        screen.settle(headless, |view| view.setup() == "success");
        assert!(!session.get_portal());
        let account = stores.accounts.selected().unwrap().unwrap();
        assert_eq!(account.login, PORTAL_LOGIN);
        assert!(matches!(
            stores.accounts.credential(&account.id).unwrap(),
            Credential::MobileToken { .. }
        ));
        assert_eq!(
            *services.scheduled.lock().unwrap(),
            vec![Duration::from_secs(60 * 60)]
        );
        backend.invoke_action("setup".into(), "finish".into());
        screen.settle(headless, |view| {
            view.ui.global::<HomeData>().get_lessons().row_count() == 6
                && session.get_name() == "Fixture text"
        });
    }
    // A later start opens the page of the account with its token, on a
    // platform without a browser.
    let later = Arc::new(RecordingServices::default());
    let screen = Screen::boot(provider(transport.clone(), &later, stores.clone()), None);
    screen.settle(headless, |view| {
        view.ui.global::<HomeData>().get_lessons().row_count() == 6
            && view.ui.global::<UiSession>().get_name() == "Fixture text"
    });
    assert!(later.portal_started().is_empty(), "no browser opens");
    let identifications = instance.identifications.lock().unwrap();
    assert_eq!(
        identifications.len(),
        2,
        "one sign-in with the token of the page, one with the token kept"
    );
    assert_eq!(identifications[1].1["identifiant"], PORTAL_LOGIN);
    assert_eq!(identifications[1].1["enConnexionAppliMobile"], true);
    assert_eq!(
        Instance::direct_sign_in_pages(&transport),
        vec![true, true],
        "both open the page of the account with the flag of a direct sign-in"
    );
}

/// Each way a portal sign-in ends shows on its screen: a browser the user
/// closed is not an error, and every failure names its cause.
pub(in crate::app) fn production_portal_reports_each_outcome_on_its_screen(headless: &Headless) {
    let instance = Arc::new(Instance::new());
    instance
        .delegated
        .store(DELEGATED_STUDENT, Ordering::SeqCst);
    let transport = instance.transport();
    let services = Arc::new(RecordingServices::default());
    let stores = isolated_stores();
    let online = Arc::new(portal_provider(
        transport.clone(),
        &services,
        stores.clone(),
    ));
    let screen = Screen::boot(online.clone(), None);
    let backend = screen.ui.global::<Backend>();
    let session = screen.ui.global::<UiSession>();
    to_portal(headless, &screen);
    for (answer, notice, error) in [
        // A portal the user closed is the user's choice: a neutral line,
        // and the portal opens again from the same screen.
        (
            PortalAnswer::Failure(PortalFailure::Closed),
            "portal-cancelled",
            "",
        ),
        (
            PortalAnswer::Failure(PortalFailure::TimedOut),
            "",
            "portal-timeout",
        ),
        (PortalAnswer::Unavailable, "", "portal-unavailable"),
        (
            PortalAnswer::Failure(PortalFailure::Failed(
                "the portal left the secure connection".into(),
            )),
            "",
            "portal-failed",
        ),
        (
            signed_on(
                "https://ent.invalid/pronote/mobile.eleve.html",
                PORTAL_LOGIN,
                PORTAL_TOKEN,
            ),
            "",
            "portal-page",
        ),
        (
            read_on(
                Space::Student,
                &json!({"status": 1, "message": "Identifiant ou mot de passe incorrect"}),
            ),
            "",
            "portal-refused",
        ),
        (
            read_on(
                Space::Student,
                &json!({"status": 0, "libelle": "PARENT Fanny"}),
            ),
            "",
            "portal-no-token",
        ),
    ] {
        services.portal_answers(answer.clone());
        backend.invoke_action("connect-portal".into(), "".into());
        // The connecting screen ends on the portal again.
        headless
            .wait_until(Instant::now() + Duration::from_secs(15), || {
                Ok(session.get_setup() == "portal")
            })
            .unwrap();
        assert_eq!(
            session.get_setup_notice(),
            if notice.is_empty() {
                "".to_owned()
            } else {
                text(notice)
            },
            "{answer:?}"
        );
        assert_eq!(
            session.get_setup_error(),
            if error.is_empty() {
                "".to_owned()
            } else {
                text(error)
            },
            "{answer:?}"
        );
        // The portal opens again from here.
        assert!(session.get_portal());
        assert!(stores.accounts.list().unwrap().is_empty(), "{answer:?}");
    }
    // The portal that closed left no notice once another outcome replaced it.
    backend.invoke_action("cancel-portal".into(), "".into());
    assert_eq!(screen.setup(), "space");
}

/// A transport over the replayed instance that holds its first request of
/// a function until the scenario releases it. The hold waits outside the
/// instance, which answers the other requests meanwhile: a retry goes on
/// while the first sign-in stands.
struct Held {
    inner: Arc<MockTransport>,
    /// Set once a request was held.
    holding: AtomicBool,
    /// Says that a request reached the gate.
    arrived: std::sync::mpsc::Sender<()>,
    /// Lets the held request go.
    release: tokio::sync::Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
}

impl Transport for Held {
    fn request<'life0, 'async_trait>(
        &'life0 self,
        request: HttpRequest,
    ) -> std::pin::Pin<
        Box<dyn Future<Output = pronote_protocol::Result<Response>> + Send + 'async_trait>,
    >
    where
        'life0: 'async_trait,
    {
        Box::pin(async move {
            if request.url.path().contains("/appelfonction/")
                && !self.holding.swap(true, Ordering::SeqCst)
            {
                let _ = self.arrived.send(());
                let mut release = self.release.lock().await;
                if let Some(release) = release.as_mut() {
                    let _ = release.await;
                }
            }
            self.inner.request(request).await
        })
    }

    fn cookie_header(&self, url: &Url) -> Option<String> {
        self.inner.cookie_header(url)
    }

    fn set_cookie(&self, url: &Url, name: &str, value: &str) {
        self.inner.set_cookie(url, name, value)
    }

    fn clear_cookies(&self) {
        self.inner.clear_cookies()
    }
}

/// The scenario's side of a [`Held`] transport.
struct Gate {
    release: Option<tokio::sync::oneshot::Sender<()>>,
    arrived: std::sync::mpsc::Receiver<()>,
}

impl Gate {
    /// Puts the gate in front of the instance: the transport the provider
    /// uses, and the transport of the instance for what it recorded.
    fn around(instance: &Arc<Instance>) -> (Arc<Held>, Arc<MockTransport>, Self) {
        let inner = instance.transport();
        let (release, released) = tokio::sync::oneshot::channel();
        let (arrived, waited) = std::sync::mpsc::channel();
        let held = Arc::new(Held {
            inner: inner.clone(),
            holding: AtomicBool::new(false),
            arrived,
            release: tokio::sync::Mutex::new(Some(released)),
        });
        (
            held,
            inner,
            Self {
                release: Some(release),
                arrived: waited,
            },
        )
    }

    /// Waits until a request reached the gate.
    fn reached(&self) {
        self.arrived
            .recv_timeout(Duration::from_secs(15))
            .expect("a request of the sign-in reached the gate");
    }

    /// Lets the held request go.
    fn release(&mut self) {
        self.release
            .take()
            .expect("held once")
            .send(())
            .expect("the held request still waits");
    }
}

/// A provider over `held` on the given stores.
fn held_provider(
    held: Arc<Held>,
    services: &Arc<RecordingServices>,
    stores: Arc<Stores>,
) -> Arc<LiveProvider> {
    let live = LiveProvider::new(services.clone(), false, move || {
        Ok(held.clone() as Arc<dyn Transport>)
    });
    assert!(live.0.stores.set(Ok(stores)).is_ok());
    Arc::new(live)
}

/// Drives the welcome screen to the form for a password, and fills it.
fn to_credentials(headless: &Headless, screen: &Screen, remember: bool) {
    screen.settle(headless, |view| view.setup() == "welcome");
    let backend = screen.ui.global::<Backend>();
    backend.invoke_action("setup".into(), "address".into());
    backend.invoke_edit("address".into(), ADDRESS.into());
    backend.invoke_action("submit-address".into(), "".into());
    screen.settle(headless, |view| view.setup() == "space");
    backend.invoke_action("space".into(), "student".into());
    screen.settle(headless, |view| view.setup() == "credentials");
    backend.invoke_edit("username".into(), "demo".into());
    backend.invoke_edit(
        "remember".into(),
        if remember { "yes" } else { "no" }.into(),
    );
}

/// Types the password and connects.
fn connect(screen: &Screen) {
    let backend = screen.ui.global::<Backend>();
    backend.invoke_edit("password".into(), PASSWORD.into());
    backend.invoke_action("connect".into(), "".into());
}

/// Waits until `count` kept accounts scheduled their sync, which a sign-in
/// does last, and lets the interface take their replies.
fn synced(headless: &Headless, services: &RecordingServices, count: usize) {
    headless
        .wait_until(Instant::now() + Duration::from_secs(15), || {
            Ok(services.scheduled.lock().unwrap().len() == count)
        })
        .expect("the sign-ins ended");
    headless.advance(200);
}

/// Waits until the provider holds a session for `count` accounts, and lets
/// the interface take their replies.
fn opened(headless: &Headless, online: &LiveProvider, count: usize) {
    headless
        .wait_until(Instant::now() + Duration::from_secs(15), || {
            Ok(online.0.connections.lock().unwrap().len() == count)
        })
        .expect("the sign-ins ended");
    headless.advance(200);
}

/// A sign-in is never cut. One that ends after the user left its screen, or
/// after the interface reported a timeout, saves its account as it was
/// asked to and the list of accounts says so. A retry adds no second
/// account, and a session the user chose not to keep leaves nothing.
pub(in crate::app) fn production_sign_in_that_ends_late_keeps_the_list_current(
    headless: &Headless,
) {
    let instance = Arc::new(Instance::new());
    let services = Arc::new(RecordingServices::default());

    // The user goes back to the form while the sign-in runs.
    let (held, _transport, mut gate) = Gate::around(&instance);
    let stores = isolated_stores();
    let online = held_provider(held, &services, stores.clone());
    {
        let screen = Screen::boot(online.clone(), None);
        let backend = screen.ui.global::<Backend>();
        let session = screen.ui.global::<UiSession>();
        to_credentials(headless, &screen, true);
        connect(&screen);
        gate.reached();
        assert_eq!(screen.setup(), "connecting");
        assert!(services.scheduled.lock().unwrap().is_empty());
        backend.invoke_back();
        assert_eq!(screen.setup(), "credentials");
        assert!(stores.accounts.list().unwrap().is_empty());
        gate.release();
        // The account is saved, and the picker of accounts lists it. The
        // screen stays where the user left it and reports no failure.
        let rows = screen.pick_accounts(headless, 1);
        let account = stores.accounts.selected().unwrap().unwrap();
        assert_eq!(rows[0].id, format!("account/{}", account.id));
        assert_eq!(rows[0].title, "Fixture text · demo");
        assert_eq!(screen.setup(), "credentials");
        assert!(session.get_setup_error().is_empty());
        assert_eq!(
            stores.accounts.credential(&account.id).unwrap(),
            Credential::Password(PASSWORD.into())
        );
        assert_eq!(
            *services.scheduled.lock().unwrap(),
            vec![Duration::from_secs(60 * 60)]
        );
    }

    // The interface reports a timeout while the sign-in is held. The user
    // tries again before the first one ends: the account is one, and the
    // screen takes back the timeout once the first sign-in ended.
    let (held, _transport, mut gate) = Gate::around(&instance);
    let stores = isolated_stores();
    let mut short = held_provider(held, &services, stores.clone());
    let inner = Arc::get_mut(&mut short).expect("the provider is owned here");
    Arc::get_mut(&mut inner.0)
        .expect("the inner provider is owned here")
        .sign_in_time = Duration::from_secs(1);
    let held = short;
    let synced_before = services.scheduled.lock().unwrap().len();
    {
        let screen = Screen::boot(held.clone(), None);
        let session = screen.ui.global::<UiSession>();
        to_credentials(headless, &screen, true);
        connect(&screen);
        gate.reached();
        headless.advance(1_100);
        assert_eq!(screen.setup(), "credentials");
        assert_eq!(session.get_setup_error(), text("request-timeout"));
        assert!(stores.accounts.list().unwrap().is_empty());
        // A retry before the held sign-in ends.
        connect(&screen);
        screen.settle(headless, |view| view.setup() == "success");
        let retry = stores.accounts.selected().unwrap().unwrap().id;
        assert_eq!(session.get_setup_error(), "");
        gate.release();
        // Both sign-ins ended.
        synced(headless, &services, synced_before + 2);
        assert_eq!(
            stores.accounts.list().unwrap().len(),
            1,
            "the retry added no second account"
        );
        assert_eq!(screen.setup(), "success");
        assert_eq!(session.get_name(), "Fixture text");
        let rows = screen.pick_accounts(headless, 1);
        assert_eq!(rows[0].id, format!("account/{retry}"));
    }

    // The held sign-in ends after the timeout was reported, with nobody
    // retrying: its account is saved, the picker lists it, and the screen
    // takes back the timeout.
    let (held, _transport, mut gate) = Gate::around(&instance);
    let stores = isolated_stores();
    let mut short = held_provider(held, &services, stores.clone());
    let inner = Arc::get_mut(&mut short).expect("the provider is owned here");
    Arc::get_mut(&mut inner.0)
        .expect("the inner provider is owned here")
        .sign_in_time = Duration::from_secs(1);
    let held = short;
    let synced_before = services.scheduled.lock().unwrap().len();
    {
        let screen = Screen::boot(held.clone(), None);
        let session = screen.ui.global::<UiSession>();
        to_credentials(headless, &screen, true);
        connect(&screen);
        gate.reached();
        headless.advance(1_100);
        assert_eq!(screen.setup(), "credentials");
        assert_eq!(session.get_setup_error(), text("request-timeout"));
        assert!(stores.accounts.list().unwrap().is_empty());
        gate.release();
        synced(headless, &services, synced_before + 1);
        let rows = screen.pick_accounts(headless, 1);
        let account = stores.accounts.selected().unwrap().unwrap();
        assert_eq!(rows[0].id, format!("account/{}", account.id));
        // The screen takes back the timeout it reported.
        assert_eq!(screen.setup(), "credentials");
        assert!(session.get_setup_error().is_empty());
        assert_eq!(stores.accounts.list().unwrap().len(), 1);
    }

    // A sign-in the user chose not to keep stores nothing, and lists
    // nothing once it ends.
    let (held, _transport, mut gate) = Gate::around(&instance);
    let stores = isolated_stores();
    let online = held_provider(held, &services, stores.clone());
    {
        let screen = Screen::boot(online.clone(), None);
        let backend = screen.ui.global::<Backend>();
        to_credentials(headless, &screen, false);
        connect(&screen);
        gate.reached();
        backend.invoke_back();
        gate.release();
        opened(headless, &online, 1);
        assert!(stores.accounts.list().unwrap().is_empty());
        assert!(screen.account_rows().is_empty());
        let synced_before = services.scheduled.lock().unwrap().len();
        headless.advance(200);
        assert!(screen.account_rows().is_empty());
        assert_eq!(services.scheduled.lock().unwrap().len(), synced_before);
        assert_eq!(screen.setup(), "credentials");
    }
}

/// Removing an account takes its credential and its saved data away, drops
/// what the provider kept for it, and stops the periodic sync once no account
/// is left. A session the user chose not to keep is only dropped.
#[test]
fn removing_an_account_takes_its_data_away_and_stops_the_sync_of_the_last_one() {
    let instance = Arc::new(Instance::new());
    let services = Arc::new(RecordingServices::default());
    let stores = isolated_stores();
    let online = provider(instance.transport(), &services, stores.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let student = call(&runtime, online.connect(credentials(false, true)))
        .unwrap()
        .data;
    let parent = call(&runtime, online.connect(credentials(true, true)))
        .unwrap()
        .data;
    assert_eq!(call(&runtime, online.accounts()).unwrap().data.len(), 2);

    call(&runtime, online.remove_account(student.id.clone())).unwrap();
    let left = stores.accounts.list().unwrap();
    assert_eq!(
        left.iter().map(|row| &row.id).collect::<Vec<_>>(),
        [&parent.id]
    );
    assert!(stores.accounts.credential(&student.id).is_err());
    assert_eq!(services.cancelled.load(Ordering::SeqCst), 0);
    assert_eq!(call(&runtime, online.accounts()).unwrap().data.len(), 1);

    // The last account: the periodic sync stops.
    call(&runtime, online.remove_account(parent.id.clone())).unwrap();
    assert!(stores.accounts.list().unwrap().is_empty());
    assert_eq!(services.cancelled.load(Ordering::SeqCst), 1);
    assert!(call(&runtime, online.accounts()).unwrap().data.is_empty());

    // A session the user chose not to keep saved nothing: it is only dropped.
    let temporary = call(&runtime, online.connect(credentials(false, false)))
        .unwrap()
        .data;
    call(&runtime, online.remove_account(temporary.id.clone())).unwrap();
    assert!(stores.accounts.list().unwrap().is_empty());
    assert_eq!(services.cancelled.load(Ordering::SeqCst), 1);
}

/// A sign-in of a saved account with a credential that changed, as the token
/// an instance issues again, keeps that account: the list never holds it
/// twice, and the stored credential is the new one.
#[test]
fn a_sign_in_with_a_changed_credential_keeps_the_saved_account() {
    let instance = Arc::new(Instance::new());
    instance
        .delegated
        .store(DELEGATED_STUDENT, Ordering::SeqCst);
    instance
        .portal_tokens
        .lock()
        .unwrap()
        .push((PORTAL_LOGIN.into(), PORTAL_TOKEN.into()));
    let services = Arc::new(RecordingServices::default());
    let stores = isolated_stores();
    let online = portal_provider(instance.transport(), &services, stores.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let student = Space::Student;

    services.portal_answers(signed_in(student, PORTAL_LOGIN, PORTAL_TOKEN));
    let first = call(&runtime, online.connect_portal(ADDRESS.into(), false, true))
        .unwrap()
        .data
        .id;

    // The instance issues another token for the same login.
    instance
        .portal_tokens
        .lock()
        .unwrap()
        .push((PORTAL_LOGIN.into(), "a-second-token".into()));
    services.portal_answers(signed_in(student, PORTAL_LOGIN, "a-second-token"));
    let again = call(&runtime, online.connect_portal(ADDRESS.into(), false, true))
        .unwrap()
        .data
        .id;

    assert_eq!(first, again);
    assert_eq!(stores.accounts.list().unwrap().len(), 1);
    assert!(matches!(
        stores.accounts.credential(&first).unwrap(),
        Credential::MobileToken {
            ref token,
            ..
        } if token == "a-second-token"
    ));
}

/// A sign-in with the credential of an account that is saved keeps that
/// account: the list never holds it twice. A session the user chose not to
/// keep is never the saved one.
#[test]
fn a_sign_in_to_a_saved_account_keeps_that_account() {
    let instance = Arc::new(Instance::new());
    let services = Arc::new(RecordingServices::default());
    let stores = isolated_stores();
    let online = provider(instance.transport(), &services, stores.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let first = call(&runtime, online.connect(credentials(false, true)))
        .unwrap()
        .data
        .id;
    let again = call(&runtime, online.connect(credentials(false, true)))
        .unwrap()
        .data
        .id;
    assert_eq!(first, again);
    assert_eq!(stores.accounts.list().unwrap().len(), 1);
    // The parent space keeps the identity of each child across a new
    // sign-in: the cache and the history of syncs of a child follow it.
    let user = parse::user(&instance.user(Space::Parent));
    let parent = call(&runtime, online.connect(credentials(true, true)))
        .unwrap()
        .data
        .id;
    let first_child = child_id(
        &stores
            .accounts
            .account_for_child(&parent, &user, 0)
            .unwrap(),
    );
    let again = call(&runtime, online.connect(credentials(true, true)))
        .unwrap()
        .data
        .id;
    assert_eq!(parent, again);
    assert_eq!(stores.accounts.list().unwrap().len(), 2);
    assert_eq!(
        child_id(
            &stores
                .accounts
                .account_for_child(&parent, &user, 0)
                .unwrap()
        ),
        first_child
    );
    // Not kept: a session of its own, and nothing stored for it.
    let temporary = call(&runtime, online.connect(credentials(false, false)))
        .unwrap()
        .data
        .id;
    assert_ne!(first, temporary);
    assert_eq!(stores.accounts.list().unwrap().len(), 2);
}

#[test]
fn same_name_grading_services_keep_their_own_assignments() {
    // All the subject names in the sanitised capture are identical.
    let parsed = parse::grades(&captured("DernieresNotes_student"));
    let expected = parsed.assignments.len();
    let grades = mapping::grades(parsed, "term".into());
    let distinct = grades
        .subjects
        .iter()
        .map(|row| &row.subject.id)
        .collect::<HashSet<_>>();
    assert_eq!(distinct.len(), grades.subjects.len());
    assert!(
        grades
            .subjects
            .iter()
            .filter(|row| !row.grades.is_empty())
            .count()
            > 1
    );
    let marks = grades
        .subjects
        .iter()
        .flat_map(|row| &row.grades)
        .collect::<Vec<_>>();
    assert_eq!(marks.len(), expected);
    assert!(marks
        .iter()
        .any(|row| row.minimum == Some(3.0) && row.maximum == Some(19.0)));
}

#[test]
fn dashboard_links_keep_contact_notes_and_only_open_https() {
    let links = mapping::school_links(
        [
            "https://school.example/help",
            "javascript:void(0)",
            "https://name@school.example",
            "",
        ]
        .into_iter()
        .map(|url| core::UsefulLink {
            label: "Office".into(),
            url: Some(url.into()),
            ..Default::default()
        })
        .collect(),
    );
    assert_eq!(links.len(), 4);
    assert_eq!(links[0].url, "https://school.example/help");
    assert!(links[1..].iter().all(|row| row.url.is_empty()));
}
