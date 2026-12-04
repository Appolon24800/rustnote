use std::{fs, path::PathBuf, sync::Arc};

use chrono::NaiveDate;
use pronote_core::{
    accounts::Account,
    api::PronoteApi,
    fixtures::{parse_capture, FixtureApi},
    model::Reference,
    repository::{Freshness, Repository},
    sync::Change,
};
use pronote_protocol::{Request, Space};
use pronote_store::{Cache, SqliteCache};
use serde::Deserialize;
use serde_json::{json, Value};

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

#[derive(Deserialize)]
struct Capture {
    fixture: String,
    function: String,
    onglet: Option<u32>,
    member: Option<String>,
    #[serde(default)]
    data: Value,
}

fn function(name: &str) -> &'static str {
    match name {
        "BulletinCompetences" => "BulletinCompetences",
        "CentraleNotifications" => "CentraleNotifications",
        "DernieresEvaluations" => "DernieresEvaluations",
        "DernieresNotes" => "DernieresNotes",
        "DetailEvaluationsCompetences" => "DetailEvaluationsCompetences",
        "FicheEleve" => "FicheEleve",
        "ListeAppreciations" => "ListeAppreciations",
        "ListeConvocationsEleve" => "ListeConvocationsEleve",
        "ListeMessagerie" => "ListeMessagerie",
        "ListeMessages" => "ListeMessages",
        "ListePaliers" => "ListePaliers",
        "ListePeriodes" => "ListePeriodes",
        "ListeServices" => "ListeServices",
        "ListeTousLesThemes" => "ListeTousLesThemes",
        "ListeTousPiliersDeCompetence" => "ListeTousPiliersDeCompetence",
        "MethodeCalculMoyenne" => "MethodeCalculMoyenne",
        "Navigation" => "Navigation",
        "PageAccueil" => "PageAccueil",
        "PageActualites" => "PageActualites",
        "PageAgenda" => "PageAgenda",
        "PageBulletins" => "PageBulletins",
        "PageCahierDeTexte" => "PageCahierDeTexte",
        "PageEmploiDuTemps_DomainePresence" => "PageEmploiDuTemps_DomainePresence",
        "PageEmploiDuTemps" => "PageEmploiDuTemps",
        "PageEquipePedagogique" => "PageEquipePedagogique",
        "PageInfosPerso" => "PageInfosPerso",
        "PageMenus" => "PageMenus",
        "PageMesEnfants" => "PageMesEnfants",
        "PagePresence" => "PagePresence",
        "ParametresUtilisateur" => "ParametresUtilisateur",
        "PreferenceMessagerie" => "PreferenceMessagerie",
        "RDV" => "RDV",
        "RessourceEDT" => "RessourceEDT",
        "donneesContenusCDT" => "donneesContenusCDT",
        other => panic!("missing fixture function {other}"),
    }
}

fn count(value: &Value, size: usize) {
    assert_eq!(value.as_array().unwrap().len(), size);
}

