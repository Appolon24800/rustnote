//! Request payloads for PRONOTE functions.
//!
//! Each function builds the `data` object of a [`crate::session::Request`].
//! Tab numbers (`onglet`) are those of the mobile élève and parent spaces.
//!
//! The server exchanges typed values `{"_T": kind, "V": "text"}` for dates,
//! ranges and lists; [`typed`] builds and reads them. Elements (`N`, `G`, `L`)
//! are sent as the official client serialises them: those three keys only.

use chrono::{NaiveDate, NaiveDateTime};
use serde_json::{json, Value};

use crate::session::{InstanceParams, PeriodRef, Request};

/// Kinds of typed values the payloads use.
#[allow(missing_docs)]
pub mod typed {
    use super::{json, NaiveDate, NaiveDateTime, Value};
    use chrono::Timelike;

    /// Date and time as `dd/mm/yyyy[ h:m:s]`.
    pub const DATETIME: i64 = 7;
    /// Range or set of numbers as `[a..b,c]`.
    pub const DOMAINE: i64 = 8;
    /// Integer.
    pub const INTEGER: i64 = 20;
    /// List of elements.
    pub const ELEMENT_LIST: i64 = 24;
    /// Set of numbers as `[a,b]`.
    pub const NUMBER_SET: i64 = 26;

    /// A typed value.
    pub fn value(kind: i64, text: impl Into<String>) -> Value {
        json!({ "_T": kind, "V": text.into() })
    }

    /// A date at midnight, as the client sends a `Date` of a calendar day.
    pub fn date(day: NaiveDate) -> Value {
        value(DATETIME, format!("{} 0:0:0", day.format("%d/%m/%Y")))
    }

    /// A date without a time part.
    pub fn day(day: NaiveDate) -> Value {
        value(DATETIME, day.format("%d/%m/%Y").to_string())
    }

    /// A date and time.
    pub fn datetime(moment: NaiveDateTime) -> Value {
        value(
            DATETIME,
            format!(
                "{} {}:{}:{}",
                moment.format("%d/%m/%Y"),
                moment.hour(),
                moment.minute(),
                moment.second()
            ),
        )
    }

    /// A range of numbers: `[from..to]`, or `[from]` when both ends meet.
    pub fn range(from: i64, to: i64) -> String {
        if from == to {
            format!("[{from}]")
        } else {
            format!("[{from}..{to}]")
        }
    }

    /// A typed range.
    pub fn domaine(from: i64, to: i64) -> Value {
        value(DOMAINE, range(from, to))
    }

    /// The text of a set of numbers, consecutive ones as a range: `[0..3,7]`.
    pub fn set(items: &[i64]) -> String {
        let mut sorted = items.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        let mut parts: Vec<String> = Vec::new();
        let mut index = 0;
        while index < sorted.len() {
            let start = sorted[index];
            let mut end = start;
            while index + 1 < sorted.len() && sorted[index + 1] == end + 1 {
                index += 1;
                end = sorted[index];
            }
            parts.push(if start == end {
                start.to_string()
            } else {
                format!("{start}..{end}")
            });
            index += 1;
        }
        format!("[{}]", parts.join(","))
    }

    /// A typed set of numbers; consecutive numbers form a range.
    pub fn ensemble(items: &[i64]) -> Value {
        value(NUMBER_SET, set(items))
    }

    /// The value inside a typed value, or the value itself.
    pub fn untyped(value: &Value) -> &Value {
        match value.get("V") {
            Some(inner) if value.get("_T").is_some() => inner,
            _ => value,
        }
    }

    /// Items of a list, whether the server sent a typed list or a plain
    /// array. Empty for anything else.
    pub fn list_items(value: &Value) -> &[Value] {
        match untyped(value) {
            Value::Array(items) => items,
            _ => &[],
        }
    }

