use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};

use async_trait::async_trait;
use chrono::NaiveDate;
use pronote_core::{
    accounts::{Account, AccountError},
    api::PronoteApi,
    fixtures::FixtureApi,
    model::{Attachment, Reference},
    parse,
    repository::{PeriodSelection, Repository, RepositoryError, WriteOutcome},
};
use pronote_protocol::{Error, InstanceParams, Request, Space};
use pronote_store::{Cache, SqliteCache};
use serde_json::{json, Value};
use url::Url;

struct Scripted {
    fixtures: FixtureApi,
    calls: Mutex<Vec<Request>>,
    user: Mutex<Value>,
    generation: AtomicU64,
    send_reply: Mutex<Option<Result<Value, Error>>>,
    stale_detail: AtomicU64,
}

fn news_row() -> Value {
    json!({
        "N": "live-news", "G": 0, "L": "Notice", "estInformation": true,
        "genrePublic": 0, "public": {"_T": 24, "V": {"N": "audience"}},
        "listeQuestions": {"_T": 24, "V": [{"N": "question", "genreReponse": 0}]}
    })
}

#[async_trait]
impl PronoteApi for Scripted {
    async fn call(&self, mut request: Request, member: Option<&Reference>) -> Result<Value, Error> {
        request.member = member.map(|member| (json!(member.id), member.kind.unwrap()));
        self.calls.lock().unwrap().push(request.clone());
        match request.function {
            "SaisieTAFFaitEleve" | "SaisieAccueil" | "SaisieActualites" => Ok(json!({})),
            "SaisieMessage" => self
                .send_reply
                .lock()
                .unwrap()
                .take()
                .unwrap_or_else(|| Ok(json!({}))),
            "GenerationPDF" => Ok(json!({"url": {"_T": 23, "V": "files/report.pdf"}})),
            "ListeMessages" => {
                if self.stale_detail.swap(0, Ordering::SeqCst) != 0 {
                    return Ok(json!({"messageErreurActualisation": "changed"}));
                }
                Ok(serde_json::from_str(include_str!(
                    "../../../fixtures/demo/ListeMessages_parent_thread2.json"
                ))
                .unwrap())
            }
            "ListeRessourcesPourCommunication" => Ok(json!({"listeRessourcesPourCommunication": [
                {"N": "allowed", "L": "Teacher", "G": 3, "avecDiscussion": true},
                {"N": "denied", "L": "Other", "G": 3, "avecDiscussion": false}
            ]})),
            "PageActualites" if request.data["genreRequeteActualite"] == 1 => {
                Ok(json!({"genreRequeteActualite": 1, "detailsActualite": {
                    "listeQuestions": [{"N": "question", "genreReponse": 0, "titre": "Notice", "texte": "<p>Hello</p>",
                        "listePiecesJointes": [{"N": "37#fixture-news-file", "G": 1, "L": "News.pdf"}]}]
                }}))
            }
            "PageActualites" => {
                Ok(json!({"listeModesAff": [{"G": 0, "listeActualites": [news_row()]}]}))
            }
            "PageAccueil" => {
                let mut value = self.fixtures.call(request, member).await?;
                value["actualites"] =
                    json!({"listeModesAff": [{"G": 0, "listeActualites": [news_row()]}]});
                value["travailAFaire"]["listeTAF"]["V"][0]["genreRendu"] = json!(0);
                Ok(value)
            }
            "PageCahierDeTexte" => {
                let mut value = self.fixtures.call(request, member).await?;
                if let Some(first) = value["ListeTravauxAFaire"]["V"]
                    .as_array_mut()
                    .and_then(|rows| rows.first_mut())
                {
                    first["genreRendu"] = json!(0);
                }
                Ok(value)
            }
            _ => self.fixtures.call(request, member).await,
        }
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    async fn call_once_at_generation(
        &self,
        generation: u64,
        request: Request,
        member: Option<&Reference>,
    ) -> Result<Value, Error> {
        self.call_at_generation(generation, request, member).await
    }

    async fn params(&self) -> InstanceParams {
        self.fixtures.params().await
    }

    async fn user_params(&self) -> Value {
        self.user.lock().unwrap().clone()
    }

    fn space(&self) -> Space {
        self.fixtures.space()
    }

    async fn download(&self, url: Url) -> Result<Vec<u8>, Error> {
        assert_eq!(
            url.as_str(),
            "https://test.invalid/pronote/files/report.pdf"
        );
        Ok(b"%PDF-1.7".to_vec())
    }

    async fn download_attachment(
        &self,
        generation: u64,
        file: &Reference,
    ) -> Result<Vec<u8>, Error> {
        assert_eq!(generation, self.generation());
        assert_eq!(file.kind, Some(1));
        assert!(file.id.starts_with("37#"));
        assert!(!file.label.is_empty());
        Ok(b"attachment".to_vec())
    }
}

async fn setup(space: Space) -> (Account, Arc<SqliteCache>, Arc<Scripted>) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let fixtures = FixtureApi::open(path, space).unwrap();
    let raw = fixtures.user_params().await;
    let mut account = Account::new("School", space, "https://test.invalid/pronote/", "user");
    if space == Space::Parent {
        account.choose_child(&parse::user(&raw), 0).unwrap();
    }
    (
        account,
        Arc::new(SqliteCache::in_memory().unwrap()),
        Arc::new(Scripted {
            fixtures,
            calls: Mutex::new(Vec::new()),
            user: Mutex::new(raw),
            generation: AtomicU64::default(),
            send_reply: Mutex::new(None),
            stale_detail: AtomicU64::default(),
        }),
    )
}