fn spot(capture: &Capture, parsed: &Value) {
    let parent = capture.fixture.contains("_parent");
    match capture.function.as_str() {
        "BulletinCompetences" => {
            count(&parsed["rows"], 5);
            count(&parsed["columns"], 5);
            count(&parsed["report"]["pillars"], 5);
        }
        "CentraleNotifications" => {
            assert_eq!(parsed["count"], if parent { 1 } else { 0 });
            count(&parsed["sections"], usize::from(parent));
        }
        "DernieresEvaluations" => {
            count(parsed, 5);
            assert_eq!(parsed[0]["date"], "2027-01-20");
            assert!(parsed[0]["levels"][0]["pillar"].is_object());
        }
        "DernieresNotes" => {
            count(&parsed["assignments"], 5);
            count(&parsed["subjects"], 5);
            assert_eq!(parsed["overall"]["student"]["value"]["Number"], 14.87);
            assert!(parsed["assignments"]
                .as_array()
                .unwrap()
                .iter()
                .any(|grade| {
                    grade["mark"]["raw"] == "|5" && grade["mark"]["value"] == "NotReturned"
                }));
        }
        "DetailEvaluationsCompetences" => {
            count(&parsed["rows"], 0);
            assert_eq!(parsed["title"], "Total des compétences évaluées : 0");
        }
        "FicheEleve" => {
            assert_eq!(&parsed["identity"], &Value::Null);
            count(&parsed["guardians"], 0);
        }
        "ListeAppreciations"
        | "ListeConvocationsEleve"
        | "ListePaliers"
        | "ListePeriodes"
        | "ListeServices"
        | "ListeTousLesThemes"
        | "ListeTousPiliersDeCompetence" => count(parsed, 0),
        "ListeMessagerie" if capture.fixture.ends_with("_pass2") => {
            // The populated inbox of the second pass, nested rows included.
            count(&parsed["rows"], 16);
            assert!(parsed["labels"].is_array());
        }
        "ListeMessagerie" => {
            count(&parsed["rows"], if parent { 5 } else { 0 });
            count(&parsed["labels"], 2);
            if parent {
                assert_eq!(parsed["rows"][0]["initiator"]["label"], "M. PROFESSEUR M.");
                count(&parsed["rows"][0]["possessions"], 2);
            }
        }
        "ListeMessages" if capture.fixture.contains("_thread") => {
            // Populated threads of the second pass.
            assert!(!parsed["items"].as_array().unwrap().is_empty());
        }
        "ListeMessages" => {
            count(&parsed["items"], 0);
            assert!(parsed["refresh_error"]
                .as_str()
                .is_some_and(|text| !text.is_empty()));
        }
        "MethodeCalculMoyenne" => {
            count(&parsed["formula"]["blocks"], 1);
            assert_eq!(
                parsed["formula"]["blocks"][0]["Paragraph"][0]["text"],
                "Fixture text"
            );
        }
        "Navigation" => assert_eq!(parsed, &json!({})),
        "PageAccueil" => {
            assert_eq!(parsed["date"], "2026-09-21");
            count(
                &parsed["timetable"]["lessons"],
                if capture.fixture.ends_with("child2") {
                    4
                } else {
                    6
                },
            );
        }
        "PageActualites" => {
            count(&parsed["categories"], 5);
            count(&parsed["modes"], 4);
            count(&parsed["modes"][0]["items"], 0);
        }
        "PageAgenda" => {
            count(&parsed["items"], if parent { 2 } else { 1 });
            count(&parsed["categories"], 5);
        }
        "PageBulletins" => {
            count(&parsed["rows"], 5);
            count(&parsed["summary_rows"], 1);
            assert_eq!(
                parsed["rows"][0]["averages"]["student"]["value"]["Number"],
                14.0
            );
            assert_eq!(parsed["comments"][1]["title"], "Appréciation globale");
        }
        "PageCahierDeTexte" if capture.onglet == Some(88) => {
            // The toggle captures of the second pass hold the one assignment
            // whose done state was exercised.
            let toggles = capture.fixture.contains("_toggle_");
            count(parsed, if toggles { 1 } else { 5 });
            if !toggles {
                assert_eq!(parsed[0]["due"], "2026-12-07");
            }
        }
        "PageCahierDeTexte" => {
            count(&parsed["entries"], 5);
            count(&parsed["subjects"], 5);
            assert_eq!(parsed["entries"][0]["starts_at"], "2027-02-16T14:30:00");
        }
        "PageEmploiDuTemps_DomainePresence" => assert_eq!(parsed["cycles"], "[1..4,8..52]"),
        "PageEmploiDuTemps" => {
            let weekly = capture.fixture.contains("_week");
            count(&parsed["lessons"], if weekly { 24 } else { 6 });
            assert!(parsed["lessons"]
                .as_array()
                .unwrap()
                .windows(2)
                .all(|pair| pair[0]["starts_at"].as_str() <= pair[1]["starts_at"].as_str()));
            if weekly {
                assert!(parsed["lessons"].as_array().unwrap().iter().any(|lesson| {
                    lesson["status"] == "Cancelled" && lesson["status_label"] == "Cours annulé"
                }));
            }
        }
        "PageEquipePedagogique" => {
            count(parsed, 5);
            assert_eq!(parsed[0]["teacher"]["reference"]["kind"], 3);
            assert!(parsed[0]["subjects"][0]["hours"].is_string());
        }
        "PageInfosPerso" => {
            assert_eq!(parsed["personal_link"], !parent);
            count(&parsed["calendar_exports"], if parent { 2 } else { 1 });
        }
        "PageMenus" => {
            count(&parsed["days"], 2);
            count(&parsed["allergens"], 7);
            assert_eq!(parsed["days"][0]["date"], "2026-09-21");
            count(&parsed["days"][0]["meals"][0]["courses"], 5);
        }
        "PageMesEnfants" => {
            assert_eq!(parsed["eats_at_school"], true);
            count(&parsed["allergies"], 5);
            assert!(!parsed.as_object().unwrap().contains_key("password"));
        }
        "PagePresence" => {
            let yearly = capture.fixture.contains("_annee");
            count(&parsed["events"], if yearly { 5 } else { 1 });
            if yearly {
                assert_eq!(parsed["events"][0]["starts_at"], "2026-09-08T08:00:00");
                count(&parsed["subjects"], 5);
                assert_eq!(parsed["events"][4]["kind"], "ProtectiveMeasure");
            } else {
                assert_eq!(parsed["events"][0]["kind"], "Exemption");
            }
        }
        "ParametresUtilisateur" => {
            count(&parsed["children"], if parent { 2 } else { 0 });
            count(&parsed["tabs"], if parent { 11 } else { 9 });
            assert_eq!(parsed["establishments"][0]["address"]["city"], "Marseille");
        }
        "PreferenceMessagerie" => {
            count(&parsed["working_days"], if parent { 5 } else { 0 });
            if parent {
                assert_eq!(parsed["before"], 7);
            }
        }
        "RDV" => {
            count(&parsed["items"], 0);
            count(&parsed["locations"], 5);
            assert_eq!(parsed["phone"].is_string(), parent);
        }
        "RessourceEDT" => {
            count(parsed, 1);
            assert_eq!(parsed[0]["reference"]["kind"], 16);
        }
        "donneesContenusCDT" => {
            count(&parsed["entries"], 1);
            assert_eq!(parsed["entries"][0]["starts_at"], "2026-09-21T11:00:00");
            count(&parsed["entries"][0]["entries"][0]["attachments"], 1);
        }
        other => panic!("missing spot assertion for {other}"),
    }
}