    /// The text of a value: a string, or the text of a typed value.
    pub fn text(value: &Value) -> Option<&str> {
        match untyped(value) {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    fn split_datetime(text: &str) -> Option<NaiveDateTime> {
        let (date, time) = match text.trim().split_once(' ') {
            Some((date, time)) => (date, Some(time)),
            None => (text.trim(), None),
        };
        let date = NaiveDate::parse_from_str(date, "%d/%m/%Y").ok()?;
        match time {
            None => date.and_hms_opt(0, 0, 0),
            Some(time) => {
                NaiveDateTime::parse_from_str(&format!("{date} {time}"), "%Y-%m-%d %H:%M:%S").ok()
            }
        }
    }

    /// Reads a date written as `dd/mm/yyyy`, with or without a time part.
    pub fn parse_date(text: &str) -> Option<NaiveDate> {
        split_datetime(text).map(|moment| moment.date())
    }

    /// Reads a date and time written as `dd/mm/yyyy h:m:s`.
    pub fn parse_datetime(text: &str) -> Option<NaiveDateTime> {
        split_datetime(text)
    }
}

/// Tab numbers of the élève and parent spaces, from
/// `ParametresUtilisateur.listeOnglets` on the demonstration instance
/// (2026-12-04). The parent space uses the same numbers.
pub mod onglet {
    pub const ACCUEIL: u32 = 7;
    pub const ACTUALITES: u32 = 8;
    pub const AGENDA: u32 = 9;
    pub const MENUS: u32 = 10;
    pub const RELEVE: u32 = 12;
    pub const BULLETINS: u32 = 13;
    pub const EMPLOI_DU_TEMPS: u32 = 16;
    pub const ABSENCES: u32 = 19;
    pub const EQUIPE_PEDAGOGIQUE: u32 = 37;
    pub const INFOS_PERSO: u32 = 49;
    pub const CAHIER_DE_TEXTE: u32 = 88;
    /// The lesson log, which reads `PageCahierDeTexte` too.
    pub const LESSON_LOG: u32 = 89;
    pub const BILAN_COMPETENCES: u32 = 100;
    pub const NOTES: u32 = 198;
    pub const EVALUATIONS: u32 = 201;
    pub const MESSAGERIE: u32 = 131;
}

/// The `ressource` object every élève request carries.
pub fn ressource(user_params: &Value) -> Value {
    user_params.get("ressource").cloned().unwrap_or(Value::Null)
}

/// Reduces a server element to the keys the official client serialises:
/// `N`, `G` and `L`.
pub fn element(value: &Value) -> Value {
    let value = typed::untyped(value);
    let mut out = json!({});
    for key in ["N", "G", "L"] {
        if let Some(field) = value.get(key) {
            if !field.is_null() {
                out[key] = field.clone();
            }
        }
    }
    out
}

/// The current member as the official client sends it in requests: the
/// `ressource` reduced to `N`, `G` and `L`.
pub fn member(user_params: &Value) -> Value {
    element(user_params.pointer("/ressource").unwrap_or(&Value::Null))
}

/// The class of the current member, `{"N", "L"}`, or an empty object.
pub fn class_of(user_params: &Value) -> Value {
    element(
        user_params
            .pointer("/ressource/classeDEleve")
            .unwrap_or(&Value::Null),
    )
}

/// The children of a parent account, as `ressource.listeRessources` lists
/// them. Empty on other spaces.
pub fn children(user_params: &Value) -> Vec<Value> {
    typed::list_items(
        user_params
            .pointer("/ressource/listeRessources")
            .unwrap_or(&Value::Null),
    )
    .to_vec()
}

/// The tab tree of the account, `ParametresUtilisateur.listeOnglets`: each
/// item is `{"G": tab}` with an optional `Onglet` list of sub-tabs.
pub fn tab_tree(user_params: &Value) -> &[Value] {
    typed::list_items(user_params.get("listeOnglets").unwrap_or(&Value::Null))
}

fn collect_tabs(items: &[Value], out: &mut Vec<u32>) {
    for item in items {
        if let Some(tab) = item.get("G").and_then(Value::as_u64) {
            out.push(tab as u32);
        }
        if let Some(sub) = item.get("Onglet") {
            collect_tabs(typed::list_items(sub), out);
        }
    }
}

/// Every tab number of the account's tab tree, parents before children.
pub fn tabs(user_params: &Value) -> Vec<u32> {
    let mut out = Vec::new();
    collect_tabs(tab_tree(user_params), &mut out);
    out
}

/// True when the account's tab tree contains `onglet`.
pub fn tab_allowed(user_params: &Value, onglet: u32) -> bool {
    tabs(user_params).contains(&onglet)
}

/// Tabs the server reports unread counts for, `listeOngletsNotification`.
pub fn notification_tabs(user_params: &Value) -> Vec<i64> {
    typed::list_items(
        user_params
            .get("listeOngletsNotification")
            .unwrap_or(&Value::Null),
    )
    .iter()
    .filter_map(Value::as_i64)
    .collect()
}

/// Tabs the instance hides although the account may use them,
/// `listeOngletsInvisibles`.
pub fn invisible_tabs(user_params: &Value) -> Vec<i64> {
    typed::list_items(
        user_params
            .get("listeOngletsInvisibles")
            .unwrap_or(&Value::Null),
    )
    .iter()
    .filter_map(Value::as_i64)
    .collect()
}

/// The user's own settings, `parametresUtilisateur`, a tree of booleans and
/// small values keyed by feature.
pub fn user_preferences(user_params: &Value) -> &Value {
    user_params
        .get("parametresUtilisateur")
        .unwrap_or(&Value::Null)
}

/// `SaisieParametresUtilisateur`: replaces the settings with `preferences`,
/// which must be the whole `parametresUtilisateur` object with the changes
/// applied.
pub fn set_user_preferences(preferences: Value) -> Request {
    Request::new(
        "SaisieParametresUtilisateur",
        onglet::ACCUEIL,
        json!({ "parametres": preferences }),
    )
}

fn tab_period_lists(user_params: &Value) -> &[Value] {
    // A parent's periods hang on its first child rather than on the account.
    let own = user_params.pointer("/ressource/listeOngletsPourPeriodes");
    let lists = match own {
        Some(lists) if !lists.is_null() => lists,
        _ => typed::list_items(
            user_params
                .pointer("/ressource/listeRessources")
                .unwrap_or(&Value::Null),
        )
        .first()
        .and_then(|child| child.get("listeOngletsPourPeriodes"))
        .unwrap_or(&Value::Null),
    };
    typed::list_items(lists)
}

/// The periods a tab offers, as `{"N", "G", "L"}` elements: the entry of
/// `listeOngletsPourPeriodes` whose `G` is `onglet`. Grades and reports need
/// the period with the genre of their own tab.
pub fn periods_for_tab(user_params: &Value, onglet: u32) -> Vec<Value> {
    tab_period_lists(user_params)
        .iter()
        .filter(|list| list.get("G").and_then(Value::as_u64) == Some(u64::from(onglet)))
        .flat_map(|list| typed::list_items(list.get("listePeriodes").unwrap_or(&Value::Null)))
        .map(element)
        .filter(|period| period.get("N").is_some())
        .collect()
}

/// The period a tab selects by default (`periodeParDefaut`), as an element.
pub fn default_period_for_tab(user_params: &Value, onglet: u32) -> Option<Value> {
    tab_period_lists(user_params)
        .iter()
        .find(|list| list.get("G").and_then(Value::as_u64) == Some(u64::from(onglet)))
        .and_then(|list| list.get("periodeParDefaut"))
        .map(element)
        .filter(|period| period.get("N").is_some())
}

// ---------------------------------------------------------------------------
// Home
// ---------------------------------------------------------------------------

/// `PageAccueil`: the widgets of the home page for the instance's current
/// date. Answers `ListeCours`, `travailAFaire`, `vieScolaire`, `notes`,
/// `agenda`, `menuDeLaCantine`, ... according to the account's widgets.
pub fn home() -> Request {
    Request::new(
        "PageAccueil",
        onglet::ACCUEIL,
        json!({ "avecConseilDeClasse": true }),
    )
}

/// `PageAccueil` with the full parameter set of the official client, which
/// lets the widgets of each section be refreshed one by one. `date` is the
/// day the timetable and the homework widgets show; `week` its week number.
pub fn home_on(date: NaiveDate, week: i64) -> Request {
    let day = typed::date(date);
    // The official client passes the instance's work date through as the
    // instance writes it: a typed date without a time part.
    let work_day = typed::day(date);
    Request::new(
        "PageAccueil",
        onglet::ACCUEIL,
        json!({
            "avecConseilDeClasse": true,
            "dateGrille": work_day,
            "EDT": { "date": Value::Null },
            "incidents": { "numeroSemaine": week },
            "exclusions": { "numeroSemaine": week },
            "donneesVS": { "date": day },
            "registreAppel": { "date": day, "dj": 2 },
            "previsionnelAbsServiceAnnexe": { "date": day },
            "donneesProfs": { "date": day },
            "personnelsAbsents": { "numeroSemaine": week },
            "coursNonAssures": { "numeroSemaine": week },
            "menuDeLaCantine": { "date": day },
            "TAFARendre": { "date": day },
            "partenaireCDI": { "CDI": {} },
            "tableauDeBord": { "date": day },
            "TAFEtActivites": { "date": day },
            "modificationsEDT": { "date": day },
        }),
    )
}

/// Answer to one question of a survey.
#[derive(Clone, PartialEq, Eq)]
pub enum SurveyAnswer {
    /// Leave the question unanswered.
    NotAnswered,
    /// Free text answer.
    Text(String),
    /// Ranks of the chosen options, starting at 1.
    Choice(Vec<i64>),
}

fn news_edit(actualite: &Value) -> Value {
    let mut row = element(actualite);
    row["E"] = json!(2);
    row["genrePublic"] = actualite["genrePublic"].clone();
    row["public"] = actualite["public"].clone();
    row["lue"] = json!(true);
    row
}

/// `SaisieAccueil`: applies explicit answers to one survey. Each answer
/// names a current question reference, not a row position in an older view.
pub fn answer_survey(
    actualite: &Value,
    answers: &[(Value, SurveyAnswer)],
) -> crate::Result<Request> {
    use crate::Error;
    if actualite["N"].is_null() || answers.is_empty() {
        return Err(Error::Protocol(
            "a survey reference and at least one answer are required".into(),
        ));
    }
    let questions = typed::list_items(&actualite["listeQuestions"]);
    let mut edits = Vec::new();
    for (reference, answer) in answers {
        let mut matches = questions
            .iter()
            .map(typed::untyped)
            .filter(|question| !reference.is_null() && question.get("N") == Some(reference));
        let question = matches.next().ok_or(Error::StaleReference)?;
        if matches.next().is_some() || edits.iter().any(|edit: &Value| edit["N"] == *reference) {
            return Err(Error::Protocol(
                "duplicate survey question reference".into(),
            ));
        }
        let genre = question["genreReponse"].as_i64();
        let response = typed::untyped(&question["reponse"]);
        let mut updated = element(response);
        updated["avecReponse"] = json!(!matches!(answer, SurveyAnswer::NotAnswered));
        match (genre, answer) {
            (Some(0..=3), SurveyAnswer::NotAnswered) => {}
            (Some(1), SurveyAnswer::Text(text)) => updated["valeurReponse"] = json!(text),
            (Some(2), SurveyAnswer::Choice(choices)) if choices.len() == 1 && choices[0] > 0 => {
                updated["valeurReponse"] = typed::ensemble(choices);
            }
            (Some(3), SurveyAnswer::Choice(choices))
                if !choices.is_empty() && choices.iter().all(|rank| *rank > 0) =>
            {
                updated["valeurReponse"] = typed::ensemble(choices);
            }
            _ => {
                return Err(Error::Protocol(
                    "answer does not match the survey question type".into(),
                ))
            }
        }
        let mut edit = element(question);
        edit["E"] = json!(2);
        edit["reponse"] = updated;
        edit["genreReponse"] = json!(genre);
        edits.push(edit);
    }
    let mut row = news_edit(actualite);
    row["listeQuestions"] = json!(edits);
    Ok(Request::new(
        "SaisieAccueil",
        onglet::ACCUEIL,
        json!({"listeActualites": [row]}),
    ))
}

/// `SaisieActualites`: marks received news items as read using the dedicated
/// read-state flag. No survey questions or answers are included.
pub fn mark_news_read(actualites: &[Value]) -> Request {
    let rows = actualites
        .iter()
        .map(|actualite| {
            let mut row = news_edit(actualite);
            row["marqueLueSeulement"] = json!(true);
            row["saisieActualite"] = json!(false);
            row
        })
        .collect::<Vec<_>>();
    Request::new(
        "SaisieActualites",
        onglet::ACTUALITES,
        json!({
            "genreSaisie": 0, "saisieActualite": false, "listeActualites": rows
        }),
    )
}

// ---------------------------------------------------------------------------
// Timetable
// ---------------------------------------------------------------------------

/// `PageEmploiDuTemps` for one week.
pub fn timetable(user_params: &Value, week: i64) -> Request {
    let ressource = ressource(user_params);
    Request::new(
        "PageEmploiDuTemps",
        onglet::EMPLOI_DU_TEMPS,
        json!({
            "ressource": ressource,
            "Ressource": ressource,
            "numeroSemaine": week,
            "NumeroSemaine": week,
            "avecAbsencesEleve": false,
            "avecConseilDeClasse": true,
            "estEDTPermanence": false,
            "avecAbsencesRessource": true,
            "avecDisponibilites": true,
            "avecInfosPrefsGrille": true,
        }),
    )
}

/// `PageEmploiDuTemps` for the week that contains `date`, in the form the
/// official mobile client sends: the day without a time part, under both
/// the lowercase and the capitalized key.
pub fn timetable_of(user_params: &Value, date: NaiveDate) -> Request {
    let ressource = member(user_params);
    let day = typed::day(date);
    Request::new(
        "PageEmploiDuTemps",
        onglet::EMPLOI_DU_TEMPS,
        json!({
            "ressource": ressource,
            "Ressource": ressource,
            "dateDebut": day,
            "DateDebut": day,
            "avecAbsencesEleve": false,
            "avecConseilDeClasse": true,
            "avecRetenuesEleve": true,
            "estEDTPermanence": false,
            "avecInfosPrefsGrille": true,
            "avecCoursSortiePeda": true,
            "avecAbsencesRessource": true,
            "avecDisponibilites": false,
        }),
    )
}

/// `RessourceEDT`: the timetables the account can display.
pub fn timetable_resources() -> Request {
    Request::new("RessourceEDT", onglet::EMPLOI_DU_TEMPS, json!({}))
}

/// `PageEmploiDuTemps_DomainePresence`: the weeks with lessons and the days
/// present, used to grey out days in a calendar.
pub fn timetable_presence_domain(user_params: &Value) -> Request {
    Request::new(
        "PageEmploiDuTemps_DomainePresence",
        onglet::EMPLOI_DU_TEMPS,
        json!({ "Ressource": member(user_params) }),
    )
}

fn contents_request(cahier_de_textes: &Value, for_homework: bool) -> Request {
    let mut data = json!({ "cahierDeTextes": element(cahier_de_textes) });
    if for_homework {
        data["pourTAF"] = Value::Bool(true);
    }
    Request::new("donneesContenusCDT", onglet::CAHIER_DE_TEXTE, data)
}

/// `donneesContenusCDT`: the lesson contents of one notebook, identified by
/// the `cahierDeTextes` element of a lesson or of a news item.
pub fn lesson_contents(cahier_de_textes: &Value) -> Request {
    contents_request(cahier_de_textes, false)
}

/// `donneesContenusCDT`: the contents a homework item was given from, the
/// `cahierDeTextes` element of a homework item.
pub fn homework_contents(cahier_de_textes: &Value) -> Request {
    contents_request(cahier_de_textes, true)
}

/// `GenerationPDF` for a whole-year timetable. The answer holds an `url`
/// to download with [`crate::session::Session::download`].
pub fn timetable_pdf(user_params: &Value, week: i64) -> Request {
    let ressource = member(user_params);
    Request::new(
        "GenerationPDF",
        onglet::EMPLOI_DU_TEMPS,
        json!({
            "genreGenerationPDF": 0,
            "estPlanning": false,
            "estPlanningParRessource": false,
            "estPlanningOngletParJour": false,
            "estPlanningParJour": false,
            "indiceJour": 0,
            "ressource": ressource,
            "ressources": [ressource],
            "avecCoursAnnules": true,
            "grilleInverse": false,
            "domaine": typed::domaine(week, week),
            "options": {
                "estEDTAnnuel": true,
                "portrait": false,
                "taillePolice": 8,
                "taillePoliceMin": 3,
                "couleur": 1,
                "renvoi": 0,
                "uneGrilleParSemaine": false,
                "inversionGrille": false,
                "ignorerLesPlagesSansCours": false,
            },
        }),
    )
}

// ---------------------------------------------------------------------------
// Homework
// ---------------------------------------------------------------------------

/// `PageCahierDeTexte` for the weeks from `week_from` to `week_to`.
pub fn homework(week_from: i64, week_to: i64) -> Request {
    Request::new(
        "PageCahierDeTexte",
        onglet::CAHIER_DE_TEXTE,
        json!({ "domaine": typed::domaine(week_from, week_to) }),
    )
}

/// `PageCahierDeTexte` on the lesson log tab ([`onglet::LESSON_LOG`]): the
/// lessons of the weeks from `week_from` to `week_to`, around `date`, for
/// the current student. This is the shape the official mobile client sends.
pub fn lesson_log(user_params: &Value, date: NaiveDate, week_from: i64, week_to: i64) -> Request {
    Request::new(
        "PageCahierDeTexte",
        onglet::LESSON_LOG,
        json!({
            "date": typed::day(date),
            "domaine": typed::domaine(week_from, week_to),
            "eleve": member(user_params),
        }),
    )
}

fn homework_done(id: Value, done: bool) -> Request {
    Request::new(
        "SaisieTAFFaitEleve",
        onglet::CAHIER_DE_TEXTE,
        json!({ "listeTAF": [{ "N": id, "E": 2, "TAFFait": done }] }),
    )
}

/// `SaisieTAFFaitEleve`: marks homework `done`. Only homework without an
/// online rendition can be marked; the server ignores the others.
pub fn set_homework_done(homework_id: i64, done: bool) -> Request {
    homework_done(Value::from(homework_id), done)
}

/// [`set_homework_done`] for an id the instance writes as text.
pub fn set_homework_done_ref(homework_id: &str, done: bool) -> Request {
    homework_done(Value::String(homework_id.to_owned()), done)
}

/// `SaisieTAFARendreEleve`: attaches an already uploaded file to a homework
/// or removes it (`uploaded` false). Uploading itself goes through
/// `uploadfilesession` and is not part of this crate.
pub fn set_homework_file(homework_id: &str, file_id: &str, uploaded: bool) -> Request {
    let file = if uploaded {
        json!({ "N": -1001, "E": 1, "idFichier": file_id, "TAF": { "N": homework_id } })
    } else {
        json!({ "E": 3, "TAF": { "N": homework_id } })
    };
    Request::new(
        "SaisieTAFARendreEleve",
        onglet::CAHIER_DE_TEXTE,
        json!({ "listeFichiers": [file] }),
    )
}

// ---------------------------------------------------------------------------
// Grades
// ---------------------------------------------------------------------------

/// `DernieresNotes` for one period, sent as the period list of the grades
/// tab gives it ([`periods_for_tab`]): the tab's genre, not the one
/// `FonctionParametres` lists, which differs on recent instances.
pub fn grades(period: &PeriodRef) -> Request {
    Request::new(
        "DernieresNotes",
        onglet::NOTES,
        json!({ "Periode": period.tab_element() }),
    )
}

/// `PageReleve`: the term report of the current member for one period, with
/// the period genre the grades tab uses.
pub fn grades_report(user_params: &Value, period: &PeriodRef) -> Request {
    let eleve = json!({ "N": member(user_params)["N"] });
    Request::new(
        "PageReleve",
        onglet::RELEVE,
        json!({ "eleve": eleve, "periode": period.tab_element() }),
    )
}

/// `ListePeriodes`: the periods of a class (`{"N", "L"}` element). Reserved
/// to accounts that manage the class.
pub fn periods(class: &Value) -> Request {
    Request::new(
        "ListePeriodes",
        onglet::NOTES,
        json!({ "ressource": element(class) }),
    )
}

/// `ListeServices`: the subjects of a class for one period. Reserved to
/// accounts that manage the class.
pub fn services(class: &Value, period: &PeriodRef) -> Request {
    Request::new(
        "ListeServices",
        onglet::NOTES,
        json!({ "Professeur": {}, "Ressource": element(class), "Periode": period.element() }),
    )
}

/// `MethodeCalculMoyenne`: the formula behind an average. `service` is the
/// subject element (`{"N"}`); `None` for the general average.
pub fn average_formula(
    user_params: &Value,
    period: &PeriodRef,
    service: Option<&Value>,
) -> Request {
    let classe = class_of(user_params);
    Request::new(
        "MethodeCalculMoyenne",
        onglet::NOTES,
        json!({
            "eleve": { "N": member(user_params)["N"] },
            "classe": { "N": classe.get("N").cloned().unwrap_or(Value::Null) },
            "service": { "N": service.and_then(|s| s.get("N")).cloned().unwrap_or(Value::Null) },
            "pourMoyenneNette": true,
            "moyenneTrimestrielle": true,
            "periode": period.element(),
            "calendrier": Value::Null,
        }),
    )
}

/// `ListeAppreciations`: the report comments of a student. Reserved to
/// accounts that manage the student.
pub fn appreciations(period: &PeriodRef, student: &Value) -> Request {
    Request::new(
        "ListeAppreciations",
        onglet::NOTES,
        json!({ "periode": period.element(), "eleve": element(student) }),
    )
}

// ---------------------------------------------------------------------------
// Reports
// ---------------------------------------------------------------------------

/// Layout options of the report PDFs, as the official client sends them.
/// The demonstration instance refuses a `GenerationPDF` whose options are
/// an empty object: the refusal comes inside the signature block (seen on
/// 2026-12-05).
pub fn report_options() -> Value {
    json!({
        "adapterHauteurService": false,
        "portrait": true,
        "taillePolice": 6.5,
        "taillePoliceMin": 5,
        "taillePolicePied": 6.5,
        "taillePolicePiedMin": 5,
        "hauteurServiceMin": 10,
        "hauteurServiceMax": 15,
        "piedMonobloc": true,
        "gererRectoVerso": false,
        "desEleves": false,
    })
}

/// `PageBulletins`: the term report of one period. The period needs the
/// genre of the tabs, which [`PeriodRef::tab_element`] provides.
pub fn report(period: &PeriodRef) -> Request {
    Request::new(
        "PageBulletins",
        onglet::BULLETINS,
        json!({ "eleve": {}, "classe": {}, "periode": period.tab_element() }),
    )
}

/// `BulletinCompetences`: the competence report of one period.
pub fn report_competences(user_params: &Value, period: &PeriodRef) -> Request {
    Request::new(
        "BulletinCompetences",
        onglet::BILAN_COMPETENCES,
        json!({
            "classe": class_of(user_params),
            "periode": period.tab_element(),
            "eleve": member(user_params),
        }),
    )
}

fn pdf(genre: i64, onglet: u32, period: &PeriodRef, options: Value) -> Request {
    Request::new(
        "GenerationPDF",
        onglet,
        json!({
            "genreGenerationPDF": genre,
            "periode": period.tab_element(),
            "avecCodeCompetences": false,
            "options": options,
        }),
    )
}

/// `GenerationPDF` of the term report. The answer holds an `url` to download
/// with [`crate::session::Session::download`].
pub fn report_pdf(period: &PeriodRef) -> Request {
    pdf(2, onglet::BULLETINS, period, report_options())
}

/// `GenerationPDF` of the grades report.
pub fn grades_report_pdf(period: &PeriodRef) -> Request {
    let mut options = report_options();
    options["avecPolices"] = Value::Bool(true);
    options["libelleGroupePolices"] = Value::String(String::new());
    pdf(1, onglet::RELEVE, period, options)
}

/// `GenerationPDF` of the competence report.
pub fn competences_report_pdf(period: &PeriodRef) -> Request {
    let mut options = report_options();
    options["avecGraphe"] = Value::Bool(false);
    pdf(17, onglet::BILAN_COMPETENCES, period, options)
}

// ---------------------------------------------------------------------------
// Evaluations
// ---------------------------------------------------------------------------

/// `DernieresEvaluations` for one period, with the genre of the evaluations
/// tab's period list.
pub fn evaluations(period: &PeriodRef) -> Request {
    Request::new(
        "DernieresEvaluations",
        onglet::EVALUATIONS,
        json!({ "periode": period.tab_element() }),
    )
}

/// `DetailEvaluationsCompetences`: the evaluations behind one line of the
/// competence report. `relations` are the `relationsESI` elements of that
/// line.
pub fn evaluation_details(user_params: &Value, period: &PeriodRef, relations: &[Value]) -> Request {
    Request::new(
        "DetailEvaluationsCompetences",
        onglet::BILAN_COMPETENCES,
        json!({
            "eleve": member(user_params),
            "periode": period.tab_element(),
            "relationsESI": relations.iter().map(element).collect::<Vec<_>>(),
            "resultatSansLigneDeCumul": false,
            "avecEdition": false,
        }),
    )
}

/// `DetailEvaluationsCompetences` for one competency pillar on a report.
pub fn evaluation_details_for_pillar(
    user_params: &Value,
    period: &PeriodRef,
    pillar: &Value,
) -> Request {
    Request::new(
        "DetailEvaluationsCompetences",
        onglet::BILAN_COMPETENCES,
        json!({
            "eleve": member(user_params),
            "periode": period.tab_element(),
            "pilier": element(pillar),
            "resultatSansLigneDeCumul": false,
            "avecEdition": false,
        }),
    )
}

/// `ListePaliers`: the cycles of the competence framework. Reserved to
/// accounts that manage the student.
pub fn pillars(period: &PeriodRef, student: &Value) -> Request {
    Request::new(
        "ListePaliers",
        onglet::EVALUATIONS,
        json!({ "periode": period.element(), "eleve": element(student) }),
    )
}

/// `ListeTousPiliersDeCompetence`: every competence domain of the framework.
/// Reserved to accounts that manage the student.
pub fn all_pillars(period: &PeriodRef, student: &Value, pillar: &Value) -> Request {
    Request::new(
        "ListeTousPiliersDeCompetence",
        onglet::EVALUATIONS,
        json!({ "palier": element(pillar), "periode": period.element(), "eleve": element(student) }),
    )
}

/// `ListeTousLesThemes`: the themes a subject can attach to a lesson.
pub fn themes() -> Request {
    Request::new("ListeTousLesThemes", onglet::EVALUATIONS, json!({}))
}

// ---------------------------------------------------------------------------
// Presence
// ---------------------------------------------------------------------------

/// `PagePresence`: absences, delays, punishments and exclusions of one
/// period, between its dates. The period carries the genre of the attendance
/// tab's period list.
pub fn presence(period: &PeriodRef) -> Request {
    Request::new(
        "PagePresence",
        onglet::ABSENCES,
        json!({
            "DateDebut": typed::day(period.start),
            "DateFin": typed::day(period.end),
            "periode": period.tab_element(),
        }),
    )
}

/// `PagePresence` between two days, with the period element of the caller's
/// choice (the "whole year" entry of the presence tab, for instance).
pub fn presence_between(from: NaiveDate, to: NaiveDate, period: &Value) -> Request {
    Request::new(
        "PagePresence",
        onglet::ABSENCES,
        json!({ "DateDebut": typed::day(from), "DateFin": typed::day(to), "periode": element(period) }),
    )
}

/// `ListeConvocationsEleve`: the meetings the school called the student to.
pub fn convocations(student: &Value) -> Request {
    Request::new(
        "ListeConvocationsEleve",
        onglet::ABSENCES,
        json!({ "eleve": element(student) }),
    )
}

// ---------------------------------------------------------------------------
// Messaging
// ---------------------------------------------------------------------------

/// `ListeMessagerie`: discussion list.
pub fn discussions(unread_only: bool) -> Request {
    Request::new(
        "ListeMessagerie",
        onglet::MESSAGERIE,
        json!({ "avecMessage": true, "avecLu": !unread_only }),
    )
}

/// Messages the client asks for at a time.
pub const MESSAGES_PAGE: i64 = 20;

fn possessions(discussion: &Value) -> Value {
    Value::Array(
        typed::list_items(
            discussion
                .get("listePossessionsMessages")
                .unwrap_or(&Value::Null),
        )
        .iter()
        .map(element)
        .collect(),
    )
}

/// `ListeMessages`: the messages of a discussion (an item of
/// `ListeMessagerie.listeMessagerie`). `mark_read` tells the server to count
/// the discussion as read.
pub fn messages(discussion: &Value, mark_read: bool) -> Request {
    let mut data = json!({
        "marquerCommeLu": mark_read,
        "estNonPossede": discussion.get("estNonPossede").and_then(Value::as_bool).unwrap_or(false),
        "listePossessionsMessages": possessions(discussion),
        "nbMessagesVus": MESSAGES_PAGE,
    });
    if discussion.get("estUneDiscussion").and_then(Value::as_bool) == Some(true)
        && discussion
            .get("profondeur")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            > 0
    {
        data["estSousDiscussion"] = Value::Bool(true);
    }
    Request::new("ListeMessages", onglet::MESSAGERIE, data)
}

/// `SaisieMessage`: sends a new message. `recipients` are elements
/// `{"N", "G", "L"}` from [`recipients`]; `in_reply_to` is the
/// `messagePourReponse` of a `ListeMessages` answer when answering.
pub fn send_message(
    subject: &str,
    content: &str,
    recipients: &[Value],
    in_reply_to: Option<&Value>,
) -> Request {
    Request::new(
        "SaisieMessage",
        onglet::MESSAGERIE,
        json!({
            "bouton": Value::Null,
            "estCreationCarnetLiaison": false,
            "estCreationDossierDecrochage": false,
            "estCreationRechercheDeStage": false,
            "messagePourReponse": in_reply_to.map(element).unwrap_or(Value::Null),
            "objet": subject,
            "contenu": content,
            "listeDestinataires": recipients.iter().map(element).collect::<Vec<_>>(),
        }),
    )
}

/// `SaisieMessage`: saves a draft instead of sending it.
pub fn save_draft(subject: &str, content: &str, recipients: &[Value]) -> Request {
    Request::new(
        "SaisieMessage",
        onglet::MESSAGERIE,
        json!({
            "commande": "brouillon",
            "objet": subject,
            "contenu": content,
            "listeDestinataires": recipients.iter().map(element).collect::<Vec<_>>(),
        }),
    )
}

fn possession_command(command: &str, discussion: &Value, extra: Value) -> Request {
    let mut data =
        json!({ "commande": command, "listePossessionsMessages": possessions(discussion) });
    for (key, value) in extra.as_object().into_iter().flatten() {
        data[key] = value.clone();
    }
    Request::new("SaisieMessage", onglet::MESSAGERIE, data)
}

/// `SaisieMessage`: marks a discussion read or unread.
pub fn set_discussion_read(discussion: &Value, read: bool) -> Request {
    possession_command("pourLu", discussion, json!({ "lu": read }))
}

/// `SaisieMessage`: moves a discussion to or from the archive.
pub fn set_discussion_archived(discussion: &Value, archived: bool) -> Request {
    possession_command("archive", discussion, json!({ "archiver": archived }))
}

/// `SaisieMessage`: moves a discussion to the bin.
pub fn delete_discussion(discussion: &Value) -> Request {
    possession_command("corbeille", discussion, json!({}))
}

/// `SaisieMessage`: restores a discussion from the bin.
pub fn restore_discussion(discussion: &Value) -> Request {
    possession_command("restauration", discussion, json!({}))
}

/// Kinds of message recipients, the `G` of the element asked for.
pub mod recipient_kind {
    /// Teachers.
    pub const TEACHERS: i64 = 3;
    /// Other staff of the school.
    pub const STAFF: i64 = 34;
}

/// `ListeRessourcesPourCommunication`: the people one can write to of one
/// kind ([`recipient_kind`]).
pub fn recipients(kind: i64) -> Request {
    Request::new(
        "ListeRessourcesPourCommunication",
        onglet::MESSAGERIE,
        json!({ "onglet": { "N": 0, "G": kind } }),
    )
}

/// `PreferenceMessagerie`: the hours and days during which messaging is
/// cut off, and the automatic reply.
pub fn messagerie_preferences() -> Request {
    Request::new("PreferenceMessagerie", onglet::MESSAGERIE, json!({}))
}

/// `SaisiePreferenceMessagerie`: changes one of these preferences. `genre`
/// names the field (`heureAvant`, `heureApres`, `uniquementParentEleve`,
/// `messageAuto`, `jour`, `jourFerie`) and `value` its new value.
pub fn set_messagerie_preference(genre: &str, value: Value) -> Request {
    Request::new(
        "SaisiePreferenceMessagerie",
        onglet::MESSAGERIE,
        json!({ "genre": genre, "val": value }),
    )
}

/// `SaisieEtiquetteMessage`: creates a label. `color` is a CSS colour.
pub fn create_label(name: &str, abbreviation: &str, color: &str) -> Request {
    Request::new(
        "SaisieEtiquetteMessage",
        onglet::MESSAGERIE,
        json!({ "commande": "creation", "libelle": name, "abr": abbreviation, "couleur": color }),
    )
}

/// `SaisieEtiquetteMessage`: renames or recolours a label (an item of
/// `ListeMessagerie.listeEtiquettes`).
pub fn update_label(label: &Value, name: &str, abbreviation: &str, color: &str) -> Request {
    Request::new(
        "SaisieEtiquetteMessage",
        onglet::MESSAGERIE,
        json!({ "commande": "modifier", "libelle": name, "abr": abbreviation, "couleur": color, "etiquette": element(label) }),
    )
}

/// `SaisieEtiquetteMessage`: deletes a label.
pub fn delete_label(label: &Value) -> Request {
    Request::new(
        "SaisieEtiquetteMessage",
        onglet::MESSAGERIE,
        json!({ "commande": "suppression", "etiquette": element(label) }),
    )
}

// ---------------------------------------------------------------------------
// News and surveys
// ---------------------------------------------------------------------------

/// `PageActualites`: news and surveys of every display mode.
pub fn news() -> Request {
    Request::new(
        "PageActualites",
        onglet::ACTUALITES,
        json!({ "genreRequeteActualite": 0, "modesAffActus": typed::ensemble(&[0, 1, 2, 3]) }),
    )
}

/// `PageActualites` for the news the account receives only.
pub fn received_news() -> Request {
    Request::new(
        "PageActualites",
        onglet::ACTUALITES,
        json!({ "genreRequeteActualite": 0, "modesAffActus": typed::ensemble(&[0]) }),
    )
}

/// `PageActualites`: the details of one news item (an item of a
/// `listeActualites` list), including the questions of a survey. `mode` is
/// the `G` of the `listeModesAff` entry it came from.
pub fn news_detail(mode: i64, actualite: &Value) -> Request {
    Request::new(
        "PageActualites",
        onglet::ACTUALITES,
        json!({ "genreRequeteActualite": 1, "modeAffActu": mode, "actualite": actualite.clone() }),
    )
}

/// `InfosDynamiquesMarquerLu`: stops showing the startup messages whose ids
/// are given.
pub fn mark_dynamic_infos_read(ids: &[&str]) -> Request {
    Request::new(
        "InfosDynamiquesMarquerLu",
        onglet::ACCUEIL,
        json!({ "tab": ids }),
    )
}

// ---------------------------------------------------------------------------
// Notifications
// ---------------------------------------------------------------------------

/// What to do with a notification of the notification centre
/// (`Signature.notifications` of the answers).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NotificationAction {
    /// The user opened what the notification points to.
    pub opened: bool,
    /// The user pressed the notification's own button.
    pub button_pressed: bool,
}

/// `CentraleNotifications`: records what the user did with a notification,
/// which dismisses it.
pub fn notification_action(id_notif: &str, action: NotificationAction) -> Request {
    let mut data = json!({ "estSaisie": true, "idNotif": id_notif });
    if action.button_pressed {
        data["onBtnClick"] = Value::Bool(true);
    }
    if action.opened {
        data["onNotifClick"] = Value::Bool(true);
    }
    Request::new("CentraleNotifications", onglet::ACCUEIL, data)
}

// ---------------------------------------------------------------------------
// Menus, staff, personal page
// ---------------------------------------------------------------------------

/// `PageMenus` for the week containing `monday` (`dd/mm/yyyy`).
pub fn menus(monday: &str) -> Request {
    Request::new(
        "PageMenus",
        onglet::MENUS,
        json!({ "date": typed::value(typed::DATETIME, format!("{monday} 0:0:0")) }),
    )
}

/// `PageMenus` for the week that contains `date`.
pub fn menus_on(date: NaiveDate) -> Request {
    Request::new(
        "PageMenus",
        onglet::MENUS,
        json!({ "date": typed::date(date) }),
    )
}

/// `PageEquipePedagogique`: teachers and staff.
pub fn teaching_staff() -> Request {
    Request::new(
        "PageEquipePedagogique",
        onglet::EQUIPE_PEDAGOGIQUE,
        json!({}),
    )
}

/// `PageEquipePedagogique` of the current student: the teachers and staff of
/// their class, with the student context the official page supplies.
pub fn teaching_staff_for(user_params: &Value) -> Request {
    let mut data = json!({ "eleve": member(user_params) });
    if let Some(numero) = class_of(user_params).get("N") {
        data["classe"] = json!({ "N": numero });
    }
    Request::new("PageEquipePedagogique", onglet::EQUIPE_PEDAGOGIQUE, data)
}

/// `PageEquipePedagogique` of a class (`{"N", "L"}` element) for accounts
/// that manage several.
pub fn teaching_staff_of(class: &Value) -> Request {
    Request::new(
        "PageEquipePedagogique",
        onglet::EQUIPE_PEDAGOGIQUE,
        json!({ "classe": element(class) }),
    )
}

/// `PageInfosPerso`: address, contact details and the calendar exports.
pub fn personal_info() -> Request {
    Request::new("PageInfosPerso", onglet::INFOS_PERSO, json!({}))
}

/// `SaisieParametresiCal`: chooses what the personal calendar exports
/// contain. Only the fields that are `Some` change.
pub fn set_calendar_exports(
    export_timetable: Option<bool>,
    export_agenda: Option<bool>,
    own_events_only: Option<bool>,
) -> Request {
    let mut data = json!({});
    if let Some(value) = export_timetable {
        data["exportEDT"] = Value::Bool(value);
    }
    if let Some(value) = export_agenda {
        data["exportAgenda"] = Value::Bool(value);
    }
    if let Some(value) = own_events_only {
        data["exportUniquementMesEvenementsAgenda"] = Value::Bool(value);
    }
    Request::new("SaisieParametresiCal", onglet::INFOS_PERSO, data)
}

/// Kinds of calendar exports, the `G` of an `iCal.liste` entry.
pub mod calendar_kind {
    /// The timetable.
    pub const TIMETABLE: i64 = 0;
    /// The agenda.
    pub const AGENDA: i64 = 1;
    /// A personal selection.
    pub const PERSONAL: i64 = 2;
}

/// Lower-case ASCII form of a label, as the client builds file names: the
/// label lower-cased without accents and without characters outside
/// `a-z0-9`.
pub fn file_stem(label: &str) -> String {
    fn unaccent(c: char) -> char {
        match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'æ' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            'đ' | 'ð' => 'd',
            'ł' => 'l',
            other => other,
        }
    }
    label
        .chars()
        .flat_map(char::to_lowercase)
        .map(unaccent)
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        .collect()
}

