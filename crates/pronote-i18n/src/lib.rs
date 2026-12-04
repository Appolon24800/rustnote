//! Localisation.
//!
//! Message files are Fluent (`.ftl`) under `locales/<lang>/main.ftl` and are
//! embedded in the binary. Message ids are ASCII kebab-case. The default
//! language is French, as with the official client.
//!
//! The UI reads strings through [`tr`] and [`tr_args`]. Slint bindings depend
//! on a `lang` property, so they re-evaluate when [`set_locale`] changes it.

use std::sync::RwLock;

use once_cell::sync::Lazy;

/// Message catalogue of one UI language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Locale {
    /// BCP 47 language subtag.
    pub id: &'static str,
    /// Windows LCID the PRONOTE server expects in the `ielang` cookie to
    /// localise its own strings (period names, reasons, ...).
    pub lcid: u16,
    /// Language name written in that language.
    pub name: &'static str,
}

/// The four interface languages of the official client, in its own order.
pub const LOCALES: [Locale; 4] = [
    Locale {
        id: "fr",
        lcid: 1036,
        name: "Français",
    },
    Locale {
        id: "it",
        lcid: 1040,
        name: "Italiano",
    },
    Locale {
        id: "en",
        lcid: 1033,
        name: "English",
    },
    Locale {
        id: "es",
        lcid: 3082,
        name: "Español",
    },
];

/// Language used when a catalogue has no translation and as the default.
pub const DEFAULT_LOCALE: &str = "fr";

static CURRENT: Lazy<RwLock<&'static Locale>> = Lazy::new(|| RwLock::new(&LOCALES[0]));

/// Active locale.
pub fn locale() -> &'static Locale {
    *CURRENT.read().unwrap()
}

/// Activates a catalogue. Returns `false` when the language is not available
/// and keeps the previous locale.
pub fn set_locale(id: &str) -> bool {
    match find_locale(id) {
        Some(l) => {
            *CURRENT.write().unwrap() = l;
            true
        }
        None => false,
    }
}

/// Matches a user or system language tag (`fr`, `fr-CA`, `en_US`) to a
/// catalogue, falling back to the default locale.
pub fn pick_locale(preferred: &str) -> &'static Locale {
    find_locale(preferred).unwrap_or(&LOCALES[0])
}

/// `Accept-Language` value for the active locale, with English as fallback.
pub fn accept_language() -> String {
    let id = locale().id;
    if id == "en" {
        "en".to_owned()
    } else {
        format!("{id}, {id}-*:q=0.9, en;q=0.5")
    }
}

fn find_locale(id: &str) -> Option<&'static Locale> {
    let primary = id.split(['-', '_']).next()?.trim().to_ascii_lowercase();
    LOCALES.iter().find(|l| l.id == primary)
}

/// Translates `key` without arguments.
pub fn tr(key: &str) -> String {
    tr_args(key, &[])
}

/// Translates `key` with named arguments.
pub fn tr_args(key: &str, _args: &[(&str, &str)]) -> String {
    // Replaced by the Fluent loader. Until then the id is the text.
    key.to_owned()
}