#[tokio::test]
async fn exact_read_builders_in_both_roles() {
    let date = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    for role in [Space::Student, Space::Parent] {
        let (account, cache, api) = setup(role).await;
        let raw = api.user_params().await;
        let resource = if role == Space::Parent {
            &raw["ressource"]["listeRessources"][0]
        } else {
            &raw["ressource"]
        };
        let member = (role == Space::Parent).then(|| (resource["N"].clone(), 4));
        let repo = Repository::new(account, cache, api.clone()).unwrap();
        repo.refresh_home().await.unwrap();
        repo.refresh_timetable_week(4).await.unwrap();
        repo.refresh_timetable_range(date, date).await.unwrap();
        repo.refresh_homework(date, date.succ_opt().unwrap())
            .await
            .unwrap();
        repo.refresh_grades(PeriodSelection::Index(0))
            .await
            .unwrap();
        repo.refresh_evaluations(PeriodSelection::Index(0))
            .await
            .unwrap();
        repo.refresh_user_information().await.unwrap();
        let _ = repo.refresh_appointments(false).await;
        let calls = api.calls.lock().unwrap();
        assert!(calls.iter().all(|request| request.member == member));
        let assert_wire = |index: usize, function, tab, data| {
            assert_eq!(calls[index].function, function);
            assert_eq!(calls[index].onglet, Some(tab));
            assert_eq!(calls[index].data, data);
        };
        let student = json!({"N": resource["N"], "G": 4});
        let day = json!({"_T": 7, "V": "21/09/2026"});
        assert_wire(0, "PageAccueil", 7, json!({"avecConseilDeClasse": true}));
        assert_wire(
            1,
            "PageEmploiDuTemps",
            16,
            json!({
                "ressource": student, "Ressource": student, "numeroSemaine": 4, "NumeroSemaine": 4,
                "avecAbsencesEleve": false, "avecConseilDeClasse": true, "estEDTPermanence": false,
                "avecAbsencesRessource": true, "avecInfosPrefsGrille": true, "avecRetenuesEleve": true
            }),
        );
        assert_wire(
            2,
            "PageEmploiDuTemps",
            16,
            json!({
                "ressource": student, "Ressource": student, "dateDebut": day, "DateDebut": day,
                "avecAbsencesEleve": false, "avecConseilDeClasse": true, "estEDTPermanence": false,
                "avecAbsencesRessource": true, "avecInfosPrefsGrille": true, "avecRetenuesEleve": true,
                "avecCoursSortiePeda": true, "avecDisponibilites": false
            }),
        );
        assert_wire(
            3,
            "PageCahierDeTexte",
            88,
            json!({"date": day, "eleve": student, "domaine": {"_T": 8, "V": "[4]"}}),
        );
        for (index, function, tab, key) in [
            (4, "DernieresNotes", 198, "Periode"),
            (5, "DernieresEvaluations", 201, "periode"),
        ] {
            let map = resource["listeOngletsPourPeriodes"]["V"]
                .as_array()
                .unwrap()
                .iter()
                .find(|map| map["G"] == tab)
                .unwrap();
            assert_wire(
                index,
                function,
                tab,
                json!({(key): {"N": map["listePeriodes"]["V"][0]["N"], "G": 2}}),
            );
        }
        assert_wire(6, "PageInfosPerso", 49, Value::Null);
        assert_wire(
            7,
            "RDV",
            284,
            json!({"type": "rdvcr_RDV", "avecRdvPasses": false}),
        );
    }
}