/// Functions of the second capture pass that have no parser in the data
/// layer yet. Their captures are replayed but not parsed. A function must not
/// be added here silently: each entry is a missing feature.
const PENDING_PARSERS: &[&str] = &[
    "SaisieTAFFaitEleve",
    "GenerationPDF",
    "FichiersExternes",
    "ManuelsNumeriques",
    "MediaCentre",
    "listeRessourceKiosque",
    "listeManuelsRessourcesGranulaires",
    "ForumPedagogique",
    "ListeRechercheDeStage",
    "ListeOffresStages",
    "Casier",
];

#[tokio::test]
async fn replays_and_parses_every_captured_response() {
    let root = fixture_root();
    let student = FixtureApi::open(&root, Space::Student).unwrap();
    let parent = FixtureApi::open(root.join("demo"), Space::Parent).unwrap();
    let manifest = fs::read_to_string(root.join("requests.jsonl")).unwrap();
    let mut fixtures = std::collections::BTreeSet::new();
    let mut pending = 0usize;
    for line in manifest.lines() {
        let capture: Capture = serde_json::from_str(line).unwrap();
        let api = if capture.fixture.contains("_parent") {
            &parent
        } else {
            &student
        };
        if PENDING_PARSERS.contains(&capture.function.as_str()) {
            fixtures.insert(capture.fixture.clone());
            pending += 1;
            continue;
        }
        let request = Request {
            function: function(&capture.function),
            onglet: capture.onglet,
            data: capture.data.clone(),
            member: None,
        };
        let member = capture.member.as_ref().map(|id| Reference {
            id: id.clone(),
            kind: Some(4),
            ..Reference::default()
        });
        let value = api.call(request, member.as_ref()).await.unwrap();
        let expected =
            fs::read(root.join("demo").join(format!("{}.json", capture.fixture))).unwrap();
        assert_eq!(
            value,
            serde_json::from_slice::<Value>(&expected).unwrap(),
            "{}",
            capture.fixture
        );
        let parsed = parse_capture(&capture.function, capture.onglet, &value).unwrap();
        spot(&capture, &parsed);
        fixtures.insert(capture.fixture);
    }
    let total = fixtures.len();
    assert_eq!(total, 93);
    assert_eq!(fs::read_dir(root.join("demo")).unwrap().count(), total);
    // The pending captures are not replayed.
    assert_eq!(
        student.request_count() + parent.request_count(),
        total - pending
    );
}

