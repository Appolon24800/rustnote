//! Replays captured response payloads through the same API as a live session.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use async_trait::async_trait;
use chrono::NaiveDate;
use pronote_protocol::{Error, InstanceParams, Request, Space};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{api::PronoteApi, model::Reference, parse};

#[derive(Deserialize)]
struct Capture {
    fixture: String,
    function: String,
    onglet: Option<u32>,
    member: Option<String>,
    #[serde(default)]
    data: Value,
}

/// API that reads saved responses and never opens a network connection.
pub struct FixtureApi {
    directory: PathBuf,
    index: Vec<Capture>,
    space: Space,
    user: Value,
    calls: AtomicUsize,
}

impl FixtureApi {
    /// Loads a fixture root or its `demo` subdirectory and the sibling request catalog.
    pub fn open(path: impl AsRef<Path>, space: Space) -> Result<Self, Error> {
        let path = path.as_ref();
        let (directory, manifest) = if path.join("requests.jsonl").is_file() {
            let demo = path.join("demo");
            (
                if demo.is_dir() { demo } else { path.to_owned() },
                path.join("requests.jsonl"),
            )
        } else {
            let manifest = path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join("requests.jsonl");
            (path.to_owned(), manifest)
        };
        let index = fs::read_to_string(manifest)
            .map_err(fixture_io)?
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str::<Capture>(line).map_err(fixture_json))
            .collect::<Result<Vec<_>, _>>()?;
        let mut user = read(
            &directory,
            match space {
                Space::Parent => "ParametresUtilisateur_parent",
                Space::Student => "ParametresUtilisateur_student",
                _ => {
                    return Err(Error::Unsupported(
                        "demo fixtures contain student and parent spaces".into(),
                    ))
                }
            },
        )?;
        // The redactor replaces both pupils' names with the same label. Give the
        // replay roster distinct synthetic names; never alter their wire references.
        if let Some(children) = user["ressource"]["listeRessources"].as_array_mut() {
            for child in children {
                if child["L"] == "Fixture text" {
                    if let Some(position) = child["P"].as_i64() {
                        child["L"] = json!(format!("Fixture pupil {position}"));
                    }
                }
                fixture_period_labels(child);
            }
        } else {
            fixture_period_labels(&mut user["ressource"]);
        }
        Ok(Self {
            directory,
            index,
            space,
            user,
            calls: AtomicUsize::new(0),
        })
    }

    /// Returns how many data calls this instance has handled.
    pub fn request_count(&self) -> usize {
        self.calls.load(Ordering::Relaxed)
    }

    fn select<'a>(&'a self, request: &Request, member: Option<&Reference>) -> Option<&'a Capture> {
        self.index
            .iter()
            .filter(|record| {
                let role =
                    if record.fixture.ends_with("_parent") || record.fixture.contains("_parent_") {
                        Space::Parent
                    } else {
                        Space::Student
                    };
                role == self.space
                    && record.function == request.function
                    && record.onglet == request.onglet
            })
            .max_by_key(|record| {
                let exact = record.data == request.data;
                let member_match =
                    record.member.as_deref() == member.map(|member| member.id.as_str());
                let matching_keys = record
                    .data
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter(|(key, value)| request.data.get(*key) == Some(*value))
                    .count();
                let shape = ["NumeroSemaine", "DateDebut", "periode"]
                    .into_iter()
                    .filter(|key| {
                        record.data.get(*key).is_some() == request.data.get(*key).is_some()
                    })
                    .count();
                (
                    member_match,
                    exact,
                    shape,
                    matching_keys,
                    !record.fixture.ends_with("_child2"),
                )
            })
    }
}

fn fixture_period_labels(resource: &mut Value) {
    if let Some(maps) = resource["listeOngletsPourPeriodes"]["V"].as_array_mut() {
        for map in maps {
            if let Some(periods) = map["listePeriodes"]["V"].as_array_mut() {
                for (index, period) in periods.iter_mut().enumerate() {
                    if period["L"] == "Fixture text" {
                        period["L"] = json!(format!("Fixture period {}", index + 1));
                    }
                }
            }
        }
    }
}

fn read(directory: &Path, name: &str) -> Result<Value, Error> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err(Error::Protocol("invalid fixture filename".into()));
    }
    serde_json::from_slice(&fs::read(directory.join(format!("{name}.json"))).map_err(fixture_io)?)
        .map_err(fixture_json)
}

fn fixture_io(error: std::io::Error) -> Error {
    Error::Transport(format!("fixture I/O: {error}"))
}

fn fixture_json(error: serde_json::Error) -> Error {
    Error::Protocol(format!("invalid fixture JSON: {error}"))
}

