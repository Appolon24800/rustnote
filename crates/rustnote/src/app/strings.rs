//! Application strings and formatting for school records.

use std::{collections::HashMap, sync::LazyLock};

use chrono::{Datelike, NaiveDate};
use slint::SharedString;

type Catalogues = HashMap<&'static str, HashMap<&'static str, &'static str>>;

// Until the shared loader is available, this reads the one-line messages used
// by this UI. Once the loader resolves IDs, it takes precedence.
static MESSAGES: LazyLock<Catalogues> = LazyLock::new(|| {
    [
        (
            "fr",
            include_str!("../../../pronote-i18n/locales/fr/main.ftl"),
        ),
        (
            "en",
            include_str!("../../../pronote-i18n/locales/en/main.ftl"),
        ),
        (
            "es",
            include_str!("../../../pronote-i18n/locales/es/main.ftl"),
        ),
        (
            "it",
            include_str!("../../../pronote-i18n/locales/it/main.ftl"),
        ),
    ]
    .into_iter()
    .map(|(language, file)| {
        let messages = file
            .lines()
            .filter_map(|line| {
                let (key, value) = line.split_once(" = ")?;
                (!key.starts_with('#') && !key.starts_with(' ')).then_some((key, value))
            })
            .collect();
        (language, messages)
    })
    .collect()
});

pub fn lookup(language: &str, key: &str, args: &[(&str, &str)]) -> SharedString {
    let resolved = pronote_i18n::tr_args(key, args);
    if resolved != key {
        return resolved.into();
    }
    let mut value = MESSAGES
        .get(language)
        .and_then(|messages| messages.get(key))
        .or_else(|| MESSAGES["fr"].get(key))
        .copied()
        .unwrap_or(key)
        .to_owned();
    for (name, replacement) in args {
        value = value.replace(&format!("{{ ${name} }}"), replacement);
    }
    value.into()
}

pub fn t(key: &str) -> SharedString {
    lookup(pronote_i18n::locale().id, key, &[])
}

pub fn args(key: &str, values: &[(&str, &str)]) -> SharedString {
    lookup(pronote_i18n::locale().id, key, values)
}

pub fn count(key: &str, value: impl ToString) -> SharedString {
    args(key, &[("count", &value.to_string())])
}

pub fn month(date: NaiveDate) -> SharedString {
    t(&format!("month-{}", date.month()))
}

pub fn weekday(date: NaiveDate, short: bool) -> SharedString {
    let prefix = if short { "day-short" } else { "day" };
    t(&format!("{prefix}-{}", date.weekday().number_from_monday()))
}

pub fn date(date: NaiveDate) -> SharedString {
    args(
        "date-format",
        &[("day", &date.day().to_string()), ("month", &month(date))],
    )
}

pub fn full_date(day: NaiveDate) -> SharedString {
    args(
        "full-date",
        &[("weekday", &weekday(day, false)), ("date", &date(day))],
    )
}

pub fn number(value: f32, places: usize) -> SharedString {
    let value = format!("{value:.places$}");
    if pronote_i18n::locale().id == "en" {
        value.into()
    } else {
        value.replace('.', ",").into()
    }
}