#[tokio::test]
async fn caches_reads_and_serves_stale_data_when_offline() {
    let api = Arc::new(FixtureApi::open(fixture_root(), Space::Student).unwrap());
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    let account = sample_account(Space::Student);
    let repository = Repository::new(account.clone(), cache.clone(), api.clone()).unwrap();
    let fresh = repository.home().await.unwrap();
    assert_eq!(fresh.freshness, Freshness::Fresh);
    assert_eq!(repository.home().await.unwrap().data, fresh.data);
    assert_eq!(api.request_count(), 1);
    let key = format!("account/{}/home", account.id);
    let data = serde_json::to_string(&fresh.data).unwrap();
    cache.put(&key, &data, 1_700_000_000).unwrap();
    let cached = Repository::cached_only(account, cache);
    let stale = cached.home().await.unwrap();
    assert_eq!(stale.freshness, Freshness::Stale(stale.fetched_at));
    assert_eq!(stale.fetched_at.timestamp(), 1_700_000_000);
    assert_eq!(stale.data, fresh.data);
    assert!(cached.refresh_home().await.is_err());
}

#[tokio::test]
async fn keeps_parent_children_in_separate_cache_entries() {
    let api = Arc::new(FixtureApi::open(fixture_root(), Space::Parent).unwrap());
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    let mut account = sample_account(Space::Parent);
    let first = Repository::new(account.clone(), cache.clone(), api.clone()).unwrap();
    assert_eq!(first.home().await.unwrap().data.timetable.lessons.len(), 6);
    account.selected_child = Some(1);
    let second = Repository::new(account, cache, api.clone()).unwrap();
    assert_eq!(second.home().await.unwrap().data.timetable.lessons.len(), 4);
    assert_eq!(first.home().await.unwrap().data.timetable.lessons.len(), 6);
    assert_eq!(api.request_count(), 2);
}

fn sample_account(space: Space) -> Account {
    Account::new(
        "Fixture account",
        space,
        "https://fixtures.invalid/pronote/",
        "demo",
    )
}

struct FixtureCopy(PathBuf);

impl FixtureCopy {
    fn new() -> Self {
        let source = fixture_root();
        let copy =
            Self(std::env::temp_dir().join(format!("rustnote-fixtures-{}", uuid::Uuid::new_v4())));
        fs::create_dir_all(copy.0.join("demo")).unwrap();
        fs::copy(source.join("requests.jsonl"), copy.0.join("requests.jsonl")).unwrap();
        for entry in fs::read_dir(source.join("demo")).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), copy.0.join("demo").join(entry.file_name())).unwrap();
        }
        copy
    }

    fn edit(&self, fixture: &str, edit: impl FnOnce(&mut Value)) {
        let path = self.0.join("demo").join(format!("{fixture}.json"));
        let mut data = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        edit(&mut data);
        fs::write(path, serde_json::to_vec(&data).unwrap()).unwrap();
    }
}

impl Drop for FixtureCopy {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn reports_changes_from_two_syncs_with_edited_fixtures() {
    let samples = FixtureCopy::new();
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    let account = sample_account(Space::Student);
    let day = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    samples.edit("PageCahierDeTexte_homework_student", |data| {
        let homework = data["ListeTravauxAFaire"]["V"].as_array_mut().unwrap();
        homework[0]["PourLe"]["V"] = json!("22/09/2026");
        homework[1]["PourLe"]["V"] = json!("23/09/2026");
        homework[0]["TAFFait"] = json!(false);
        homework[1]["TAFFait"] = json!(true);
    });
    let report_path = samples.0.join("demo/PageBulletins_student.json");
    let published_report = fs::read(&report_path).unwrap();
    fs::write(&report_path, "{}").unwrap();
    samples.edit("ListeMessagerie_student", |data| {
        data["listeMessagerie"]["V"] = json!([{
            "N": "0", "estUneDiscussion": true, "nombreMessages": 2,
            "objet": "School trip", "initiateur": "Teacher", "profondeur": 0
        }]);
    });
    let api = Arc::new(FixtureApi::open(&samples.0, Space::Student).unwrap());
    let repository = Repository::new(account.clone(), cache.clone(), api.clone()).unwrap();
    let baseline = repository.sync(day).await.unwrap();
    assert_eq!(baseline.failures, vec![]);
    assert_eq!(baseline.changes, vec![]);
    assert_eq!(api.request_count(), 18);

