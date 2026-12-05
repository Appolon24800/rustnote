//! Application strings and formatting for school records.

use std::{collections::HashMap, sync::LazyLock};

use chrono::{Datelike, NaiveDate, NaiveTime};
use slint::SharedString;

type Catalogues = HashMap<&'static str, HashMap<&'static str, String>>;

// The temporary fallback supports the catalogue's simple patterns and
// single-number selects. Remove it when the shared typed Fluent API lands.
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
        let mut messages: HashMap<_, String> = HashMap::new();
        let mut active = None;
        for line in file.lines() {
            if line.starts_with(char::is_whitespace) {
                if let Some(key) = active {
                    if let Some(value) = messages.get_mut(key) {
                        value.push('\n');
                        value.push_str(line.trim());
                    }
                }
            } else if let Some((key, value)) = line.split_once(" = ") {
                active = (!key.starts_with('#')).then_some(key);
                if let Some(key) = active { messages.insert(key, value.to_owned()); }
            } else {
                active = None;
            }
        }
        (language, messages)
    })
    .collect()
});

pub fn lookup(language: &str, key: &str, args: &[(&str, &str)]) -> SharedString {
    resolve(language, key, args, &[])
}

fn resolve(language: &str, key: &str, text: &[(&str, &str)], numbers: &[(&str, i64)]) -> SharedString {
    // The current public loader only accepts text. Keep numeric arguments typed
    // here so this adapter is the only call site that needs the loader upgrade.
    let numeric_strings = numbers.iter().map(|(key, value)| (*key, value.to_string())).collect::<Vec<_>>();
    let args = text.iter().copied().chain(numeric_strings.iter().map(|(key, value)| (*key, value.as_str()))).collect::<Vec<_>>();
    let resolved = pronote_i18n::tr_args(key, &args);
    if resolved != key {
        return resolved.into();
    }
    let value = MESSAGES
        .get(language)
        .and_then(|messages| messages.get(key))
        .or_else(|| MESSAGES["fr"].get(key))
        .map_or(key, String::as_str);
    let mut value = if let Some((selector, variants)) = value.split_once(" ->") {
        let selected = numbers.iter().find(|(name, _)| selector.trim() == format!("{{ ${name}"));
        let number = selected.map_or(0, |(_, value)| *value);
        let exact = format!("[{number}] ");
        let plural = if number == 1 || (number == 0 && language == "fr") { "[one] " } else { "[other] " };
        variants.lines().find_map(|line| line.trim_start_matches('*').strip_prefix(&exact))
            .or_else(|| variants.lines().find_map(|line| line.trim_start_matches('*').strip_prefix(plural)))
            .or_else(|| variants.lines().find_map(|line| line.strip_prefix('*')?.split_once("] ").map(|(_, text)| text)))
            .unwrap_or(key)
    } else { value }.to_owned();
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

pub fn count(key: &str, value: impl TryInto<i64>) -> SharedString {
    numbers(key, &[("count", value.try_into().unwrap_or(i64::MAX))])
}

pub fn numbers(key: &str, values: &[(&str, i64)]) -> SharedString {
    resolve(pronote_i18n::locale().id, key, &[], values)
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

pub fn decimal(value: f32) -> SharedString {
    if value == value.round() {
        number(value, 0)
    } else {
        let formatted = number(value, 2);
        formatted.trim_end_matches('0').into()
    }
}

pub fn time(at: NaiveTime) -> SharedString {
    args("time-format", &[("clock", &at.format("%H:%M").to_string())])
}