#[async_trait]
impl PronoteApi for FixtureApi {
    async fn call_once_at_generation(
        &self,
        generation: u64,
        request: Request,
        member: Option<&Reference>,
    ) -> Result<Value, Error> {
        self.call_at_generation(generation, request, member).await
    }

    async fn call(&self, request: Request, member: Option<&Reference>) -> Result<Value, Error> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        if self.space == Space::Parent && request.onglet.is_some() && member.is_none() {
            return Err(Error::Protocol(
                "fixture replay requires a parent member".into(),
            ));
        }
        let record = self.select(&request, member).ok_or_else(|| {
            Error::Unsupported(format!(
                "no fixture for {} on tab {:?}",
                request.function, request.onglet
            ))
        })?;
        let member_id = member.map(|item| item.id.as_str());
        let child_two = self
            .index
            .iter()
            .find(|row| row.fixture == "PageAccueil_parent_child2")
            .and_then(|row| row.member.as_deref());
        if member_id.is_some() && member_id == child_two && record.member.as_deref() != member_id {
            return Err(Error::Unsupported(
                "no fixture for the selected child and resource".into(),
            ));
        }
        read(&self.directory, &record.fixture)
    }

    async fn params(&self) -> InstanceParams {
        // The capture starts in week 4 on 21 September and contains no
        // standalone FonctionParametres payload.
        InstanceParams {
            first_monday: NaiveDate::from_ymd_opt(2026, 8, 31),
            last_date: NaiveDate::from_ymd_opt(2027, 6, 30),
            version: Some("2026.2.9".into()),
            raw: json!({"General": {"PremiereDate": {"_T": 7, "V": "01/09/2026"}},
                "DateDemo": {"_T": 7, "V": "21/09/2026"}}),
            ..InstanceParams::default()
        }
    }

    async fn user_params(&self) -> Value {
        self.user.clone()
    }

    fn space(&self) -> Space {
        self.space
    }
}

/// Converts any captured response to its public domain model for inspection.
pub fn parse_capture(function: &str, tab: Option<u32>, payload: &Value) -> Result<Value, Error> {
    macro_rules! output {
        ($parse:ident) => {
            serde_json::to_value(parse::$parse(payload))
        };
    }
    let data = match function {
        "BulletinCompetences" => output!(competency_report),
        "Casier" => output!(document_inbox),
        "CentraleNotifications" => output!(notification_centre),
        "DernieresEvaluations" => output!(evaluations),
        "DernieresNotes" => output!(grades),
        "DetailEvaluationsCompetences" => output!(evaluation_details),
        "FicheEleve" => output!(student_record),
        "ForumPedagogique" => output!(forum_topics),
        "ListeAppreciations" => output!(appreciations),
        "ListeConvocationsEleve" => output!(convocations),
        "ListeMessagerie" => output!(discussions),
        "ListeMessages" => output!(messages),
        "ListeOffresStages" => output!(internship_companies),
        "ListePaliers" => output!(frameworks),
        "ListePeriodes" => output!(periods),
        "ListeRechercheDeStage" => output!(internship_search_sessions),
        "ListeServices" => output!(services),
        "ListeTousLesThemes" => output!(themes),
        "ListeTousPiliersDeCompetence" => output!(pillars),
        "ManuelsNumeriques" => output!(digital_textbooks),
        "MethodeCalculMoyenne" => output!(average_formula),
        "Navigation" => Ok(json!({})),
        "PageAccueil" => output!(home),
        "PageActualites" => output!(news),
        "PageAgenda" => output!(agenda),
        "PageBulletins" => output!(report_card),
        "PageCahierDeTexte" if tab == Some(88) => output!(homework),
        "PageCahierDeTexte" | "donneesContenusCDT" => output!(lesson_log),
        "PageEmploiDuTemps_DomainePresence" => output!(presence_domain),
        "PageEmploiDuTemps" => output!(timetable),
        "PageEquipePedagogique" => output!(teaching_staff),
        "PageInfosPerso" => output!(user_information),
        "PageMenus" => output!(menus),
        "PageMesEnfants" => output!(child_information),
        "PagePresence" => output!(attendance),
        "ParametresUtilisateur" => output!(user),
        "PreferenceMessagerie" => output!(messaging_preferences),
        "RDV" => output!(appointments),
        "RessourceEDT" => output!(timetable_resources),
        "listeManuelsRessourcesGranulaires" => output!(granular_textbook_resources),
        "listeRessourceKiosque" => output!(kiosk_basket),
        _ => return Err(Error::Unsupported(format!("no parser for {function}"))),
    };
    data.map_err(fixture_json)
}