    samples.edit("DernieresNotes_student", |data| {
        let grades = data["listeDevoirs"]["V"].as_array_mut().unwrap();
        let mut grade = grades[0].clone();
        for (index, row) in grades.iter_mut().enumerate() {
            row["N"] = json!(format!("rotated-grade-{index}"));
        }
        grade["N"] = json!("new-grade");
        grade["date"]["V"] = json!("22/09/2026");
        grades.push(grade);
    });
    samples.edit("PageCahierDeTexte_homework_student", |data| {
        let homework = data["ListeTravauxAFaire"]["V"].as_array_mut().unwrap();
        homework[0]["TAFFait"] = json!(true);
        homework[1]["TAFFait"] = json!(false);
        homework[2]["PourLe"]["V"] = json!("24/09/2026");
    });
    samples.edit("PageEmploiDuTemps_week_student", |data| {
        let lessons = data["ListeCours"].as_array_mut().unwrap();
        let mut scheduled = lessons
            .iter_mut()
            .filter(|lesson| lesson["estAnnule"] != true);
        let cancelled = scheduled.next().unwrap();
        cancelled["estAnnule"] = json!(true);
        cancelled["Statut"] = json!("Cours annulé");
        let modified = scheduled.next().unwrap();
        modified["estModifie"] = json!(true);
    });
    samples.edit("DernieresEvaluations_student", |data| {
        let evaluations = data["listeEvaluations"]["V"].as_array_mut().unwrap();
        let mut new = evaluations[0].clone();
        new["date"]["V"] = json!("22/09/2026");
        evaluations.push(new);
    });
    samples.edit("PagePresence_annee_student", |data| {
        let events = data["listeAbsences"]["V"].as_array_mut().unwrap();
        events.extend([
            json!({"N": "absence#2", "G": 13, "dateDebut": "22/09/2026"}),
            json!({"N": "delay#2", "G": 14, "date": "23/09/2026 08:00:00"}),
            json!({"N": "punishment#1", "G": 41, "dateDebut": "24/09/2026"}),
        ]);
    });
    samples.edit("PageActualites_student", |data| {
        data["listeModesAff"][0]["listeActualites"]["V"] = json!([{
            "N": "news#1", "L": "School news", "datePublication": "21/09/2026"
        }]);
    });
    samples.edit("ListeMessagerie_student", |data| {
        let rows = data["listeMessagerie"]["V"].as_array_mut().unwrap();
        rows[0]["nombreMessages"] = json!(3);
        rows.push(json!({
            "N": "0", "estUneDiscussion": true, "nombreMessages": 1,
            "objet": "Meeting", "initiateur": "Teacher", "profondeur": 0
        }));
    });
    fs::write(report_path, published_report).unwrap();
    let api = Arc::new(FixtureApi::open(&samples.0, Space::Student).unwrap());
    let repository = Repository::new(account, cache, api.clone()).unwrap();
    let updated = repository.sync(day).await.unwrap();
    assert_eq!(updated.failures, vec![]);
    assert_eq!(updated.changes.len(), 16, "{:?}", updated.changes);
    let count = |predicate: fn(&Change) -> bool| {
        updated
            .changes
            .iter()
            .filter(|change| predicate(change))
            .count()
    };
    assert_eq!(
        count(
            |change| matches!(change, Change::NewGrade(grade) if grade.reference.id == "new-grade")
        ),
        1
    );
    assert_eq!(count(|change| matches!(change, Change::HomeworkDone(_))), 1);
    assert_eq!(
        count(|change| matches!(change, Change::HomeworkUndone(_))),
        1
    );
    assert_eq!(count(|change| matches!(change, Change::NewHomework(_))), 1);
    assert_eq!(
        count(|change| matches!(change, Change::LessonCancelled(_))),
        1
    );
    assert_eq!(
        count(|change| matches!(change, Change::LessonModified(_))),
        1
    );
    assert_eq!(
        count(|change| matches!(change, Change::EvaluationAdded(_))),
        1
    );
    assert_eq!(count(|change| matches!(change, Change::NewAbsence(_))), 1);
    assert_eq!(count(|change| matches!(change, Change::NewDelay(_))), 1);
    assert_eq!(
        count(|change| matches!(change, Change::NewPunishment(_))),
        1
    );
    assert_eq!(count(|change| matches!(change, Change::NewNews(_))), 1);
    assert_eq!(count(|change| matches!(change, Change::NewMessage(_))), 1);
    assert_eq!(
        count(|change| matches!(change, Change::NewDiscussion(_))),
        1
    );
    assert_eq!(
        count(|change| matches!(change, Change::ReportPublished(_))),
        3
    );
    assert_eq!(api.request_count(), 18);
}
