use std::{fs, path::PathBuf, sync::Arc};

use chrono::NaiveDate;
use pronote_core::{
    accounts::Account,
    api::PronoteApi,
    fixtures::{parse_capture, FixtureApi},
    model::{LessonStatus, Reference, ReportAvailability, WidgetPresence},
    parse,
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

fn fixture(name: &str) -> Value {
    let path = fixture_root().join("demo").join(format!("{name}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn retains_screen_fields_from_real_fixtures() {
    let timetable = parse::timetable(&fixture("PageEmploiDuTemps_week_student"));
    assert!(timetable.lessons.iter().any(|lesson| {
        lesson.status == LessonStatus::Notice("Changement de salle".into()) && !lesson.cancelled
    }));
    assert!(timetable
        .lessons
        .iter()
        .any(|lesson| lesson.replacement && lesson.status_label.is_none()));
    assert!(timetable
        .attendance_overlay
        .iter()
        .filter_map(|day| day.lunch.as_ref())
        .any(|marker| marker
            .icon
            .as_ref()
            .is_some_and(|icon| icon.delete == Some(true) && icon.text.is_some())));
    let homework = parse::homework(&fixture("PageCahierDeTexte_homework_student"));
    assert_eq!(homework[0].duration, Some(0.0));
    assert_eq!(homework[0].done, Some(false));
    assert_eq!(homework[0].description.plain_text(), "Fixture text");
    let log = parse::lesson_log(&fixture("PageCahierDeTexte_lessons_student"));
    assert!(!log.resources[0].reference.id.is_empty());
    assert!(log.resources[0].date.is_some() && log.resources[0].subject.is_some());
    assert_eq!(log.resources[0].themes.len(), 1);
    assert!(log.resources[1].forum);
    let detail = parse::lesson_log(&fixture("donneesContenusCDT_student"));
    assert!(detail.entries[0].entries[0].pathway.is_none());
    for role in ["student", "parent"] {
        let grades = parse::grades(&fixture(&format!("DernieresNotes_{role}")));
        assert!(grades.assignment_details && grades.subject_details);
        assert!(grades
            .assignments
            .iter()
            .all(|grade| grade.subject.is_some() && grade.scale.is_some()));
        let quiz = grades
            .assignments
            .iter()
            .find_map(|grade| grade.quiz.as_ref())
            .unwrap();
        assert_eq!(quiz.execution.kind, Some(56));
        assert_eq!(quiz.quiz.as_ref().unwrap().kind, Some(55));
        assert_eq!(quiz.correction_published, Some(false));
        assert!(grades.overall.student_and_class().is_some());
        assert!(grades
            .assignments
            .iter()
            .any(|grade| grade.mark.as_ref().is_some_and(|mark| mark.raw == "17,5")));
        let evaluations = parse::evaluations(&fixture(&format!("DernieresEvaluations_{role}")));
        assert!(evaluations[0]
            .levels
            .windows(2)
            .all(|pair| pair[0].order <= pair[1].order));
        let report = parse::report_card(&fixture(&format!("PageBulletins_{role}")));
        assert_eq!(report.availability, ReportAvailability::Published);
        assert_eq!(report.summary_rows[0].rounding, "0");
        assert_eq!(report.comments_editable, Some(false));
        assert!(report.mention_flags[0].contains_key("imprimee"));
        assert!(report.pathway_kind_allowed.iter().any(Option::is_some));
        let competency = parse::competency_report(&fixture(&format!("BulletinCompetences_{role}")));
        assert_eq!(
            competency.rows[0].service.as_ref().unwrap().label,
            "ANGLAIS LV1"
        );
        assert_eq!(
            competency.rows[0].service_label.plain_text(),
            "Fixture text"
        );
        assert!(competency.rows[0].level_hint.plain_text().contains("\r\n"));
        assert_eq!(competency.rows[0].relations.len(), 5);
    }

    let attendance = parse::attendance(&fixture("PagePresence_annee_student"));
    assert_eq!(attendance.totals[0].total, Some(61));
    assert_eq!(attendance.totals[0].unjustified, Some(10));
    assert_eq!(attendance.totals[0].hours.as_deref(), Some("166h30"));
    assert_eq!(attendance.events[0].settled, Some(false));
    assert_eq!(attendance.events[0].justified, Some(true));
    assert!(attendance.events[0]
        .page
        .as_ref()
        .unwrap()
        .absence
        .is_some());
    assert_eq!(attendance.events[3].duration, Some(0.0));
    assert!(attendance.events[3].decision_role.is_some());
    let period = parse::attendance(&fixture("PagePresence_parent"));
    assert_eq!(period.totals[0].total, Some(0));
    assert!(period.events[0].message.is_some());
    let menus = parse::menus(&fixture("PageMenus_student"));
    assert!(menus.days[0].meals[0].courses[0].foods[0].labels[0]
        .colour
        .is_some());

    let home = parse::home(&fixture("PageAccueil_student"));
    assert_eq!(home.widgets["actualites"], WidgetPresence::Absent);
    assert_eq!(home.widgets["partenaireCDI"], WidgetPresence::Placeholder);
    assert_eq!(home.homework[2].done, Some(true));
    assert!(home.homework[2].due.is_some() && home.homework[2].assigned.is_some());
    assert_eq!(
        home.kiosk_resources[0].publisher.as_deref(),
        Some("Génération 5")
    );
    assert!(!home.kiosk_resources[0].title.as_deref().unwrap().is_empty());
    let second_home = parse::home(&fixture("PageAccueil_parent_child2"));
    assert_eq!(
        second_home.widgets["travailAFaire"],
        WidgetPresence::Supplied
    );
    assert!(second_home.homework.is_empty());
    let parent_home = parse::home(&fixture("PageAccueil_parent"));
    assert_eq!(parent_home.attendance[1].can_edit, Some(true));
    assert!(parent_home.attendance[3].parent_acknowledged.is_some());
    let staff = parse::teaching_staff(&fixture("PageEquipePedagogique_student"));
    assert_eq!(staff[1].homeroom, Some(true));
    let prefs = parse::messaging_preferences(&fixture("PreferenceMessagerie_parent"));
    assert!(prefs.non_working_days[2].holiday);
    let child = parse::child_information(&fixture("PageMesEnfants_parent"));
    assert!(child.login.is_some() && child.has_password);
}

#[test]
fn checks_all_second_pass_captures() {
    let manifest = fs::read_to_string(fixture_root().join("requests.jsonl")).unwrap();
    let mut count = 0;
    for line in manifest.lines().skip(71) {
        let record: Value = serde_json::from_str(line).unwrap();
        let name = record["fixture"].as_str().unwrap();
        let payload = fixture(name);
        match record["function"].as_str().unwrap() {
            "SaisieTAFFaitEleve" => assert_eq!(payload, json!({})),
            "PageCahierDeTexte" => {
                let homework = parse::homework(&payload);
                assert!(homework
                    .iter()
                    .any(|task| task.submission_kind == Some(2) && task.done == Some(false)));
            }
            "ListeMessagerie" => {
                let discussions = parse::discussions(&payload);
                assert!(discussions.rows.iter().any(|row| row.depth == Some(1)));
                assert_eq!(discussions.rows[0].possessions.len(), 2);
            }
            "ListeMessages" => {
                let detail = parse::messages(&payload);
                assert!(!detail.items.is_empty());
                assert!(detail.items.iter().all(|message| message.sent_at.is_some()
                    && message.date_label.is_some()
                    && message.is_html.is_some()
                    && message.is_aside.is_some()
                    && message.non_owned.is_some()
                    && message.possession.is_some()));
                assert!(detail.reply_context.is_some());
                assert!(detail
                    .reply_actions
                    .iter()
                    .all(|reply| reply.reference.kind.is_some()));
                assert!(detail.possession_count.is_some());
            }
            "FichiersExternes" => assert!(payload.to_string().contains("application/pdf")),
            "GenerationPDF" => assert!(parse::typed(&payload["url"]).as_str().is_some()),
            "MediaCentre" => assert_eq!(payload, json!({})),
            "ForumPedagogique"
            | "ListeRechercheDeStage"
            | "ListeOffresStages"
            | "ManuelsNumeriques"
            | "listeRessourceKiosque"
            | "listeManuelsRessourcesGranulaires"
            | "Casier" => {
                let capture: Capture = serde_json::from_value(record).unwrap();
                let parsed = parse_capture(&capture.function, capture.onglet, &payload).unwrap();
                spot(&capture, &parsed);
            }
            other => panic!("missing second-pass fixture check for {other}"),
        }
        count += 1;
    }
    assert_eq!(count, 22);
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
        "Casier" => "Casier",
        "CentraleNotifications" => "CentraleNotifications",
        "DernieresEvaluations" => "DernieresEvaluations",
        "DernieresNotes" => "DernieresNotes",
        "DetailEvaluationsCompetences" => "DetailEvaluationsCompetences",
        "FicheEleve" => "FicheEleve",
        "ForumPedagogique" => "ForumPedagogique",
        "ListeAppreciations" => "ListeAppreciations",
        "ListeConvocationsEleve" => "ListeConvocationsEleve",
        "ListeMessagerie" => "ListeMessagerie",
        "ListeMessages" => "ListeMessages",
        "ListeOffresStages" => "ListeOffresStages",
        "ListePaliers" => "ListePaliers",
        "ListePeriodes" => "ListePeriodes",
        "ListeRechercheDeStage" => "ListeRechercheDeStage",
        "ListeServices" => "ListeServices",
        "ListeTousLesThemes" => "ListeTousLesThemes",
        "ListeTousPiliersDeCompetence" => "ListeTousPiliersDeCompetence",
        "ManuelsNumeriques" => "ManuelsNumeriques",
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
        "listeManuelsRessourcesGranulaires" => "listeManuelsRessourcesGranulaires",
        "listeRessourceKiosque" => "listeRessourceKiosque",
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
        "Casier" => {
            assert_eq!(parsed["kind"], 0);
            count(&parsed["categories"], 4);
            assert_eq!(parsed["reports"][0]["kind"], 2);
            assert_eq!(parsed["reports"][0]["period"]["kind"], 2);
            assert_eq!(parsed["competencies"][0]["kind"], 3);
            assert_eq!(parsed["diploma"]["is_cfg"], false);
            assert_eq!(parsed["requested"][0]["deposit_open"], true);
            assert_eq!(parsed["requested"][0]["required"], true);
            count(&parsed["inbox"], 0);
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
        "ForumPedagogique" => {
            count(parsed, 1);
            assert_eq!(parsed[0]["before"], "19:00:00");
            assert_eq!(parsed[0]["after"], "12:00:00");
            assert_eq!(parsed[0]["moderation"], "GMF_APriori");
            assert_eq!(parsed[0]["publication_state"], "EP_Ferme");
            assert_eq!(parsed[0]["members"], 28);
            count(&parsed[0]["themes"], 1);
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
        "ListeOffresStages" => {
            count(parsed, 4);
            assert_eq!(parsed[0]["head_office"], true);
            assert_eq!(parsed[0]["activity"]["kind"], 63);
            count(&parsed[0]["address"]["lines"], 1);
            assert_eq!(parsed[0]["offers"][0]["days"], 5);
            assert_eq!(parsed[0]["offers"][0]["filled"], 0);
            assert_eq!(parsed[0]["offers"][0]["date"], "2026-08-31");
        }
        "ListeRechercheDeStage" => {
            count(parsed, 1);
            assert_eq!(parsed[0]["can_edit"], false);
            count(&parsed[0]["step_kinds"], 0);
        }
        "ManuelsNumeriques" => {
            count(parsed, 1);
            assert_eq!(parsed[0]["title"], "Fixture text");
            assert_eq!(parsed[0]["has_link"], false);
            assert_eq!(parsed[0]["supported_actions"], "[0]");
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
        "listeRessourceKiosque" | "listeManuelsRessourcesGranulaires" => assert!(parsed.is_null()),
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
    "MediaCentre",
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
    assert_eq!(
        serde_json::to_value(repository.home().await.unwrap().data).unwrap(),
        serde_json::to_value(&fresh.data).unwrap()
    );
    assert_eq!(api.request_count(), 1);
    let key = format!("account/{}/data-v2/2026-08-31/initial/home", account.id);
    let data = serde_json::to_string(&fresh.data).unwrap();
    cache.put(&key, &data, 1_700_000_000).unwrap();
    let cached = Repository::cached_only(account, cache);
    let stale = cached.home().await.unwrap();
    assert_eq!(stale.freshness, Freshness::Stale(stale.fetched_at));
    assert_eq!(stale.fetched_at.timestamp(), 1_700_000_000);
    assert_eq!(
        serde_json::to_value(stale.data).unwrap(),
        serde_json::to_value(&fresh.data).unwrap()
    );
    assert!(cached.refresh_home().await.is_err());
}

#[tokio::test]
async fn keeps_parent_children_in_separate_cache_entries() {
    let api = Arc::new(FixtureApi::open(fixture_root(), Space::Parent).unwrap());
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    let mut account = sample_account(Space::Parent);
    let roster = pronote_core::parse::user(&api.user_params().await);
    account.choose_child(&roster, 0).unwrap();
    let first = Repository::new(account.clone(), cache.clone(), api.clone()).unwrap();
    assert_eq!(first.home().await.unwrap().data.timetable.lessons.len(), 6);
    account.choose_child(&roster, 1).unwrap();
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
async fn unchanged_sync_is_silent_after_references_rotate_and_rows_reorder() {
    let samples = FixtureCopy::new();
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    let account = sample_account(Space::Student);
    let date = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    let open = || {
        let api = Arc::new(FixtureApi::open(&samples.0, Space::Student).unwrap());
        Repository::new(account.clone(), cache.clone(), api).unwrap()
    };
    let before = open().sync(date).await.unwrap();
    assert!(before.changes.is_empty());

    fn rotate(value: &mut Value, reorder: bool) {
        match value {
            Value::Object(object) => {
                if let Some(id) = object.get_mut("N") {
                    if let Some(opaque) = id.as_str().filter(|id| id.contains('#')) {
                        *id = json!(format!("rotated-{opaque}"));
                    }
                }
                for child in object.values_mut() {
                    rotate(child, reorder);
                }
            }
            Value::Array(values) => {
                if reorder {
                    values.reverse();
                }
                for child in values {
                    rotate(child, reorder);
                }
            }
            _ => {}
        }
    }

    for name in [
        "ParametresUtilisateur_student",
        "PageEmploiDuTemps_week_student",
        "PageCahierDeTexte_homework_student",
        "DernieresNotes_student",
        "DernieresEvaluations_student",
        "PagePresence_annee_student",
        "PageBulletins_student",
        "PageActualites_student",
    ] {
        samples.edit(name, |payload| {
            rotate(payload, name != "ParametresUtilisateur_student");
        });
    }
    let after = open().sync(date).await.unwrap();
    let scope = |result: &pronote_core::sync::SyncResult| {
        result
            .observed
            .iter()
            .fold(std::collections::BTreeMap::new(), |mut scope, name| {
                *scope.entry(name.clone()).or_insert(0) += 1;
                scope
            })
    };
    assert_eq!(scope(&before), scope(&after));
    assert!(after.changes.is_empty());
}

#[tokio::test]
async fn sync_keeps_partial_baselines_and_recovers_committed_notifications() {
    let samples = FixtureCopy::new();
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    let account = sample_account(Space::Student);
    let day = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    let api = Arc::new(FixtureApi::open(&samples.0, Space::Student).unwrap());
    let repository = Repository::new(account.clone(), cache.clone(), api).unwrap();
    let baseline = repository.sync(day).await.unwrap();
    assert!(baseline.changes.is_empty());
    let grade_path = samples.0.join("demo/DernieresNotes_student.json");
    let complete_grade = fs::read(&grade_path).unwrap();
    samples.edit("DernieresNotes_student", |data| {
        *data = json!({"listeDevoirs": {}})
    });
    let partial = repository.sync(day).await.unwrap();
    assert!(partial
        .failures
        .iter()
        .any(|failure| failure.resource == "grades"));
    assert!(partial.pending.is_empty());
    samples.edit("DernieresNotes_student", |data| {
        *data = json!({"listeDevoirs": []})
    });
    assert!(repository.sync(day).await.unwrap().changes.is_empty());
    fs::write(&grade_path, complete_grade).unwrap();
    assert!(repository.sync(day).await.unwrap().changes.is_empty());

    samples.edit("DernieresNotes_student", |data| {
        let grades = data["listeDevoirs"]["V"].as_array_mut().unwrap();
        let mut grade = grades[0].clone();
        for (index, row) in grades.iter_mut().enumerate() {
            row["N"] = json!(format!("rotated-grade-{index}"));
        }
        grade["N"] = json!("new-grade");
        grade["date"]["V"] = json!("22/09/2026");
        grades.reverse();
        grades.push(grade);
    });
    let api = Arc::new(FixtureApi::open(&samples.0, Space::Student).unwrap());
    let repository = Repository::new(account.clone(), cache.clone(), api).unwrap();
    let updated = repository.sync(day).await.unwrap();
    assert!(!updated.changes.is_empty());
    assert!(updated.changes.iter().all(
        |change| matches!(change, Change::NewGrade(grade) if grade.reference.id == "new-grade")
    ));
    let restarted = Repository::cached_only(account, cache);
    assert_eq!(restarted.pending_notifications().unwrap(), updated.pending);
    let ids = updated
        .pending
        .iter()
        .map(|event| event.id.clone())
        .collect::<Vec<_>>();
    restarted.acknowledge_notifications(&ids).unwrap();
    restarted.acknowledge_notifications(&ids).unwrap();
    assert!(repository.sync(day).await.unwrap().pending.is_empty());
}

#[tokio::test]
async fn attendance_message_takes_precedence_over_an_empty_list() {
    let samples = FixtureCopy::new();
    for name in ["PagePresence_student", "PagePresence_annee_student"] {
        samples.edit(name, |data| {
            *data = json!({"message": "Attendance withheld", "listeAbsences": []});
        });
    }
    let api = Arc::new(FixtureApi::open(&samples.0, Space::Student).unwrap());
    let repository = Repository::new(
        sample_account(Space::Student),
        Arc::new(SqliteCache::in_memory().unwrap()),
        api,
    )
    .unwrap();
    assert_eq!(
        repository
            .refresh_absences(Default::default())
            .await
            .unwrap_err()
            .to_string(),
        "Attendance withheld"
    );
    let outcome = repository
        .sync(NaiveDate::from_ymd_opt(2026, 9, 21).unwrap())
        .await
        .unwrap();
    assert!(outcome
        .failures
        .iter()
        .any(|failure| failure.resource == "attendance"
            && failure.kind == pronote_core::sync::SyncFailureKind::Denied));
    assert!(!outcome.observed.iter().any(|name| name == "attendance"));
}
