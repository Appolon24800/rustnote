//! Opt-in tests against the public demonstration instance of Index Éducation.
//!
//! ```sh
//! PRONOTE_DEMO=1 cargo test -p pronote-protocol --test demo -- --ignored --nocapture
//! ```
//!
//! Each test signs in once and ends its session, so a full run costs two
//! logins. The instance ends a session on a wrong request number, an unknown
//! object or an unreadable payload. The recording transport refuses a second
//! identification of a session, so a lost session never costs another login.
//! The student test also marks one homework item done and puts it back, the
//! only change the demonstration rules allow.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use pronote_protocol::api::{self, typed};
use pronote_protocol::transport::{
    Method, Request as HttpRequest, ReqwestTransport, Response, Transport,
};
use pronote_protocol::{Credentials, Error, PeriodRef, Request, Session, SessionConfig, Space};
use serde_json::{json, Value};
use url::Url;

const ROOT: &str = "https://demo.index-education.net/pronote/";
/// The account pronotepy's test suite publishes.
const IDENTIFIANT: &str = "demonstration";
const PASSWORD: &str = "pronotevs";

/// Tabs the tests read. The instance refuses a tab the account lacks, so the
/// account's tree is checked before the first call.
const TABS: [u32; 11] = [7, 16, 88, 89, 198, 201, 19, 8, 131, 10, 37];
/// The cycle range the lesson log and the homework list are read over.
const WHOLE_YEAR: (i64, i64) = (1, 52);

fn enabled() -> bool {
    std::env::var("PRONOTE_DEMO").as_deref() == Ok("1")
}

// -------------------------------------------------------------------------
// The recording transport
// -------------------------------------------------------------------------

/// One function call as it went out.
#[derive(Debug, Clone)]
struct Captured {
    function: String,
    /// The clear `dataSec`: the demonstration instance takes plain JSON.
    data_sec: Value,
    /// The `Erreur` object of the answer, when the server reported one.
    erreur: Option<Value>,
}

/// The real transport, keeping every function call and refusing a second
/// login: a session that was lost ends the test instead of signing in again.
struct Recorder {
    inner: ReqwestTransport,
    calls: Mutex<Vec<Captured>>,
    logins: Mutex<u32>,
}

impl Recorder {
    fn new() -> Self {
        Self {
            inner: ReqwestTransport::default_client().expect("the HTTP client starts"),
            calls: Mutex::new(Vec::new()),
            logins: Mutex::new(0),
        }
    }

    fn calls(&self) -> Vec<Captured> {
        self.calls.lock().unwrap().clone()
    }

