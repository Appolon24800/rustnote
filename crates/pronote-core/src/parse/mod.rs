//! Pure conversions from PRONOTE payloads to domain data.

mod account;
mod catalogue;
mod communication;
mod learning;
mod school;

pub use account::*;
pub use catalogue::*;
pub use communication::*;
pub use learning::*;
pub use school::*;

use std::collections::BTreeMap;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use serde_json::Value;

use crate::{model::*, text::RichText};

/// Unwraps a PRONOTE typed value. Ordinary objects with a `V` field are preserved.
pub fn typed(mut value: &Value) -> &Value {
    while value.get("_T").is_some() {
        value = &value["V"];
    }
    value
}

/// Reads an array or typed array, skipping nulls and logging unexpected shapes.
pub fn list(value: &Value) -> impl Iterator<Item = &Value> {
    let value = typed(value);
    if !value.is_null() && !value.is_array() {
        log::warn!("expected PRONOTE list");
    }
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| !item.is_null())
}

fn choose<'a>(value: &'a Value, names: &[&str]) -> &'a Value {
    names
        .iter()
        .map(|name| &typed(value)[*name])
        .find(|value| !typed(value).is_null())
        .unwrap_or(&Value::Null)
}

fn string(value: &Value) -> Option<String> {
    let value = typed(value);
    if !value.is_string() && !value.is_null() {
        log::warn!("expected PRONOTE string");
    }
    value.as_str().map(str::to_owned)
}

fn integer(value: &Value) -> Option<i64> {
    let value = typed(value);
    let parsed = value
        .as_i64()
        .or_else(|| value.as_str()?.parse().ok())
        .or_else(|| {
            let value = value.as_f64()?;
            (value.fract() == 0.0
                && (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&value))
            .then_some(value as i64)
        });
    if parsed.is_none() && !value.is_null() {
        log::warn!("expected PRONOTE integer");
    }
    parsed
}

fn unsigned(value: &Value) -> Option<u32> {
    u32::try_from(integer(value)?).ok()
}

fn number(value: &Value) -> Option<f64> {
    let value = typed(value);
    if value.as_str().is_some_and(|text| text.trim().is_empty()) {
        return None;
    }
    let parsed = value
        .as_f64()
        .or_else(|| value.as_str()?.trim().replace(',', ".").parse().ok())
        .filter(|value| value.is_finite());
    if parsed.is_none() && !value.is_null() {
        log::warn!("expected PRONOTE number");
    }
    parsed
}

fn boolean(value: &Value) -> Option<bool> {
    let value = typed(value);
    if !value.is_boolean() && !value.is_null() {
        log::warn!("expected PRONOTE boolean");
    }
    value.as_bool()
}

fn flag(value: &Value) -> bool {
    boolean(value).unwrap_or_default()
}

fn optional<T>(value: &Value, read: impl FnOnce(&Value) -> T) -> Option<T> {
    let value = typed(value);
    if value.is_object() {
        Some(read(value))
    } else {
        if !value.is_null() {
            log::warn!("expected PRONOTE object");
        }
        None
    }
}

fn rows<T>(value: &Value, mut read: impl FnMut(&Value) -> T) -> Vec<T> {
    list(value)
        .filter(|row| {
            !typed(row)
                .as_object()
                .is_some_and(serde_json::Map::is_empty)
        })
        .filter_map(|row| optional(row, &mut read))
        .collect()
}

fn flags(value: &Value, keep: impl Fn(&str) -> bool) -> BTreeMap<String, bool> {
    typed(value)
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(key, value)| {
            keep(key)
                .then(|| Some((key.clone(), value.as_bool()?)))
                .flatten()
        })
        .collect()
}

fn data(value: &Value) -> Value {
    typed(value).clone()
}

/// Reads a local date and drops the time if one is present.
pub fn date(value: &Value) -> Option<NaiveDate> {
    datetime(value).map(|date| date.date())
}

/// Reads a local date or date and time. Date-only values start at midnight.
pub fn datetime(value: &Value) -> Option<NaiveDateTime> {
    let text = string(value)?;
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let parsed = [
        "%d/%m/%Y %H:%M:%S",
        "%d/%m/%Y %H:%M",
        "%d/%m/%y %Hh%M",
        "%d/%m/%Y %Hh%M",
    ]
    .into_iter()
    .find_map(|format| NaiveDateTime::parse_from_str(text, format).ok())
    .or_else(|| {
        ["%d/%m/%Y", "%d/%m/%y"].into_iter().find_map(|format| {
            let year = text.rsplit('/').next()?;
            if year.len() != if format.ends_with('Y') { 4 } else { 2 } {
                return None;
            }
            NaiveDate::parse_from_str(text, format)
                .ok()?
                .and_hms_opt(0, 0, 0)
        })
    });
    if parsed.is_none() {
        log::warn!("invalid PRONOTE date");
    }
    parsed
}

/// Reads a wall-clock label such as `08h30`.
pub fn time(value: &Value) -> Option<NaiveTime> {
    let text = string(value)?;
    let result = ["%Hh%M", "%H:%M:%S", "%H:%M"]
        .into_iter()
        .find_map(|format| NaiveTime::parse_from_str(text.trim(), format).ok());
    if result.is_none() && !text.trim().is_empty() {
        log::warn!("invalid PRONOTE time");
    }
    result
}