/// URL of one of the personal calendar exports (`iCal.liste` of a
/// `PageInfosPerso` answer), to open in a calendar application. `root` is
/// the HTTPS instance root. The returned subscription URL contains a private
/// token. `None` when the entry is not a personal link or the root is invalid.
pub fn calendar_url(
    root: &str,
    params: &InstanceParams,
    personal_info: &Value,
    index: usize,
) -> Option<String> {
    let mut root = url::Url::parse(root).ok()?;
    crate::transport::validate_http_url(&root, false).ok()?;
    if root.query().is_some() || root.fragment().is_some() {
        return None;
    }
    if !root.path().ends_with('/') {
        root.path_segments_mut().ok()?.push("");
    }
    let entry = typed::list_items(personal_info.pointer("/iCal/liste").unwrap_or(&Value::Null))
        .get(index)?;
    let token = entry
        .get("paramICal")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())?;
    let label = entry.get("L").and_then(Value::as_str).unwrap_or_default();
    let kind = entry
        .get("G")
        .and_then(Value::as_i64)
        .unwrap_or(calendar_kind::PERSONAL);
    let name = match kind {
        calendar_kind::AGENDA => "Agenda".to_owned(),
        calendar_kind::TIMETABLE => format!("Edt_{}", file_stem(label)),
        _ => file_stem(label),
    };
    let mut url = root.join(&format!("ical/{name}.ics")).ok()?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("icalsecurise", token);
        query.append_pair("version", params.version.as_deref().unwrap_or_default());
        if let Some(extra) = entry.get("paramSuppl").and_then(Value::as_str) {
            query.append_pair("param", extra);
        }
    }
    Some(url.into())
}