#[tokio::test]
async fn reordered_or_removed_child_cannot_redirect_a_saved_partition() {
    let (account, cache, api) = setup(Space::Parent).await;
    let repo = Repository::new(account.clone(), cache.clone(), api.clone()).unwrap();
    assert_eq!(
        repo.refresh_home().await.unwrap().data.child,
        Some(account.child_identity.as_ref().unwrap().id().to_string())
    );
    {
        let mut user = api.user.lock().unwrap();
        let children = user["ressource"]["listeRessources"].as_array_mut().unwrap();
        children.swap(0, 1);
        children[1]["N"] = json!("current-reference-after-login");
    }
    // Fixture playback may not have a response for the rotated N, but the
    // request must still be addressed to the same child's new member.
    let _ = repo.refresh_home().await;
    assert_eq!(
        api.calls.lock().unwrap().last().unwrap().member,
        Some((json!("current-reference-after-login"), 4))
    );
    let calls = api.calls.lock().unwrap().len();
    {
        let mut user = api.user.lock().unwrap();
        let children = user["ressource"]["listeRessources"].as_array_mut().unwrap();
        let original = children[1].clone();
        children[0]["L"] = original["L"].clone();
        children[0]["Etablissement"] = original["Etablissement"].clone();
    }
    assert!(matches!(
        repo.home().await,
        Err(RepositoryError::Account(AccountError::ReselectChild))
    ));
    api.user.lock().unwrap()["ressource"]["listeRessources"][0]["L"] = Value::Null;
    assert!(matches!(
        repo.home().await,
        Err(RepositoryError::Account(AccountError::ReselectChild))
    ));
    api.user.lock().unwrap()["ressource"]["listeRessources"][0]["Etablissement"] = Value::Null;
    assert!(matches!(
        repo.home().await,
        Err(RepositoryError::Account(AccountError::ReselectChild))
    ));
    {
        let mut user = api.user.lock().unwrap();
        user["ressource"]["listeRessources"] = json!([]);
    }
    assert!(matches!(
        repo.home().await,
        Err(RepositoryError::Account(AccountError::ReselectChild))
    ));
    assert_eq!(api.calls.lock().unwrap().len(), calls);
    let mut legacy = serde_json::to_value(account).unwrap();
    legacy.as_object_mut().unwrap().remove("child_identity");
    legacy["selected_child"] = json!(0);
    let unselected: Account = serde_json::from_value(legacy).unwrap();
    cache
        .put(
            &format!("account/{}/child/0/home", unselected.id),
            "legacy",
            1,
        )
        .unwrap();
    assert!(matches!(
        Repository::cached_only(unselected, cache).home().await,
        Err(RepositoryError::Account(AccountError::ReselectChild))
    ));
}

#[tokio::test]
async fn dated_home_preserves_the_request_and_uses_its_own_cache_entry() {
    let (account, cache, api) = setup(Space::Student).await;
    let repo = Repository::new(account, cache, api.clone()).unwrap();
    let day = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    assert_eq!(
        repo.refresh_home_on(day).await.unwrap().data.requested_date,
        Some(day)
    );
    assert_eq!(
        repo.offline_view()
            .home_on(day)
            .await
            .unwrap()
            .data
            .requested_date,
        Some(day)
    );
    assert!(repo.offline_view().home().await.is_err());
    let calls = api.calls.lock().unwrap();
    assert_eq!(
        calls[0].data["dateGrille"],
        json!({"_T": 7, "V": "21/09/2026"})
    );
    assert_eq!(calls[0].data["incidents"]["numeroSemaine"], 4);
}

