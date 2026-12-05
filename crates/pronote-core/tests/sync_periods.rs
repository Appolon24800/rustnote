use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{Datelike, NaiveDate};
use pronote_core::{
    accounts::Account,
    api::PronoteApi,
    model::Reference,
    repository::{PeriodSelection, Repository, RepositoryError},
    sync::{Change, SyncFailureKind},
};
use pronote_protocol::{Error, InstanceParams, Request, Space};
use pronote_store::SqliteCache;
use serde_json::{json, Value};

struct PeriodApi {
    year: i32,
    ids: [&'static str; 2],
    default: usize,
    reports: Mutex<[Value; 2]>,
    grades: Mutex<[Vec<Value>; 2]>,
}

impl PeriodApi {
    fn new(year: i32, ids: [&'static str; 2], default: usize) -> Arc<Self> {
        Arc::new(Self {
            year,
            ids,
            default,
            reports: Mutex::new([
                json!({"strInfoDatePublication": "Not yet published"}),
                json!({}),
            ]),
            grades: Mutex::new([
                vec![grade(year, "first", "20")],
                vec![grade(year, "second", "20")],
            ]),
        })
    }

    fn date(&self, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(self.year, month, day).unwrap()
    }
}

fn grade(year: i32, id: &str, scale: &str) -> Value {
    json!({
        "N": id, "G": 6, "L": "Test", "date": format!("21/09/{year}"),
        "note": "14", "bareme": scale
    })
}

#[async_trait]
impl PronoteApi for PeriodApi {
    async fn call(&self, request: Request, member: Option<&Reference>) -> Result<Value, Error> {
        assert!(member.is_none());
        let period = match request.function {
            "DernieresNotes" => &request.data["Periode"],
            "PageBulletins" => &request.data["periode"],
            function => panic!("unexpected request: {function}"),
        };
        assert_eq!(period["G"], 2);
        let index = self.ids.iter().position(|id| period["N"] == *id).unwrap();
        Ok(match request.function {
            "DernieresNotes" => json!({"listeDevoirs": self.grades.lock().unwrap()[index]}),
            "PageBulletins" => self.reports.lock().unwrap()[index].clone(),
            _ => unreachable!(),
        })
    }

    async fn params(&self) -> InstanceParams {
        InstanceParams {
            first_monday: Some(self.date(9, 1)),
            ..InstanceParams::default()
        }
    }

    async fn user_params(&self) -> Value {
        let bounds = [
            (self.date(9, 1), self.date(10, 31)),
            (self.date(11, 1), self.date(12, 31)),
        ];
        let periods = [self.default, 1 - self.default].map(|index| {
            let (start, end) = bounds[index];
            json!({"N": self.ids[index], "G": 2, "A": true,
                "L": format!("Term {}", index + 1),
                "dateDebut": start.format("%d/%m/%Y").to_string(),
                "dateFin": end.format("%d/%m/%Y").to_string()})
        });
        let period_tabs = [198, 13].map(|tab| {
            json!({
                "G": tab, "periodeParDefaut": {"N": self.ids[self.default], "G": 2},
                "listePeriodes": periods
            })
        });
        json!({
            "listeOnglets": [{"G": 198}, {"G": 13}],
            "ressource": {
                "G": 4, "N": "pupil", "classeDEleve": {"N": "class", "L": "Class"},
                "listeOngletsPourPeriodes": period_tabs
            }
        })
    }

    fn space(&self) -> Space {
        Space::Student
    }
}

#[tokio::test]
async fn keeps_prior_term_baselines_and_detects_one_real_report_publication() {
    let account = Account::new(
        "School",
        Space::Student,
        "https://school.invalid/pronote/",
        "user",
    );
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    let first = PeriodApi::new(2026, ["t1", "t2"], 0);
    let repo = Repository::new(account.clone(), cache.clone(), first.clone()).unwrap();
    let day = first.date(9, 21);
    let baseline = repo.sync(day).await.unwrap();
    assert!(baseline.changes.is_empty());
    assert!(baseline.failures.iter().any(|failure| {
        failure.resource == "report" && failure.kind == SyncFailureKind::Partial
    }));

    let next = PeriodApi::new(2026, ["rotated-t1", "rotated-t2"], 1);
    *next.grades.lock().unwrap() = [
        vec![grade(day.year(), "rotated-grade", "30")],
        vec![grade(day.year(), "rotated-grade-2", "20")],
    ];
    let repo = Repository::new(account.clone(), cache.clone(), next.clone()).unwrap();
    assert_eq!(
        repo.refresh_grades(PeriodSelection::Default)
            .await
            .unwrap()
            .data
            .assignments[0]
            .reference
            .id,
        "rotated-grade-2"
    );
    assert!(repo
        .sync(next.date(11, 15))
        .await
        .unwrap()
        .changes
        .is_empty());

    next.grades.lock().unwrap()[0].push(grade(day.year(), "late", "20"));
    next.reports.lock().unwrap()[0] = json!({
        "Classe": {"N": "class", "L": "Class"},
        "ObjetListeAppreciations": {"ListeAppreciations": [{"L": "Passed term"}]}
    });
    let updated = repo.sync(next.date(11, 15)).await.unwrap();
    assert!(matches!(
        updated.changes.as_slice(),
        [Change::NewGrade(grade), Change::ReportPublished { label, .. }]
            if grade.reference.id == "late" && label == "Term 1"
    ));
    assert!(repo
        .sync(next.date(11, 15))
        .await
        .unwrap()
        .changes
        .is_empty());

    let following = PeriodApi::new(2027, ["next-t1", "next-t2"], 0);
    let newer = Repository::new(account, cache, following.clone()).unwrap();
    let new_year = newer.sync(following.date(9, 21)).await.unwrap();
    assert!(new_year.changes.is_empty());
    assert_eq!(new_year.pending, updated.pending);
    assert!(matches!(
        repo.sync(day).await,
        Err(RepositoryError::ObsoleteSchoolYear)
    ));
    assert_eq!(newer.pending_notifications().unwrap(), updated.pending);
}