/// `FicheEleve`: identity, schooling and responsibles of a student. Reserved
/// to accounts with the right to see them.
pub fn student_record(student: &Value) -> Request {
    Request::new(
        "FicheEleve",
        onglet::INFOS_PERSO,
        json!({ "Eleve": element(student), "AvecEleve": true, "AvecResponsables": true, "AvecAutresContacts": true }),
    )
}

/// `PageAgenda`: the events of one week.
pub fn agenda(week: i64, with_past: bool, own_events_only: bool) -> Request {
    Request::new(
        "PageAgenda",
        onglet::AGENDA,
        json!({
            "NumeroSemaine": week,
            "avecEventsPasses": with_past,
            "listeFamillesFiltre": Value::Null,
            "uniquementMesEvenements": own_events_only,
            "avecRdvPartages": true,
            "AvecListeClasses": true,
        }),
    )
}

/// `RDV`: the appointments with the school, past ones included or not.
pub fn appointments(with_past: bool) -> Request {
    Request::new(
        "RDV",
        284,
        json!({ "type": "rdvcr_RDV", "avecRdvPasses": with_past }),
    )
}

// ---------------------------------------------------------------------------
// Stages, forum, QCM, kiosk, media centre, documents (overview)
// ---------------------------------------------------------------------------

/// `ListeOffresStages`: the companies offering internships.
pub fn internship_offers() -> Request {
    Request::new("ListeOffresStages", 101, Value::Null)
}