fn grade_mark(text: &str) -> GradeMark {
    let code = text.strip_prefix('|').and_then(|code| code.parse().ok());
    match (code, text.to_lowercase().as_str()) {
        (Some(1), _) | (_, "abs" | "abs." | "absent") => GradeMark::Absent,
        (Some(2), _) | (_, "disp" | "disp." | "dispensé" | "dispense") => GradeMark::Exempt,
        (Some(3), _) | (_, "n.not" | "n.note" | "non noté" | "n.n.") => GradeMark::NotGraded,
        (Some(4), _) | (_, "inapte") => GradeMark::Unfit,
        (Some(5), _) | (_, "n.r." | "n.r" | "non rendu") => GradeMark::NotReturned,
        (Some(6), _) | (_, "absentzero") => GradeMark::AbsentZero,
        (Some(7), _) | (_, "nonrenduzero") => GradeMark::NotReturnedZero,
        (Some(8), _) | (_, "félicitations" | "felicitations") => GradeMark::Congratulations,
        (Some(code), _) => GradeMark::Code(code),
        (None, "") => GradeMark::Empty,
        (None, _) => text
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
            .map_or(GradeMark::Other, GradeMark::Number),
    }
}

/// Parses and preserves a grade string, including decimal commas and special codes.
pub fn grade_value(value: &Value) -> Option<GradeValue> {
    let value = typed(value);
    let raw = if let Some(number) = value.as_number() {
        number.to_string()
    } else {
        string(value)?
    };
    let value = grade_mark(raw.trim());
    Some(GradeValue { raw, value })
}

/// Maps a raw grade (`|1` to `|8`, textual aliases, or empty) to a stable
/// localisation key, or returns the trimmed numeric or literal value otherwise.
pub fn grade_label(raw: &str) -> GradeLabel {
    let trimmed = raw.trim();
    match grade_mark(trimmed).label_key() {
        Some(key) => GradeLabel::Key(key),
        None => GradeLabel::Value(trimmed.to_owned()),
    }
}

/// Parses HTML text from either a string or a typed string.
pub fn html(value: &Value) -> RichText {
    string(value).map_or_else(RichText::default, |value| RichText::from_html(&value))
}

fn rich(value: &Value) -> RichText {
    if value["_T"].as_u64() == Some(21) {
        return html(value);
    }
    plain(value)
}

fn plain(value: &Value) -> RichText {
    string(value).map_or_else(RichText::default, |value| RichText::from_plain(&value))
}

/// Reads the ID, kind, label and position of a server reference.
pub fn reference(value: &Value) -> Reference {
    let value = typed(value);
    let id = match &value["N"] {
        Value::Number(number) => number.to_string(),
        other => string(other).unwrap_or_default(),
    };
    Reference {
        id,
        kind: integer(&value["G"]),
        label: string(&value["L"]).unwrap_or_default(),
        numeric: value["N"].is_number(),
        position: integer(&value["P"]),
    }
}

fn named_reference(value: &Value) -> Option<Reference> {
    if let Some(label) = typed(value).as_str() {
        return Some(Reference {
            label: label.to_owned(),
            ..Reference::default()
        });
    }
    optional(value, reference)
}

fn refs(value: &Value) -> Vec<Reference> {
    rows(value, reference)
}

fn group(value: &Value) -> Group {
    Group {
        reference: reference(value),
    }
}

fn room(value: &Value) -> Room {
    Room {
        reference: reference(value),
    }
}

fn teacher(value: &Value) -> Teacher {
    Teacher {
        reference: reference(value),
        email: string(&value["email"]),
    }
}

fn subject(value: &Value) -> Subject {
    Subject {
        reference: reference(value),
        colour: string(choose(value, &["couleur", "CouleurFond"])),
        service: optional(&value["serviceConcerne"], reference),
        order: integer(&value["ordre"]),
    }
}

fn theme(value: &Value) -> Theme {
    Theme {
        reference: reference(value),
        subject: optional(&value["Matiere"], subject),
    }
}

fn attachment(value: &Value) -> Attachment {
    Attachment {
        reference: reference(value),
        url: string(choose(value, &["url", "URL", "Lien"])),
        filename: string(choose(value, &["nomFichier", "nom"])),
        internal: flag(&value["estUnLienInterne"]),
        action: Some(crate::repository::ActionHandle::unbound(value)),
    }
}

fn page_target(value: &Value) -> PageTarget {
    PageTarget {
        tab: unsigned(&value["Onglet"]),
        member: optional(&value["membre"], reference),
        period: optional(&value["periode"], reference),
        absence: integer(&value["Absence"]),
        message: string(&value["message"]),
    }
}

fn address(value: &Value, school: bool) -> Address {
    let keys = if school {
        [
            "Adresse1",
            "Adresse2",
            "Adresse3",
            "Adresse4",
            "CodePostal",
            "LibelleVille",
            "Province",
            "Pays",
        ]
    } else {
        [
            "adresse1",
            "adresse2",
            "adresse3",
            "adresse4",
            "codePostal",
            "ville",
            "province",
            "pays",
        ]
    };
    Address {
        lines: keys[..4]
            .iter()
            .filter_map(|key| string(&value[*key]))
            .filter(|value| !value.is_empty())
            .collect(),
        postal_code: string(&value[keys[4]]),
        city: string(&value[keys[5]]),
        region: string(&value[keys[6]]),
        country: string(&value[keys[7]]),
    }
}
