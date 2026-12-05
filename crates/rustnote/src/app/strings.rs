//! Application strings and formatting for school records.

use chrono::{Datelike, NaiveDate, NaiveTime};
use slint::SharedString;

pub fn t(key: &str) -> SharedString {
    pronote_i18n::tr(key).into()
}

pub fn args(key: &str, values: &[(&str, &str)]) -> SharedString {
    pronote_i18n::tr_args(key, values).into()
}

pub fn count(key: &str, value: impl TryInto<i64>) -> SharedString {
    let value = value.try_into().unwrap_or(i64::MAX);
    // The shared loader currently accepts string arguments. Exact zero and
    // singular forms are selected by name; the translated text stays in Fluent.
    let plural = match value {
        0 => "zero",
        1 => "one",
        _ => "other",
    };
    args(
        key,
        &[
            ("count", &localized_number(&value.to_string())),
            ("plural", plural),
        ],
    )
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

pub fn date_with_year(day: NaiveDate) -> SharedString {
    args(
        "date-with-year",
        &[("date", &date(day)), ("year", &day.year().to_string())],
    )
}

pub fn number(value: f32, places: usize) -> SharedString {
    localized_number(&format!("{value:.places$}")).into()
}

fn localized_number(value: &str) -> String {
    let (integer, fraction) = value.split_once('.').unwrap_or((value, ""));
    let (digits, sign) = integer
        .strip_prefix('-')
        .map_or((integer, ""), |digits| (digits, "-"));
    let (group, decimal, group_from) = match pronote_i18n::locale().id {
        "fr" => ('\u{202f}', ',', 4),
        "es" => ('.', ',', 5),
        "it" => ('.', ',', 4),
        _ => (',', '.', 4),
    };
    let mut formatted = String::from(sign);
    for (index, digit) in digits.chars().enumerate() {
        if digits.len() >= group_from && index > 0 && (digits.len() - index).is_multiple_of(3) {
            formatted.push(group);
        }
        formatted.push(digit);
    }
    if !fraction.is_empty() {
        formatted.push(decimal);
        formatted.push_str(fraction);
    }
    formatted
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