#[tokio::test]
async fn writes_use_source_tabs_and_reject_cross_session_actions() {
    let (account, cache, api) = setup(Space::Student).await;
    let repo = Repository::new(account.clone(), cache.clone(), api.clone()).unwrap();
    let home = repo.refresh_home().await.unwrap().data;
    let task = &home.homework[0];
    let (_, _, other_api) = setup(Space::Student).await;
    let other = Repository::new(account, cache, other_api).unwrap();
    assert!(matches!(
        other.set_homework_done(task, true).await,
        Err(RepositoryError::StaleSelection)
    ));
    assert!(matches!(
        repo.set_homework_done(task, true).await.unwrap(),
        WriteOutcome::Accepted { .. }
    ));
    assert!(repo.offline_view().home().await.is_err());
    repo.mark_news_read(&home.news[0]).await.unwrap();
    let news = repo.refresh_news().await.unwrap();
    let selected = repo
        .news_detail(&news.data.modes[0].items[0])
        .await
        .unwrap();
    assert_eq!(
        selected.details.as_ref().unwrap().components[0]
            .body
            .plain_text(),
        "Hello"
    );
    let file = &selected.details.as_ref().unwrap().components[0].attachments[0];
    assert_eq!(repo.download_attachment(file).await.unwrap(), b"attachment");
    repo.mark_news_read(&selected).await.unwrap();
    api.generation.fetch_add(1, Ordering::SeqCst);
    assert!(matches!(
        repo.set_homework_done(task, false).await,
        Err(RepositoryError::StaleSelection)
    ));
    assert!(matches!(
        repo.refresh_child_information().await,
        Err(RepositoryError::UnavailableTab(22))
    ));
    api.user.lock().unwrap()["autorisations"] = Value::Null;
    api.user.lock().unwrap()["listeOnglets"] = json!([]);
    assert!(matches!(
        repo.message_recipients().await,
        Err(RepositoryError::UnavailableTab(131))
    ));
    let calls = api.calls.lock().unwrap();
    let find = |name| calls.iter().find(|call| call.function == name).unwrap();
    assert_eq!(find("SaisieTAFFaitEleve").onglet, Some(7));
    let work = &find("SaisieTAFFaitEleve").data["listeTAF"];
    assert!(work.is_array());
    assert_eq!(work[0]["N"], task.reference.id);
    assert_eq!(work[0]["TAFFait"], true);
    let news_writes: Vec<_> = calls
        .iter()
        .filter(|call| call.function == "SaisieActualites")
        .collect();
    assert_eq!(news_writes.len(), 2);
    for write in news_writes {
        assert_eq!(write.onglet, Some(8));
        let row = &write.data["listeActualites"][0];
        assert_eq!(row["public"], news_row()["public"]);
        assert_eq!(row["marqueLueSeulement"], true);
        assert!(row.get("listeQuestions").is_none());
    }
    assert!(!calls.iter().any(|call| call.function == "PageMesEnfants"));
}

#[tokio::test]
async fn message_details_and_send_outcomes_follow_exact_wire_contracts() {
    let (account, cache, api) = setup(Space::Parent).await;
    let repo = Repository::new(account, cache, api.clone()).unwrap();
    let inbox = repo.refresh_discussions(false).await.unwrap();
    let discussion = &inbox.data.rows[0];
    api.stale_detail.store(1, Ordering::SeqCst);
    let detail = repo.messages(discussion).await.unwrap();
    assert!(detail.data.reply_context.is_some());
    let nested_message = &inbox.data.rows[2];
    assert!(!nested_message.is_discussion);
    assert!(nested_message.depth.is_some_and(|depth| depth > 0));
    repo.messages_with_history(
        nested_message,
        pronote_core::repository::MessageHistory { viewed: 7 },
    )
    .await
    .unwrap();
    let recipients = repo.message_recipients().await.unwrap();
    assert!(recipients
        .iter()
        .all(|recipient| recipient.reference.id == "allowed"));
    *api.send_reply.lock().unwrap() = Some(Ok(
        json!({"listeMessagesDesactivation": [{"titre": "School", "message": "Unavailable"}]}),
    ));
    assert!(matches!(
        repo.send_message("Subject", "a & b", &recipients[..1])
            .await
            .unwrap(),
        WriteOutcome::DeliveryBlocked(_)
    ));
    *api.send_reply.lock().unwrap() = Some(Ok(
        json!({"RapportSaisie": {"messageRefusDest": {"message": "Recipient refused"}}}),
    ));
    assert!(matches!(
        repo.send_message("Subject", "a & b", &recipients[..1])
            .await
            .unwrap(),
        WriteOutcome::RecipientRefused(_)
    ));
    *api.send_reply.lock().unwrap() = Some(Ok(json!({"RapportSaisie": {"_erreurSaisie_": 1}})));
    assert!(matches!(
        repo.send_message("Subject", "body", &recipients[..1]).await,
        Err(RepositoryError::Refused(_))
    ));
    *api.send_reply.lock().unwrap() =
        Some(Ok(json!({"message": "Sent", "messageToast": "Delivered"})));
    assert!(
        matches!(repo.send_message("Subject", "body", &recipients[..1]).await.unwrap(),
        WriteOutcome::Accepted { notice: Some(notice) } if notice == "Delivered")
    );
    *api.send_reply.lock().unwrap() = Some(Err(Error::Transport("timeout".into())));
    assert!(matches!(
        repo.send_message("Subject", "a & b", &recipients[..1])
            .await,
        Err(RepositoryError::WriteUncertain(_))
    ));
    *api.send_reply.lock().unwrap() = Some(Err(Error::WriteOutcomeUnknown {
        function: "SaisieMessage",
    }));
    assert!(matches!(
        repo.send_message("Subject", "a & b", &recipients[..1])
            .await,
        Err(RepositoryError::WriteUncertain(_))
    ));
    *api.send_reply.lock().unwrap() = Some(Err(Error::WriteCancelled {
        function: "SaisieMessage",
    }));
    assert!(matches!(
        repo.send_message("Subject", "a & b", &recipients[..1])
            .await,
        Err(RepositoryError::Refused(_))
    ));
    let bytes = repo.report_pdf(PeriodSelection::Index(0)).await.unwrap();
    assert_eq!(bytes, b"%PDF-1.7");
    let calls = api.calls.lock().unwrap();
    let detail_calls: Vec<_> = calls
        .iter()
        .filter(|call| call.function == "ListeMessages")
        .collect();
    assert_eq!(detail_calls.len(), 3);
    assert_eq!(
        detail_calls[0].data,
        json!({
            "message": {"N": 0}, "marquerCommeLu": false, "nbMessagesVus": 20,
            "estNonPossede": false,
            "listePossessionsMessages": discussion.possessions.iter().map(|possession| json!({"N": possession.id})).collect::<Vec<_>>(),
        })
    );
    assert_eq!(detail_calls[0].data, detail_calls[1].data);
    assert_eq!(detail_calls[2].data["nbMessagesVus"], 7);
    assert!(detail_calls[2].data.get("estSousDiscussion").is_none());
    let send = calls
        .iter()
        .find(|call| call.function == "SaisieMessage")
        .unwrap();
    assert_eq!(
        send.data,
        json!({"objet": "Subject", "contenu": "a & b",
        "listeDestinataires": [{"N": "allowed", "G": 3, "L": "Teacher"}]})
    );
}