    /// The calls since `from`, one per line, for the failure messages.
    fn since(&self, from: usize) -> String {
        self.calls()[from..]
            .iter()
            .map(|call| match &call.erreur {
                Some(erreur) => format!("  {} answered {erreur}", call.function),
                None => format!("  {} answered", call.function),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Records a function call and says whether it may go out.
    fn record(&self, body: &Value) -> Option<bool> {
        let function = body["id"].as_str()?;
        if function == "Identification" {
            let mut logins = self.logins.lock().unwrap();
            if *logins >= 1 {
                return Some(false);
            }
            *logins += 1;
        }
        self.calls.lock().unwrap().push(Captured {
            function: function.to_owned(),
            data_sec: body["dataSec"].clone(),
            erreur: None,
        });
        Some(true)
    }
}

#[async_trait]
impl Transport for Recorder {
    async fn request(&self, request: HttpRequest) -> pronote_protocol::Result<Response> {
        let mut recorded = false;
        if request.method == Method::Post && request.url.path().contains("/appelfonction/") {
            if let Ok(body) = serde_json::from_slice::<Value>(&request.body) {
                match self.record(&body) {
                    Some(true) => recorded = true,
                    Some(false) => {
                        return Err(Error::Transport(
                            "the session was lost; a second login of the test is refused".into(),
                        ))
                    }
                    None => {}
                }
            }
        }
        let answer = self.inner.request(request).await;
        if recorded {
            if let Ok(response) = &answer {
                if let Ok(body) = serde_json::from_slice::<Value>(&response.body) {
                    if let Some(call) = self.calls.lock().unwrap().last_mut() {
                        call.erreur = body.get("Erreur").cloned();
                    }
                }
            }
        }
        answer
    }

    fn cookie_header(&self, url: &Url) -> Option<String> {
        self.inner.cookie_header(url)
    }

    fn set_cookie(&self, url: &Url, name: &str, value: &str) {
        self.inner.set_cookie(url, name, value);
    }

    fn clear_cookies(&self) {
        self.inner.clear_cookies();
    }
}

// -------------------------------------------------------------------------
// Checks on what went out
// -------------------------------------------------------------------------

/// Checks the signature of a captured call: the tab, and the member, which
/// is the reference of the selected child on the parent space and nothing on
/// the student space.
fn check_signature(call: &Captured, tab: u32, member: Option<&Value>, what: &str) {
    let data_sec = call.data_sec.as_object().unwrap_or_else(|| {
        panic!("{what}: dataSec is not a clear object; the instance now encrypts its payloads")
    });
    assert_eq!(
        data_sec.get("Signature").and_then(|s| s["onglet"].as_u64()),
        Some(u64::from(tab)),
        "{what}: the signature does not name tab {tab}"
    );
    match member {
        Some(child) => assert_eq!(
            data_sec["Signature"]["membre"],
            json!({ "N": child["N"], "G": child["G"] }),
            "{what}: the selected child does not sign the request"
        ),
        None => assert!(
            data_sec["Signature"].get("membre").is_none(),
            "{what}: the student space signs without a member"
        ),
    }
}

/// Sends `request` and checks the call that went out: exactly one request,
/// with the function, the tab and the member of the request, and its payload
/// as it was built. Returns the answer.
async fn send(
    session: &mut Session,
    transport: &Recorder,
    request: Request,
    member: Option<&Value>,
) -> Value {
    let tab = request.onglet.unwrap_or(0);
    let before = transport.calls().len();
    let answer = match session.call(request.clone()).await {
        Ok(answer) => answer,
        Err(error) => panic!(
            "{} on tab {tab} failed: {error}\n{}",
            request.function,
            transport.since(before)
        ),
    };
    let calls = transport.calls()[before..].to_vec();
    assert_eq!(
        calls.len(),
        1,
        "{}: expected one request\n{}",
        request.function,
        transport.since(before)
    );
    assert_eq!(calls[0].function, request.function);
    check_signature(&calls[0], tab, member, request.function);
    assert_eq!(
        calls[0].data_sec.get("data"),
        Some(&request.data),
        "{}: the payload did not go out as built",
        request.function
    );
    answer
}

/// Sends `request`, then checks that the answer holds the list `list` the
/// page is read for, prints how many items it carries, and returns it.
async fn page(
    session: &mut Session,
    transport: &Recorder,
    request: Request,
    list: &str,
    member: Option<&Value>,
) -> Value {
    let space = session.space();
    let tab = request.onglet.unwrap_or(0);
    let answer = send(session, transport, request.clone(), member).await;
    let items = typed::list_items(answer.get(list).unwrap_or(&Value::Null));
    assert!(
        answer
            .get(list)
            .is_some_and(|v| v.is_array() || v.get("V").is_some_and(Value::is_array)),
        "{}: the answer has no list `{list}`; it holds {}",
        request.function,
        keys(&answer)
    );
    eprintln!(
        "{space} {} (tab {tab}): {} items in {list}",
        request.function,
        items.len()
    );
    answer
}

/// Names of the keys of an answer, for the messages.
fn keys(value: &Value) -> String {
    match value.as_object() {
        Some(fields) => fields.keys().cloned().collect::<Vec<_>>().join(", "),
        None => format!("{value}"),
    }
}

/// Signs in and checks the login calls: no signature on any of them, and no
/// data on `ParametresUtilisateur`.
async fn sign_in(space: Space) -> (Session, Arc<Recorder>) {
    let transport = Arc::new(Recorder::new());
    let mut session = Session::open(SessionConfig {
        url: Url::parse(ROOT)
            .expect("constant URL is valid")
            .join(space.page(true))
            .expect("the espace page joins the root"),
        space,
        mobile: true,
        user_agent: "Rustnote protocol test".into(),
        accept_language: "fr-FR,fr;q=0.9".into(),
        transport: transport.clone(),
    })
    .await
    .expect("the espace page and FonctionParametres");
    session
        .login(&Credentials::Password {
            identifiant: IDENTIFIANT.into(),
            password: PASSWORD.into(),
            pour_ent: false,
        })
        .await
        .unwrap_or_else(|error| panic!("the {space} login failed: {error}"));
    let calls = transport.calls();
    let functions: Vec<&str> = calls.iter().map(|c| c.function.as_str()).collect();
    assert_eq!(
        functions,
        [
            "FonctionParametres",
            "Identification",
            "Authentification",
            "ParametresUtilisateur"
        ]
    );
    for call in &calls {
        assert!(
            call.data_sec.get("Signature").is_none(),
            "{} went out with a signature",
            call.function
        );
    }
    let user_call = &calls[3].data_sec;
    assert!(
        user_call.as_object().is_some_and(|o| o.is_empty()),
        "ParametresUtilisateur went out with {user_call}"
    );
    eprintln!("{space}: signed in; ParametresUtilisateur had no signature and no data");
    (session, transport)
}

// -------------------------------------------------------------------------
// The pages
// -------------------------------------------------------------------------

/// Reads every page the client shows with the builders of the crate.
/// `student` is the resource the pages are about: the account, or on the
/// parent space a value whose `ressource` is the selected child. Returns the
/// homework list and the lesson log for the steps that need them.
async fn read_pages(
    session: &mut Session,
    transport: &Recorder,
    student: &Value,
    member: Option<&Value>,
) -> (Value, Value) {
    let space = session.space();
    let user = session.user_params().clone();
    for tab in TABS {
        assert!(
            api::tab_allowed(&user, tab),
            "the {space} account cannot open tab {tab}"
        );
    }
    let today = session
        .server_now()
        .map(|now| now.date())
        .expect("the instance gives its date");
    let week = session
        .params()
        .week_of(today)
        .expect("the instance gives its first Monday");
    let period: PeriodRef = session
        .params()
        .periods
        .iter()
        .find(|period| period.tab_genre.is_some())
        .cloned()
        .expect("a period the tabs of the account list");

    let home = send(session, transport, api::home(), member).await;
    assert!(home.is_object(), "PageAccueil answered {}", keys(&home));
    eprintln!("{space} PageAccueil (tab 7): {}", keys(&home));
    page(
        session,
        transport,
        api::timetable_of(student, today),
        "ListeCours",
        member,
    )
    .await;
    // The week form takes the resource the way the callers pass it: the
    // element alone.
    let resource = json!({ "ressource": api::member(student) });
    page(
        session,
        transport,
        api::timetable(&resource, week),
        "ListeCours",
        member,
    )
    .await;
    let homework = page(
        session,
        transport,
        api::homework(WHOLE_YEAR.0, WHOLE_YEAR.1),
        "ListeTravauxAFaire",
        member,
    )
    .await;
    let log = page(
        session,
        transport,
        api::lesson_log(student, today, WHOLE_YEAR.0, WHOLE_YEAR.1),
        "ListeCahierDeTextes",
        member,
    )
    .await;
    page(
        session,
        transport,
        api::grades(&period),
        "listeDevoirs",
        member,
    )
    .await;
    page(
        session,
        transport,
        api::evaluations(&period),
        "listeEvaluations",
        member,
    )
    .await;
    page(
        session,
        transport,
        api::presence(&period),
        "listeAbsences",
        member,
    )
    .await;
    page(session, transport, api::news(), "listeModesAff", member).await;
    page(
        session,
        transport,
        api::discussions(false),
        "listeMessagerie",
        member,
    )
    .await;
    page(
        session,
        transport,
        api::menus_on(today),
        "ListeJours",
        member,
    )
    .await;
    page(
        session,
        transport,
        api::teaching_staff_for(student),
        "liste",
        member,
    )
    .await;
    (homework, log)
}

/// Keeps the session alive (`Navigation` on tab 7, checked like the pages)
/// and ends it with `SaisieDeconnexion`, which carries neither a signature
/// nor data.
async fn keepalive_and_logout(session: Session, transport: &Recorder, member: Option<&Value>) {
    let space = session.space();
    let mut session = session;
    let before = transport.calls().len();
    session
        .keepalive()
        .await
        .unwrap_or_else(|e| panic!("the keepalive failed: {e}\n{}", transport.since(before)));
    let calls = transport.calls()[before..].to_vec();
    assert_eq!(calls.len(), 1, "{}", transport.since(before));
    assert_eq!(calls[0].function, "Navigation");
    check_signature(&calls[0], 7, member, "Navigation");
    assert_eq!(
        calls[0].data_sec["data"],
        json!({ "onglet": 7, "ongletPrec": 7 })
    );
    let before = transport.calls().len();
    session
        .logout()
        .await
        .unwrap_or_else(|e| panic!("the logout failed: {e}\n{}", transport.since(before)));
    let calls = transport.calls()[before..].to_vec();
    assert_eq!(calls.len(), 1, "{}", transport.since(before));
    assert_eq!(calls[0].function, "SaisieDeconnexion");
    assert_eq!(
        calls[0].data_sec,
        json!({}),
        "the logout went out with more than an empty dataSec"
    );
    eprintln!("{space}: keepalive and logout answered");
}

// -------------------------------------------------------------------------
// Attachments and homework
// -------------------------------------------------------------------------

/// First file attachment (`G` 1) of `value`: attachments hang off the typed
/// lists named `ListePieceJointe`.
fn first_file(value: &Value) -> Option<Value> {
    match value {
        Value::Object(fields) => {
            let found = typed::list_items(fields.get("ListePieceJointe").unwrap_or(&Value::Null))
                .iter()
                .find(|piece| {
                    piece.get("G").and_then(Value::as_i64) == Some(1)
                        && piece
                            .get("N")
                            .and_then(Value::as_str)
                            .is_some_and(|n| !n.is_empty())
                })
                .cloned();
            found.or_else(|| fields.values().find_map(first_file))
        }
        Value::Array(items) => items.iter().find_map(first_file),
        _ => None,
    }
}

/// Downloads one file attachment of the lesson log through the session.
/// `false` when the log holds no file.
async fn download_lesson_file(session: &Session, log: &Value) -> bool {
    let Some(file) = first_file(log) else {
        return false;
    };
    let label = file["L"].as_str().unwrap_or_default().to_owned();
    let url = session
        .attachment_url(&file)
        .expect("the attachment URL builds");
    assert_eq!(url.origin(), session.root().origin());
    assert_eq!(
        url.path_segments().and_then(|mut segments| segments.nth(1)),
        Some("FichiersExternes")
    );
    let bytes = session
        .download(url.as_str())
        .await
        .unwrap_or_else(|e| panic!("the download of `{label}` failed: {e}"));
    // The URL holds a reference of the session; only its shape is printed.
    eprintln!(
        "attachment `{label}`: {} bytes from FichiersExternes/<token>/<name>",
        bytes.len()
    );
    assert!(!bytes.is_empty(), "the attachment `{label}` is empty");
    if label.to_ascii_lowercase().ends_with(".pdf") {
        assert!(
            bytes.starts_with(b"%PDF"),
            "the attachment `{label}` is not a PDF"
        );
    } else {
        assert!(
            !bytes.starts_with(b"<"),
            "the attachment `{label}` answered a page instead of a file"
        );
    }
    true
}

/// An assignment the student can mark done by hand: not done yet, and with
/// no rendition asked for. Assignments submitted online (`genreRendu` 2 or
/// 4) keep their state: the server acknowledged the write for one of them
/// without changing `TAFFait`.
fn hand_toggleable(homework: &Value) -> Option<String> {
    typed::list_items(homework.get("ListeTravauxAFaire").unwrap_or(&Value::Null))
        .iter()
        .find(|item| {
            let asked = |key: &str| item.get(key).and_then(Value::as_bool) == Some(true);
            item.get("N")
                .and_then(Value::as_str)
                .is_some_and(|n| !n.is_empty())
                && !asked("TAFFait")
                && !asked("avecRendu")
                && !asked("peuRendre")
                && item.get("genreRendu").and_then(Value::as_i64).unwrap_or(0) == 0
        })
        .and_then(|item| item["N"].as_str().map(str::to_owned))
}

/// `TAFFait` of the assignment `id` in a homework list.
fn done_state(homework: &Value, id: &str) -> Option<bool> {
    typed::list_items(homework.get("ListeTravauxAFaire").unwrap_or(&Value::Null))
        .iter()
        .find(|item| item["N"].as_str() == Some(id))
        .and_then(|item| item["TAFFait"].as_bool())
}

async fn read_homework(session: &mut Session, transport: &Recorder) -> Value {
    send(
        session,
        transport,
        api::homework(WHOLE_YEAR.0, WHOLE_YEAR.1),
        None,
    )
    .await
}

/// Marks one hand-toggled assignment done, reads the state back and puts it
/// back. When the list holds no such assignment nothing is written: the
/// demonstration data then offers no assignment the student can mark by hand.
///
/// Observed on 2026-12-05: the instance acknowledged both writes for an
/// assignment with no rendition, and `TAFFait` read back `false` after each,
/// as it had for an assignment submitted online (docs/api/ecritures.md). No
/// assignment could be toggled, so nothing was left to put back. Whether any
/// assignment of this instance can be marked done from the student space is
/// not established.
async fn toggle_homework(session: &mut Session, transport: &Recorder, homework: &Value) {
    let Some(id) = hand_toggleable(homework) else {
        eprintln!(
            "homework done state: no assignment without a rendition in the \
             {WHOLE_YEAR:?} cycle range; nothing was toggled"
        );
        return;
    };
    send(
        session,
        transport,
        api::set_homework_done_ref(&id, true),
        None,
    )
    .await;
    let after_done = done_state(&read_homework(session, transport).await, &id);
    send(
        session,
        transport,
        api::set_homework_done_ref(&id, false),
        None,
    )
    .await;
    let restored = done_state(&read_homework(session, transport).await, &id);
    eprintln!(
        "homework done state: TAFFait read back {after_done:?} after marking done, \
         {restored:?} after putting it back"
    );
    assert_eq!(
        restored,
        Some(false),
        "the assignment is still marked done on the demonstration instance"
    );
}

// -------------------------------------------------------------------------
// The tests
// -------------------------------------------------------------------------

#[tokio::test]
#[ignore = "signs in to the public demonstration instance; run with PRONOTE_DEMO=1"]
async fn student_space_of_the_demonstration_instance() {
    if !enabled() {
        return;
    }
    let (mut session, transport) = sign_in(Space::Student).await;
    let user = session.user_params().clone();
    let (homework, log) = read_pages(&mut session, &transport, &user, None).await;
    assert!(
        download_lesson_file(&session, &log).await,
        "the student's lesson log holds no file attachment"
    );
    toggle_homework(&mut session, &transport, &homework).await;
    keepalive_and_logout(session, &transport, None).await;
}

#[tokio::test]
#[ignore = "signs in to the public demonstration instance; run with PRONOTE_DEMO=1"]
async fn parent_space_of_the_demonstration_instance() {
    if !enabled() {
        return;
    }
    let (mut session, transport) = sign_in(Space::Parent).await;
    // The last child, which the login did not select: every child-scoped
    // request must carry this one. The parent only reads.
    let child = session
        .children()
        .pop()
        .expect("the demonstration parent account has a child");
    session.select_member(child.clone());
    let student = json!({ "ressource": child });
    let (_homework, log) = read_pages(&mut session, &transport, &student, Some(&child)).await;
    // The file URL does not depend on the child, and the student test
    // requires the download: here it is taken when the child's log has a file.
    if !download_lesson_file(&session, &log).await {
        eprintln!("parent: the lesson log of the selected child holds no file attachment");
    }
    keepalive_and_logout(session, &transport, Some(&child)).await;
}
