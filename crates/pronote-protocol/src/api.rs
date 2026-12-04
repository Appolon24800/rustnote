//! Request payloads for PRONOTE functions.
//!
//! Each function builds the `data` object of a [`crate::session::Request`].
//! Tab numbers (`onglet`) are those of the mobile élève and parent spaces.

use serde_json::{json, Value};

use crate::session::{PeriodRef, Request};

/// Tab numbers of the élève space, from `ParametresUtilisateur.listeOnglets`
/// on the demonstration instance (2026-12-04).
pub mod onglet {
    pub const ACCUEIL: u32 = 7;
    pub const EMPLOI_DU_TEMPS: u32 = 16;
    pub const CAHIER_DE_TEXTE: u32 = 88;
    pub const NOTES: u32 = 198;
    pub const BULLETINS: u32 = 13;
    pub const EVALUATIONS: u32 = 201;
    pub const ABSENCES: u32 = 19;
    pub const EQUIPE_PEDAGOGIQUE: u32 = 37;
    pub const MESSAGERIE: u32 = 131;
    pub const ACTUALITES: u32 = 8;
    pub const MENUS: u32 = 10;
    pub const INFOS_PERSO: u32 = 49;
}

/// The `ressource` object every élève request carries.
pub fn ressource(user_params: &Value) -> Value {
    user_params.get("ressource").cloned().unwrap_or(Value::Null)
}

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

/// `PageCahierDeTexte` for the weeks from `week_from` to `week_to`.
pub fn homework(week_from: i64, week_to: i64) -> Request {
    Request::new(
        "PageCahierDeTexte",
        onglet::CAHIER_DE_TEXTE,
        json!({ "domaine": { "_T": 8, "V": format!("[{week_from}..{week_to}]") } }),
    )
}

/// `SaisieTAFFaitEleve`: marks homework `done`.
pub fn set_homework_done(homework_id: i64, done: bool) -> Request {
    Request::new(
        "SaisieTAFFaitEleve",
        onglet::CAHIER_DE_TEXTE,
        json!({ "listeTAFFait": [{ "N": homework_id, "G": 1, "fait": done }] }),
    )
}

/// `DernieresNotes` for one period.
pub fn grades(period: &PeriodRef) -> Request {
    Request::new(
        "DernieresNotes",
        onglet::NOTES,
        json!({ "Periode": { "N": period.id, "L": period.name } }),
    )
}

/// `DernieresEvaluations` for one period.
pub fn evaluations(period: &PeriodRef) -> Request {
    Request::new(
        "DernieresEvaluations",
        onglet::EVALUATIONS,
        json!({ "periode": { "N": period.id, "L": period.name, "G": 2 } }),
    )
}

/// `PageBulletins` for one period.
pub fn report(period: &PeriodRef) -> Request {
    Request::new(
        "PageBulletins",
        onglet::BULLETINS,
        json!({ "periode": { "N": period.id, "L": period.name, "G": 2 } }),
    )
}

/// `PageActualites`: news and surveys.
pub fn news() -> Request {
    Request::new(
        "PageActualites",
        onglet::ACTUALITES,
        json!({ "modesAffActus": { "_T": 26, "V": "[0..3]" } }),
    )
}

/// `ListeMessagerie`: discussion list.
pub fn discussions(unread_only: bool) -> Request {
    Request::new(
        "ListeMessagerie",
        onglet::MESSAGERIE,
        json!({ "avecMessage": true, "avecLu": !unread_only }),
    )
}

/// `PageMenus` for the week containing `monday` (`dd/mm/yyyy 0:0:0`).
pub fn menus(monday: &str) -> Request {
    Request::new(
        "PageMenus",
        onglet::MENUS,
        json!({ "date": { "_T": 7, "V": format!("{monday} 0:0:0") } }),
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
