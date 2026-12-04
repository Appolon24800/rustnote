use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use chrono::NaiveDate;
use pronote_core::{
    accounts::Account,
    api::PronoteApi,
    fixtures::FixtureApi,
    model::{MessageDraft, NewsItem, Reference},
    repository::{PeriodSelection, Repository},
};
use pronote_protocol::{Error, InstanceParams, Request, Space};
use pronote_store::SqliteCache;
use serde_json::{json, Value};
use url::Url;

struct Scripted {
    fixtures: FixtureApi,
    calls: Mutex<Vec<Request>>,
}

#[async_trait]
impl PronoteApi for Scripted {
    async fn call(&self, request: Request, member: Option<&Reference>) -> Result<Value, Error> {
        self.calls.lock().unwrap().push(request.clone());
        match request.function {
            "SaisieTAFFaitEleve" | "SaisieAccueil" | "SaisieMessage" => Ok(json!({})),
            "GenerationPDF" => Ok(json!({"url": "files/report.pdf"})),
            "ListeMessages" => Ok(json!({"listeMessages": {"_T": 24, "V": [
                {"N": "mail#1", "expediteur": "Teacher", "contenu": "<p>Message</p>"}
            ]}})),
            _ => self.fixtures.call(request, member).await,
        }
    }

    async fn params(&self) -> InstanceParams {
        self.fixtures.params().await
    }

    async fn user_params(&self) -> Value {
        self.fixtures.user_params().await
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
}

fn repository(space: Space) -> (Repository, Arc<Scripted>) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let api = Arc::new(Scripted {
        fixtures: FixtureApi::open(path, space).unwrap(),
        calls: Mutex::new(Vec::new()),
    });
    let account = Account::new("School", space, "https://test.invalid/pronote/", "user");
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    (Repository::new(account, cache, api.clone()).unwrap(), api)
}

#[tokio::test]
async fn writes_use_fixture_references_and_invalidate_affected_reads() {
    let (repo, api) = repository(Space::Student);
    let from = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
    let to = NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
    let before = repo.homework(from, to).await.unwrap();
    let task = &before.data[0];
    repo.set_homework_done(task, true).await.unwrap();
    repo.homework(from, to).await.unwrap();
    let announcements = repo.news().await.unwrap();
    assert_eq!(announcements.data.modes.len(), 4);
    let news = NewsItem {
        reference: Reference {
            id: "news#1".into(),
            ..Reference::default()
        },
        ..NewsItem::default()
    };
    repo.mark_news_read(&news).await.unwrap();
    repo.news().await.unwrap();

    let mut staff = repo.teaching_staff().await.unwrap().data;
    let recipient = staff.remove(0).teacher.reference;
    repo.discussions(false).await.unwrap();
    repo.send_message(&MessageDraft {
        subject: "Subject".into(),
        body: "Message".into(),
        recipients: vec![recipient.clone()],
        ..MessageDraft::default()
    })
    .await
    .unwrap();
    repo.discussions(false).await.unwrap();

    let calls = api.calls.lock().unwrap();
    let find = |function| calls.iter().find(|call| call.function == function).unwrap();
    let count = |function| {
        calls
            .iter()
            .filter(|call| call.function == function)
            .count()
    };
    assert_eq!(
        find("SaisieTAFFaitEleve").data["listeTAF"],
        json!({
            "_T": 24, "V": [{"N": task.reference.id, "E": 2, "TAFFait": true}]
        })
    );
    assert_eq!(count("PageCahierDeTexte"), 2);
    assert_eq!(
        find("SaisieAccueil").data["listeActualites"]["V"][0]["lue"],
        true
    );
    assert_eq!(count("PageActualites"), 2);
    assert_eq!(
        find("SaisieMessage").data["listeDestinataires"]["V"][0]["N"],
        recipient.id
    );
    assert_eq!(count("ListeMessagerie"), 2);
}

#[tokio::test]
async fn requests_read_only_discussion_details_and_downloads_report_pdf() {
    let (repo, api) = repository(Space::Parent);
    let inbox = repo.discussions(false).await.unwrap();
    let discussion = &inbox.data.rows[0];
    let detail = repo.messages(discussion).await.unwrap();
    assert_eq!(detail.data.items[0].body.plain_text(), "Message");
    let bytes = repo.report_pdf(PeriodSelection::Index(0)).await.unwrap();
    assert_eq!(bytes, b"%PDF-1.7");
    let calls = api.calls.lock().unwrap();
    let messages = calls
        .iter()
        .find(|call| call.function == "ListeMessages")
        .unwrap();
    assert_eq!(messages.data["marquerCommeLu"], false);
    assert_eq!(messages.data["message"]["N"], "0");
    assert_eq!(
        messages.data["listePossessionsMessages"]["V"][0]["N"],
        discussion.possessions[0].id
    );
    let generation = calls
        .iter()
        .find(|call| call.function == "GenerationPDF")
        .unwrap();
    assert_eq!(generation.data["genreGenerationPDF"], 2);
    assert!(generation.data["periode"]["N"]
        .as_str()
        .unwrap()
        .starts_with("105#"));
}