/// `ListeRechercheDeStage`: the internship search campaigns the account takes part in.
pub fn internship_campaigns() -> Request {
    Request::new("ListeRechercheDeStage", 288, Value::Null)
}

/// `ListeEtapesDemarcheRechercheDeStage`: the steps of an internship
/// search. `campaign` and `session` are elements of a
/// `ListeRechercheDeStage` answer.
pub fn internship_steps(campaign: &Value, session: &Value) -> Request {
    Request::new(
        "ListeEtapesDemarcheRechercheDeStage",
        288,
        json!({ "action": element(campaign), "session": element(session) }),
    )
}

/// `ForumPedagogique`: the subject forums of the student's classes.
pub fn forum() -> Request {
    Request::new("ForumPedagogique", 275, json!({"type": "fpcr_Sujets"}))
}

/// `ForumPedagogique`: opens one subject forum and returns its posts.
pub fn forum_posts(topic: Value) -> Request {
    Request::new(
        "ForumPedagogique",
        275,
        json!({
            "type": "fpcr_Posts",
            "sujet": topic,
            "avecSujet": true,
            "modeVisuMembre": true,
            "uniquementModeration": false,
        }),
    )
}

/// `listeQCMCumuls`: the multiple-choice question exercises of the student.
pub fn quizzes() -> Request {
    Request::general("listeQCMCumuls", json!({}))
}

/// `ListeQCMQuestions`: reviews the selected question in a quiz execution.
pub fn quiz_questions(
    execution: Value,
    item: &Value,
    question_index: i64,
    initializing: bool,
) -> crate::Result<Request> {
    let item = element(item);
    if !valid_reference(&execution) || !valid_reference(&item["N"]) {
        return Err(crate::Error::Protocol(
            "quiz review requires an execution and item reference".into(),
        ));
    }
    Ok(Request::new(
        "ListeQCMQuestions",
        87,
        json!({
            "action": "get",
            "indiceQuestion": question_index,
            "numeroExecution": execution,
            "element": item,
            "pourInitialisation": initializing,
        }),
    ))
}

/// `listeRessourceKiosque`: the home page's kiosk basket.
pub fn kiosk_resources() -> Request {
    Request::new(
        "listeRessourceKiosque",
        onglet::ACCUEIL,
        json!({ "genresApi": typed::ensemble(&[]) }),
    )
}

/// `listeManuelsRessourcesGranulaires`: the chapters of the digital manuals.
pub fn manual_chapters() -> Request {
    Request::new(
        "listeManuelsRessourcesGranulaires",
        250,
        json!({ "genresApi": typed::ensemble(&[]) }),
    )
}

/// `ManuelsNumeriques`: the digital manuals the account can open.
pub fn manuals() -> Request {
    Request::new("ManuelsNumeriques", 250, Value::Null)
}

/// `MediaCentre`: the student's media centre resources.
pub fn media_centre() -> Request {
    Request::new("MediaCentre", 289, Value::Null)
}

/// `Casier`: the document inbox overview.
pub fn locker() -> Request {
    Request::new("Casier", 148, json!({ "genreRequeteCasier": 0 }))
}

/// `URLSignataire`: creates a signing link for the selected inbox signatory.
pub fn signatory_link(signatory: &Value) -> crate::Result<Request> {
    signature_link("signataire", signatory, 0)
}

/// `URLSignataire`: requests the link for viewing a signed inbox document.
pub fn view_signed_document(document: &Value) -> crate::Result<Request> {
    signature_link("document", document, 1)
}

fn signature_link(field: &str, reference: &Value, action: i64) -> crate::Result<Request> {
    let reference = &typed::untyped(reference)["N"];
    if !valid_reference(reference) {
        return Err(crate::Error::Protocol(
            "document link requires a current reference".into(),
        ));
    }
    Ok(Request::new(
        "URLSignataire",
        148,
        json!({ "typeAction": action, field: { "N": reference } }),
    ))
}

fn valid_reference(value: &Value) -> bool {
    value.is_i64() || value.as_str().is_some_and(|text| !text.is_empty())
}