#[tokio::test]
async fn calendar_secrets_are_never_written_into_display_cache() {
    for role in [Space::Student, Space::Parent] {
        let (account, cache, api) = setup(role).await;
        let repo = Repository::new(account, cache.clone(), api.clone()).unwrap();
        let info = repo.refresh_user_information().await.unwrap();
        let serialized = serde_json::to_string(&info.data.calendar_exports).unwrap();
        assert!(!serialized.contains("fixture-redacted"));
        let url = repo.ical_link().await.unwrap().unwrap();
        assert!(url.contains("icalsecurise=fixture-redacted"));
        assert!(url.contains("param=fixture-redacted"));
        assert!(url.contains(if role == Space::Parent {
            "Edt_fixturetext.ics"
        } else {
            "fixturetext.ics"
        }));
        assert!(matches!(
            repo.offline_view().ical_link().await,
            Err(RepositoryError::Offline)
        ));
        let stored = repo.offline_view().user_information().await.unwrap();
        assert!(!serde_json::to_string(&stored.data)
            .unwrap()
            .contains("icalsecurise"));
    }
}

#[tokio::test]
async fn downloads_a_current_lesson_attachment_by_its_reference() {
    let (account, cache, api) = setup(Space::Student).await;
    let repo = Repository::new(account, cache, api.clone()).unwrap();
    let date = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    let timetable = repo.refresh_timetable_range(date, date).await.unwrap();
    let lesson = timetable
        .data
        .lessons
        .iter()
        .find(|lesson| lesson.log.is_some())
        .unwrap();
    let details = repo.lesson_content(lesson).await.unwrap();
    let file = &details.data.entries[0].entries[0].attachments[0];
    assert_eq!(repo.download_attachment(file).await.unwrap(), b"attachment");
    let offline = repo.offline_view();
    let cached_timetable = offline.timetable_range(date, date).await.unwrap().data;
    let cached_lesson = cached_timetable
        .lessons
        .iter()
        .find(|row| row.reference.id == lesson.reference.id)
        .unwrap();
    let cached_log = offline.lesson_content(cached_lesson).await.unwrap().data;
    assert_eq!(
        cached_log.entries[0].entries[0].attachments[0].reference,
        file.reference
    );
    let cached: Attachment = serde_json::from_value(serde_json::to_value(file).unwrap()).unwrap();
    assert!(matches!(
        repo.download_attachment(&cached).await,
        Err(RepositoryError::StaleSelection)
    ));
    api.generation.fetch_add(1, Ordering::SeqCst);
    assert!(matches!(
        repo.download_attachment(file).await,
        Err(RepositoryError::StaleSelection)
    ));
}