redacted_debug!(SurveyAnswer);

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Datelike, Timelike};

    fn data(request: &Request) -> Value {
        request.data.clone()
    }

    fn user_params() -> Value {
        json!({
            "ressource": {
                "N": "46#abc", "G": 4, "L": "ÉLÈVE Test", "classeDEleve": { "N": "23#cls", "L": "3A" },
                "listeRessources": { "_T": 24, "V": [ { "N": "46#kid", "G": 4, "L": "Enfant" } ] },
                "listeOngletsPourPeriodes": { "_T": 24, "V": [
                    { "G": 198, "listePeriodes": { "_T": 24, "V": [ { "N": "105#t1", "G": 2, "L": "Trimestre 1" } ] },
                      "periodeParDefaut": { "_T": 24, "V": { "N": "105#t1", "G": 2, "L": "Trimestre 1" } } },
                    { "G": 19, "listePeriodes": { "_T": 24, "V": [ { "G": 1, "L": "Année" }, { "N": "105#t1", "G": 2, "L": "Trimestre 1" } ] } }
                ] }
            },
            "listeOnglets": [ { "G": 7 }, { "G": 61, "Onglet": [ { "G": 89 }, { "G": 88 } ] }, { "G": 3, "Onglet": [ { "G": 198 } ] } ],
            "listeOngletsInvisibles": [227],
            "listeOngletsNotification": [131, 8],
            "parametresUtilisateur": { "EDT": { "afficherCoursAnnules": true } }
        })
    }

    fn period() -> PeriodRef {
        PeriodRef {
            id: 0,
            raw_id: Some("105#t1".into()),
            name: "Trimestre 1".into(),
            start: NaiveDate::from_ymd_opt(2026, 8, 31).unwrap(),
            end: NaiveDate::from_ymd_opt(2026, 11, 22).unwrap(),
            genre: Some(1),
            tab_genre: Some(2),
        }
    }

    #[test]
    fn typed_values_match_the_wire_format() {
        let day = NaiveDate::from_ymd_opt(2026, 9, 5).unwrap();
        assert_eq!(typed::date(day), json!({"_T": 7, "V": "05/09/2026 0:0:0"}));
        assert_eq!(typed::day(day), json!({"_T": 7, "V": "05/09/2026"}));
        let moment = NaiveDate::from_ymd_opt(2026, 12, 4)
            .unwrap()
            .and_hms_opt(22, 27, 20)
            .unwrap();
        assert_eq!(
            typed::datetime(moment),
            json!({"_T": 7, "V": "04/12/2026 22:27:20"})
        );
        assert_eq!(typed::domaine(1, 40), json!({"_T": 8, "V": "[1..40]"}));
        assert_eq!(typed::domaine(3, 3), json!({"_T": 8, "V": "[3]"}));
        assert_eq!(
            typed::ensemble(&[0, 1, 2, 3]),
            json!({"_T": 26, "V": "[0..3]"})
        );
        assert_eq!(typed::ensemble(&[0]), json!({"_T": 26, "V": "[0]"}));
        assert_eq!(
            typed::ensemble(&[7, 3, 1, 2, 3]),
            json!({"_T": 26, "V": "[1..3,7]"})
        );
        assert_eq!(typed::ensemble(&[]), json!({"_T": 26, "V": "[]"}));
        assert_eq!(typed::range(1, 1), "[1]");
        assert_eq!(
            typed::text(&json!({"_T": 7, "V": "31/08/2026"})),
            Some("31/08/2026")
        );
        assert_eq!(typed::text(&json!(12)), None);
        assert_eq!(typed::text(&json!(true)), None);
        assert_eq!(typed::untyped(&json!({"_T": 24, "V": [1]})), &json!([1]));
        assert_eq!(typed::untyped(&json!({"V": "x"})), &json!({"V": "x"}));
        assert_eq!(typed::list_items(&json!({"_T": 24, "V": [1, 2]})).len(), 2);
        assert_eq!(typed::list_items(&json!([1])).len(), 1);
        assert!(typed::list_items(&Value::Null).is_empty());
        assert!(typed::list_items(&json!({"_T": 24, "V": "x"})).is_empty());
    }

    #[test]
    fn typed_dates_read_every_form_the_instance_writes() {
        let day = NaiveDate::from_ymd_opt(2026, 8, 31).unwrap();
        assert_eq!(typed::parse_date("31/08/2026"), Some(day));
        assert_eq!(typed::parse_date("31/08/2026 0:0:0"), Some(day));
        assert_eq!(
            typed::parse_date(" 1/9/2026 "),
            NaiveDate::from_ymd_opt(2026, 9, 1)
        );
        assert_eq!(typed::parse_date("2026-08-31"), None);
        assert_eq!(typed::parse_date("31/13/2026"), None);
        assert_eq!(
            typed::parse_datetime("31/08/2026"),
            Some(day.and_hms_opt(0, 0, 0).unwrap())
        );
        assert_eq!(
            typed::parse_datetime("04/12/2026 22:27:20"),
            NaiveDate::from_ymd_opt(2026, 12, 4)
                .unwrap()
                .and_hms_opt(22, 27, 20)
        );
        assert_eq!(
            typed::parse_datetime("21/09/2026 18:00:00").map(|d| d.hour()),
            Some(18)
        );
        assert_eq!(typed::parse_datetime("04/12/2026 22:27"), None);
    }

    #[test]
    fn period_elements_carry_both_genres() {
        let period = period();
        assert_eq!(period.id_value(), json!("105#t1"));
        assert_eq!(
            period.element(),
            json!({"N": "105#t1", "L": "Trimestre 1", "G": 1})
        );
        assert_eq!(
            period.tab_element(),
            json!({"N": "105#t1", "L": "Trimestre 1", "G": 2})
        );
        let numeric = PeriodRef {
            id: 7,
            raw_id: None,
            genre: None,
            tab_genre: None,
            ..period.clone()
        };
        assert_eq!(numeric.element(), json!({"N": 7, "L": "Trimestre 1"}));
        assert_eq!(numeric.tab_element(), json!({"N": 7, "L": "Trimestre 1"}));
    }

    #[test]
    fn instance_params_reads_fonction_parametres() {
        let data = json!({
            "identifiantNav": "IDNAV",
            "DateServeurHttp": {"_T": 7, "V": "04/12/2026 22:27:20"},
            "DateDemo": {"_T": 7, "V": "21/09/2026 18:00:00"},
            "General": {
                "PremierLundi": {"_T": 7, "V": "31/08/2026"},
                "PremiereDate": {"_T": 7, "V": "31/08/2026"},
                "DerniereDate": {"_T": 7, "V": "29/08/2027"},
                "versionPN": "2026.2.9",
                "ListePeriodes": [
                    { "L": "Trimestre 1", "N": "105#a", "G": 1, "dateDebut": {"_T": 7, "V": "31/08/2026"}, "dateFin": {"_T": 7, "V": "22/11/2026"} },
                    { "L": "Old", "N": 4, "G": 2, "dateDebut": {"_T": 7, "V": "31/08/2026"}, "dateFin": {"_T": 7, "V": "17/01/2027"} },
                    { "L": "broken", "N": "105#x" }
                ]
            }
        });
        let params = InstanceParams::from_fonction_parametres(&data).unwrap();
        assert_eq!(params.identifiant_nav.as_deref(), Some("IDNAV"));
        assert_eq!(params.version.as_deref(), Some("2026.2.9"));
        assert_eq!(params.first_monday, NaiveDate::from_ymd_opt(2026, 8, 31));
        assert_eq!(params.first_date, params.first_monday);
        assert_eq!(params.last_date, NaiveDate::from_ymd_opt(2027, 8, 29));
        assert_eq!(params.server_date.map(|d| d.hour()), Some(22));
        assert_eq!(params.demo_date.map(|d| d.day()), Some(21));
        assert_eq!(params.periods.len(), 2, "an item without dates is skipped");
        assert_eq!(params.periods[0].raw_id.as_deref(), Some("105#a"));
        assert_eq!(
            (params.periods[1].id, params.periods[1].raw_id.clone()),
            (4, None)
        );
        assert_eq!(
            params.week_of(NaiveDate::from_ymd_opt(2026, 9, 7).unwrap()),
            Some(2)
        );
        assert_eq!(
            params.week_of(NaiveDate::from_ymd_opt(2026, 8, 27).unwrap()),
            Some(1)
        );
        assert_eq!(
            params.week_of(NaiveDate::from_ymd_opt(2026, 8, 20).unwrap()),
            Some(0)
        );
        assert!(params.raw.get("General").is_some());
        let minimal = InstanceParams::from_fonction_parametres(&json!({"General": {}})).unwrap();
        assert!(minimal.periods.is_empty() && minimal.first_monday.is_none());
        assert!(InstanceParams::from_fonction_parametres(&json!({})).is_err());
    }

    #[test]
    fn reads_the_ressource_children_and_tabs() {
        let params = user_params();
        assert_eq!(ressource(&params), params["ressource"]);
        assert_eq!(
            member(&params),
            json!({"N": "46#abc", "G": 4, "L": "ÉLÈVE Test"})
        );
        assert_eq!(class_of(&params), json!({"N": "23#cls", "L": "3A"}));
        assert_eq!(class_of(&json!({})), json!({}));
        assert_eq!(children(&params).len(), 1);
        assert_eq!(
            element(&json!({"_T": 24, "V": {"N": 1, "G": 2, "L": "x", "extra": true}})),
            json!({"N": 1, "G": 2, "L": "x"})
        );
        assert_eq!(element(&json!({"N": 1, "L": null})), json!({"N": 1}));
        assert_eq!(tabs(&params), vec![7, 61, 89, 88, 3, 198]);
        assert!(tab_allowed(&params, 198) && !tab_allowed(&params, 201));
        assert_eq!(tab_tree(&params).len(), 3);
        assert_eq!(notification_tabs(&params), [131, 8]);
        assert_eq!(invisible_tabs(&params), [227]);
        assert_eq!(
            user_preferences(&params),
            &json!({"EDT": {"afficherCoursAnnules": true}})
        );
        assert_eq!(user_preferences(&json!({})), &Value::Null);
        assert_eq!(
            set_user_preferences(json!({"a": 1})).data,
            json!({"parametres": {"a": 1}})
        );
        assert_eq!(
            periods_for_tab(&params, 198),
            vec![json!({"N": "105#t1", "G": 2, "L": "Trimestre 1"})]
        );
        assert_eq!(
            periods_for_tab(&params, 19).len(),
            1,
            "the year entry has no id"
        );
        assert!(periods_for_tab(&params, 201).is_empty());
        assert_eq!(
            default_period_for_tab(&params, 198),
            Some(json!({"N": "105#t1", "G": 2, "L": "Trimestre 1"}))
        );
        assert_eq!(default_period_for_tab(&params, 19), None);
        // A parent's periods hang on the children.
        let parent = json!({"ressource": {"N": "p", "G": 4, "listeRessources": [ {"N": "kid", "listeOngletsPourPeriodes": [ {"G": 198, "listePeriodes": [ {"N": 9, "G": 2, "L": "T"} ]} ]} ]}});
        assert_eq!(
            periods_for_tab(&parent, 198),
            vec![json!({"N": 9, "G": 2, "L": "T"})]
        );
    }

    #[test]
    fn home_and_timetable_payloads() {
        assert_eq!(data(&home()), json!({"avecConseilDeClasse": true}));
        let day = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
        let request = home_on(day, 4);
        assert_eq!(request.function, "PageAccueil");
        assert_eq!(request.onglet, Some(7));
        assert_eq!(
            data(&request)["menuDeLaCantine"],
            json!({"date": {"_T": 7, "V": "21/09/2026 0:0:0"}})
        );
        assert_eq!(data(&request)["incidents"], json!({"numeroSemaine": 4}));
        assert_eq!(data(&request)["EDT"], json!({"date": null}));
        assert_eq!(data(&request)["avecConseilDeClasse"], true);

        let params = user_params();
        let request = timetable(&params, 3);
        assert_eq!(
            (request.function, request.onglet),
            ("PageEmploiDuTemps", Some(16))
        );
        assert_eq!(data(&request)["numeroSemaine"], 3);
        assert_eq!(data(&request)["NumeroSemaine"], 3);
        assert_eq!(data(&request)["ressource"], params["ressource"]);
        assert_eq!(data(&request)["avecDisponibilites"], true);
        let day = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
        let request = timetable_of(&params, day);
        assert_eq!(
            data(&request)["ressource"],
            json!({"N": "46#abc", "G": 4, "L": "ÉLÈVE Test"})
        );
        // The documented daily request: the day alone, under both keys.
        assert_eq!(
            data(&request)["dateDebut"],
            json!({"_T": 7, "V": "05/01/2026"})
        );
        assert_eq!(data(&request)["DateDebut"], data(&request)["dateDebut"]);
        assert_eq!(data(&request)["avecAbsencesEleve"], false);
        assert!(data(&request).get("estEDTAnnuel").is_none());
        assert_eq!(data(&request)["avecDisponibilites"], false);
        assert!(data(&request).get("numeroSemaine").is_none());
        assert_eq!(data(&timetable_resources()), json!({}));
        assert_eq!(
            data(&timetable_presence_domain(&params)),
            json!({"Ressource": {"N": "46#abc", "G": 4, "L": "ÉLÈVE Test"}})
        );
        let notebook = json!({"_T": 24, "V": {"N": "18#cdt", "extra": 1}});
        assert_eq!(
            data(&lesson_contents(&notebook)),
            json!({"cahierDeTextes": {"N": "18#cdt"}})
        );
        assert_eq!(
            data(&homework_contents(&notebook)),
            json!({"cahierDeTextes": {"N": "18#cdt"}, "pourTAF": true})
        );
        let pdf = timetable_pdf(&params, 4);
        assert_eq!((pdf.function, pdf.onglet), ("GenerationPDF", Some(16)));
        assert_eq!(data(&pdf)["domaine"], json!({"_T": 8, "V": "[4]"}));
        assert_eq!(data(&pdf)["options"]["estEDTAnnuel"], true);
    }

    #[test]
    fn homework_payloads() {
        let request = homework(1, 40);
        assert_eq!(
            (request.function, request.onglet),
            ("PageCahierDeTexte", Some(88))
        );
        assert_eq!(
            data(&request),
            json!({"domaine": {"_T": 8, "V": "[1..40]"}})
        );
        assert_eq!(
            homework(3, 3).data,
            json!({"domaine": {"_T": 8, "V": "[3]"}})
        );
        assert_eq!(
            data(&set_homework_done(12, true)),
            json!({"listeTAF": [{"N": 12, "E": 2, "TAFFait": true}]})
        );
        assert_eq!(
            data(&set_homework_done_ref("147#abc", false)),
            json!({"listeTAF": [{"N": "147#abc", "E": 2, "TAFFait": false}]})
        );
        assert_eq!(set_homework_done(1, true).onglet, Some(88));
        // The lesson log reads the same page on its own tab, with the day
        // and the student.
        let log = lesson_log(
            &user_params(),
            NaiveDate::from_ymd_opt(2026, 9, 21).unwrap(),
            1,
            52,
        );
        assert_eq!((log.function, log.onglet), ("PageCahierDeTexte", Some(89)));
        assert_eq!(
            data(&log),
            json!({
                "date": {"_T": 7, "V": "21/09/2026"},
                "domaine": {"_T": 8, "V": "[1..52]"},
                "eleve": {"N": "46#abc", "G": 4, "L": "ÉLÈVE Test"}
            })
        );
        assert_eq!(
            data(&set_homework_file("147#abc", "F1", true)),
            json!({"listeFichiers": [{"N": -1001, "E": 1, "idFichier": "F1", "TAF": {"N": "147#abc"}}]})
        );
        assert_eq!(
            data(&set_homework_file("147#abc", "F1", false)),
            json!({"listeFichiers": [{"E": 3, "TAF": {"N": "147#abc"}}]})
        );
    }

    #[test]
    fn grades_and_reports_payloads() {
        let params = user_params();
        let period = period();
        assert_eq!(
            data(&grades(&period)),
            json!({"Periode": {"N": "105#t1", "L": "Trimestre 1", "G": 2}})
        );
        assert_eq!(grades(&period).onglet, Some(198));
        assert_eq!(
            data(&grades_report(&params, &period)),
            json!({"eleve": {"N": "46#abc"}, "periode": {"N": "105#t1", "L": "Trimestre 1", "G": 2}})
        );
        let class = json!({"N": "23#cls", "L": "3A"});
        assert_eq!(
            data(&periods(&class)),
            json!({"ressource": {"N": "23#cls", "L": "3A"}})
        );
        assert_eq!(
            data(&services(&class, &period)),
            json!({"Professeur": {}, "Ressource": {"N": "23#cls", "L": "3A"}, "Periode": {"N": "105#t1", "L": "Trimestre 1", "G": 1}})
        );
        let request = average_formula(
            &params,
            &period,
            Some(&json!({"N": "131#svc", "L": "Maths"})),
        );
        let formula = data(&request);
        assert_eq!(formula["eleve"], json!({"N": "46#abc"}));
        assert_eq!(formula["classe"], json!({"N": "23#cls"}));
        assert_eq!(formula["service"], json!({"N": "131#svc"}));
        assert_eq!(
            formula["periode"],
            json!({"N": "105#t1", "L": "Trimestre 1", "G": 1})
        );
        assert_eq!(formula["pourMoyenneNette"], true);
        assert_eq!(formula["calendrier"], Value::Null);
        assert_eq!(
            data(&average_formula(&params, &period, None))["service"],
            json!({"N": null})
        );
        let student = json!({"N": "46#abc", "G": 4, "L": "x"});
        assert_eq!(
            data(&appreciations(&period, &student))["eleve"],
            json!({"N": "46#abc", "G": 4, "L": "x"})
        );

        assert_eq!(
            data(&report(&period)),
            json!({"eleve": {}, "classe": {}, "periode": {"N": "105#t1", "L": "Trimestre 1", "G": 2}})
        );
        assert_eq!(report(&period).onglet, Some(13));
        assert_eq!(
            data(&report_competences(&params, &period)),
            json!({"classe": {"N": "23#cls", "L": "3A"}, "periode": {"N": "105#t1", "L": "Trimestre 1", "G": 2}, "eleve": {"N": "46#abc", "G": 4, "L": "ÉLÈVE Test"}})
        );
        let pdf = report_pdf(&period);
        assert_eq!((pdf.function, pdf.onglet), ("GenerationPDF", Some(13)));
        assert_eq!(data(&pdf)["genreGenerationPDF"], 2);
        assert_eq!(data(&pdf)["periode"]["G"], 2);
        // The options of the request the demonstration instance answered,
        // kept in the manifest of the fixtures. An empty object is refused.
        assert_eq!(
            data(&pdf)["options"],
            json!({
                "adapterHauteurService": false,
                "portrait": true,
                "taillePolice": 6.5,
                "taillePoliceMin": 5,
                "taillePolicePied": 6.5,
                "taillePolicePiedMin": 5,
                "hauteurServiceMin": 10,
                "hauteurServiceMax": 15,
                "piedMonobloc": true,
                "gererRectoVerso": false,
                "desEleves": false,
            })
        );
        assert_eq!(data(&grades_report_pdf(&period))["genreGenerationPDF"], 1);
        assert_eq!(grades_report_pdf(&period).onglet, Some(12));
        assert_eq!(
            data(&grades_report_pdf(&period))["options"]["avecPolices"],
            true
        );
        assert_eq!(
            data(&competences_report_pdf(&period))["genreGenerationPDF"],
            17
        );
    }

    #[test]
    fn evaluations_and_presence_payloads() {
        let params = user_params();
        let period = period();
        // The period carries the genre of the tab's own list (2 here), not
        // the one FonctionParametres gives (1).
        assert_eq!(
            data(&evaluations(&period)),
            json!({"periode": {"N": "105#t1", "L": "Trimestre 1", "G": 2}})
        );
        assert_eq!(evaluations(&period).onglet, Some(201));
        let relations = [json!({"N": "119#a"}), json!({"N": "119#b", "G": 9})];
        let request = evaluation_details(&params, &period, &relations);
        let details = data(&request);
        assert_eq!(
            details["relationsESI"],
            json!([{"N": "119#a"}, {"N": "119#b", "G": 9}])
        );
        assert_eq!(
            details["eleve"],
            json!({"N": "46#abc", "G": 4, "L": "ÉLÈVE Test"})
        );
        assert_eq!(details["resultatSansLigneDeCumul"], false);
        let student = json!({"N": "46#abc", "G": 4});
        assert_eq!(
            data(&pillars(&period, &student))["eleve"],
            json!({"N": "46#abc", "G": 4})
        );
        assert_eq!(
            data(&all_pillars(&period, &student, &json!({"N": "100#c"})))["palier"],
            json!({"N": "100#c"})
        );
        assert_eq!(data(&themes()), json!({}));

        let presence_data = data(&presence(&period));
        assert_eq!(
            presence_data["DateDebut"],
            json!({"_T": 7, "V": "31/08/2026"})
        );
        assert_eq!(
            presence_data["DateFin"],
            json!({"_T": 7, "V": "22/11/2026"})
        );
        assert_eq!(
            presence_data["periode"],
            json!({"N": "105#t1", "L": "Trimestre 1", "G": 2})
        );
        assert_eq!(presence(&period).onglet, Some(19));
        let year = json!({"G": 1, "L": "Année"});
        assert_eq!(
            data(&presence_between(period.start, period.end, &year)),
            json!({"DateDebut": {"_T": 7, "V": "31/08/2026"}, "DateFin": {"_T": 7, "V": "22/11/2026"}, "periode": {"G": 1, "L": "Année"}})
        );
        assert_eq!(
            data(&convocations(&student)),
            json!({"eleve": {"N": "46#abc", "G": 4}})
        );
    }

    #[test]
    fn messaging_payloads() {
        assert_eq!(
            data(&discussions(false)),
            json!({"avecMessage": true, "avecLu": true})
        );
        assert_eq!(
            data(&discussions(true)),
            json!({"avecMessage": true, "avecLu": false})
        );
        let discussion = json!({
            "estUneDiscussion": true, "profondeur": 0, "estNonPossede": false,
            "listePossessionsMessages": {"_T": 24, "V": [{"N": "108#a", "G": 3}, {"N": "108#b"}]}
        });
        assert_eq!(
            data(&messages(&discussion, true)),
            json!({"marquerCommeLu": true, "estNonPossede": false, "listePossessionsMessages": [{"N": "108#a", "G": 3}, {"N": "108#b"}], "nbMessagesVus": 20})
        );
        let sub = json!({"estUneDiscussion": true, "profondeur": 1, "listePossessionsMessages": [{"N": "108#c"}]});
        assert_eq!(data(&messages(&sub, false))["estSousDiscussion"], true);
        let to = [json!({"N": "109#p", "G": 3, "L": "Mme X"})];
        let sent = data(&send_message("objet", "contenu", &to, None));
        assert_eq!(sent["objet"], "objet");
        assert_eq!(sent["contenu"], "contenu");
        assert_eq!(
            sent["listeDestinataires"],
            json!([{"N": "109#p", "G": 3, "L": "Mme X"}])
        );
        assert!(sent.get("commande").is_none(), "sending has no command");
        assert_eq!(sent["messagePourReponse"], Value::Null);
        assert_eq!(send_message("a", "b", &to, None).onglet, Some(131));
        let reply = json!({"_T": 24, "V": {"N": "85#m", "G": 0}});
        assert_eq!(
            data(&send_message("a", "b", &to, Some(&reply)))["messagePourReponse"],
            json!({"N": "85#m", "G": 0})
        );
        assert_eq!(data(&save_draft("a", "b", &to))["commande"], "brouillon");
        assert_eq!(
            data(&set_discussion_read(&discussion, true)),
            json!({"commande": "pourLu", "lu": true, "listePossessionsMessages": [{"N": "108#a", "G": 3}, {"N": "108#b"}]})
        );
        assert_eq!(
            data(&set_discussion_archived(&discussion, false))["archiver"],
            false
        );
        assert_eq!(
            data(&delete_discussion(&discussion))["commande"],
            "corbeille"
        );
        assert_eq!(
            data(&restore_discussion(&discussion))["commande"],
            "restauration"
        );
        assert_eq!(
            data(&recipients(recipient_kind::TEACHERS)),
            json!({"onglet": {"N": 0, "G": 3}})
        );
        assert_eq!(data(&recipients(recipient_kind::STAFF))["onglet"]["G"], 34);
        assert_eq!(data(&messagerie_preferences()), json!({}));
        assert_eq!(
            data(&set_messagerie_preference("heureAvant", json!(7))),
            json!({"genre": "heureAvant", "val": 7})
        );
        assert_eq!(
            data(&create_label("Amis", "A", "#123456")),
            json!({"commande": "creation", "libelle": "Amis", "abr": "A", "couleur": "#123456"})
        );
        let label = json!({"N": "51#l", "G": 4, "L": "Brouillons"});
        assert_eq!(
            data(&update_label(&label, "X", "x", "#000000"))["etiquette"],
            json!({"N": "51#l", "G": 4, "L": "Brouillons"})
        );
        assert_eq!(
            data(&delete_label(&label)),
            json!({"commande": "suppression", "etiquette": {"N": "51#l", "G": 4, "L": "Brouillons"}})
        );
    }

    #[test]
    fn news_and_notification_payloads() {
        assert_eq!(
            data(&news()),
            json!({"genreRequeteActualite": 0, "modesAffActus": {"_T": 26, "V": "[0..3]"}})
        );
        assert_eq!(news().onglet, Some(8));
        assert_eq!(
            data(&received_news())["modesAffActus"],
            json!({"_T": 26, "V": "[0]"})
        );
        let item = json!({"N": "70#n", "L": "Sortie", "extra": 1});
        assert_eq!(
            data(&news_detail(0, &item)),
            json!({"genreRequeteActualite": 1, "modeAffActu": 0, "actualite": item})
        );
        assert_eq!(
            data(&mark_dynamic_infos_read(&["a", "b"])),
            json!({"tab": ["a", "b"]})
        );
        assert_eq!(
            data(&notification_action(
                "n1",
                NotificationAction {
                    opened: true,
                    button_pressed: false
                }
            )),
            json!({"estSaisie": true, "idNotif": "n1", "onNotifClick": true})
        );
        assert_eq!(
            data(&notification_action(
                "n1",
                NotificationAction {
                    opened: true,
                    button_pressed: true
                }
            )),
            json!({"estSaisie": true, "idNotif": "n1", "onBtnClick": true, "onNotifClick": true})
        );
    }

    #[test]
    fn survey_payloads_edit_only_the_named_questions() {
        let actualite = json!({
            "N": "70#q", "G": 2, "genrePublic": 1, "public": {"_T": 24, "V": {"N": 3}},
            "listeQuestions": {"_T": 24, "V": [
                {"N": "1#a", "genreReponse": 1, "reponse": {"N": "2#a", "private": "original"}},
                {"N": "1#b", "genreReponse": 3, "reponse": {"valeurReponse": "unchanged"}}
            ]}
        });
        let edits = [(json!("1#a"), SurveyAnswer::Text("oui".into()))];
        let request = answer_survey(&actualite, &edits).unwrap();
        assert_eq!(
            (request.function, request.onglet),
            ("SaisieAccueil", Some(7))
        );
        assert_eq!(
            request.data["listeActualites"][0]["listeQuestions"],
            json!([
                {"N": "1#a", "E": 2, "genreReponse": 1,
                    "reponse": {"N": "2#a", "avecReponse": true, "valeurReponse": "oui"}}
            ])
        );
        assert!(matches!(
            answer_survey(&actualite, &[(json!("stale"), SurveyAnswer::NotAnswered)]),
            Err(crate::Error::StaleReference)
        ));
        let read = mark_news_read(&[actualite]);
        assert_eq!((read.function, read.onglet), ("SaisieActualites", Some(8)));
        assert_eq!(
            read.data["listeActualites"][0],
            json!({
                "N": "70#q", "G": 2, "E": 2, "genrePublic": 1, "public": {"_T": 24, "V": {"N": 3}},
                "lue": true, "saisieActualite": false, "marqueLueSeulement": true
            })
        );
    }

    #[test]
    fn calendar_tokens_and_versions_are_encoded_as_query_values() {
        let private = "a&b=# c+?";
        let params = InstanceParams {
            version: Some("v&1".into()),
            ..Default::default()
        };
        let info = json!({"iCal": {"liste": [{"L": "Personal", "paramICal": private, "paramSuppl": "a+b"}]}});
        let link = calendar_url("https://school.example/pronote", &params, &info, 0).unwrap();
        let url = url::Url::parse(&link).unwrap();
        assert_eq!(url.path(), "/pronote/ical/personal.ics");
        assert_eq!(url.fragment(), None);
        let query = url.query_pairs().into_owned().collect::<Vec<_>>();
        assert_eq!(
            query,
            [
                ("icalsecurise".into(), private.into()),
                ("version".into(), "v&1".into()),
                ("param".into(), "a+b".into())
            ]
        );
        assert!(calendar_url("http://school.example", &params, &info, 0).is_none());
        assert!(calendar_url("https://user:password@school.example", &params, &info, 0).is_none());
    }

    #[test]
    fn personal_page_payloads() {
        assert_eq!(
            data(&menus("21/09/2026")),
            json!({"date": {"_T": 7, "V": "21/09/2026 0:0:0"}})
        );
        assert_eq!(menus("01/01/2026").onglet, Some(10));
        assert_eq!(
            data(&menus_on(NaiveDate::from_ymd_opt(2026, 9, 21).unwrap())),
            data(&menus("21/09/2026"))
        );
        assert_eq!(data(&teaching_staff()), json!({}));
        assert_eq!(teaching_staff().onglet, Some(37));
        assert_eq!(
            data(&teaching_staff_for(&user_params())),
            json!({
                "eleve": {"N": "46#abc", "G": 4, "L": "ÉLÈVE Test"},
                "classe": {"N": "23#cls"}
            })
        );
        assert_eq!(
            data(&teaching_staff_for(
                &json!({"ressource": {"N": "46#x", "G": 4}})
            )),
            json!({ "eleve": {"N": "46#x", "G": 4} })
        );
        assert_eq!(
            data(&teaching_staff_of(&json!({"N": "23#c", "L": "3B"}))),
            json!({"classe": {"N": "23#c", "L": "3B"}})
        );
        assert_eq!(data(&personal_info()), json!({}));
        assert_eq!(personal_info().onglet, Some(49));
        assert_eq!(
            data(&set_calendar_exports(Some(true), None, Some(false))),
            json!({"exportEDT": true, "exportUniquementMesEvenementsAgenda": false})
        );
        assert_eq!(data(&set_calendar_exports(None, None, None)), json!({}));
        let params = InstanceParams {
            version: Some("2026.2.9".into()),
            ..Default::default()
        };
        let infos = json!({"iCal": {"liste": {"_T": 24, "V": [
            { "L": "Mes Informations", "G": 2, "paramICal": "TOKEN", "paramSuppl": "SUP" },
            { "L": "PARENT Élève", "G": 0, "paramICal": "T2" },
            { "L": "Agenda", "G": 1, "P": 1 }
        ]}}});
        assert_eq!(
            calendar_url("https://host/pronote/", &params, &infos, 0).as_deref(),
            Some("https://host/pronote/ical/mesinformations.ics?icalsecurise=TOKEN&version=2026.2.9&param=SUP")
        );
        assert_eq!(
            calendar_url("https://host/pronote", &params, &infos, 1).as_deref(),
            Some("https://host/pronote/ical/Edt_parenteleve.ics?icalsecurise=T2&version=2026.2.9")
        );
        assert!(calendar_url("https://host/pronote/", &params, &infos, 2).is_none());
        assert!(calendar_url("https://host/pronote/", &params, &infos, 5).is_none());
        assert_eq!(file_stem("Élève 3A !"), "eleve3a");
        assert_eq!(file_stem("À l'École !"), "alecole");
        let student = json!({"N": "46#abc", "G": 4, "L": "x"});
        assert_eq!(
            data(&student_record(&student)),
            json!({"Eleve": {"N": "46#abc", "G": 4, "L": "x"}, "AvecEleve": true, "AvecResponsables": true, "AvecAutresContacts": true})
        );
        assert_eq!(
            data(&agenda(4, true, false)),
            json!({"NumeroSemaine": 4, "avecEventsPasses": true, "listeFamillesFiltre": null, "uniquementMesEvenements": false, "avecRdvPartages": true, "AvecListeClasses": true})
        );
        assert_eq!(agenda(4, false, true).onglet, Some(9));
        assert_eq!(
            data(&appointments(true)),
            json!({"type": "rdvcr_RDV", "avecRdvPasses": true})
        );
    }

    #[test]
    fn overview_payloads_match_captured_requests() {
        let captured: Vec<Value> = include_str!("../../../fixtures/requests.jsonl")
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        for request in [
            internship_offers(),
            internship_campaigns(),
            forum(),
            kiosk_resources(),
            manual_chapters(),
            manuals(),
            media_centre(),
            locker(),
        ] {
            let frame = captured
                .iter()
                .find(|frame| frame["function"] == request.function)
                .unwrap();
            assert_eq!(
                json!(request.onglet),
                frame["onglet"],
                "{}",
                request.function
            );
            assert_eq!(request.data, frame["data"], "{}", request.function);
        }
        let steps = internship_steps(&json!({"N": "s", "G": 1}), &json!({"N": "t"}));
        assert_eq!(steps.onglet, Some(288));
        assert_eq!(
            steps.data,
            json!({"action": {"N": "s", "G": 1}, "session": {"N": "t"}})
        );

        let reference = json!({"N": "ref", "unrelated": "omitted"});
        let quiz = quiz_questions(json!("attempt"), &reference, 5, true).unwrap();
        assert_eq!(quiz.onglet, Some(87));
        assert_eq!(
            quiz.data,
            json!({"action": "get", "indiceQuestion": 5, "numeroExecution": "attempt",
            "element": {"N": "ref"}, "pourInitialisation": true})
        );
        assert_eq!(
            signatory_link(&reference).unwrap().data,
            json!({"typeAction": 0, "signataire": {"N": "ref"}})
        );
        assert_eq!(
            view_signed_document(&reference).unwrap().data,
            json!({"typeAction": 1, "document": {"N": "ref"}})
        );
        assert!(signatory_link(&json!({})).is_err());

        let period = period();
        let params = user_params();
        assert_eq!(report_competences(&params, &period).onglet, Some(100));
        assert_eq!(competences_report_pdf(&period).onglet, Some(100));
        assert_eq!(
            evaluation_details_for_pillar(&params, &period, &reference).onglet,
            Some(100)
        );
        assert_eq!(
            evaluation_details(&params, &period, &[reference]).onglet,
            Some(100)
        );
        assert_eq!(
            forum_posts(json!({"N": "topic", "G": 1})).data,
            json!({
                "type": "fpcr_Posts",
                "sujet": {"N": "topic", "G": 1},
                "avecSujet": true,
                "modeVisuMembre": true,
                "uniquementModeration": false
            })
        );
    }
}
