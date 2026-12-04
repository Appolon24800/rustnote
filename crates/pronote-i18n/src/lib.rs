//! Localisation.
//!
//! Message files are Fluent (`.ftl`) under `locales/<lang>/main.ftl` and are
//! embedded in the binary at compile time. Message ids are ASCII kebab-case.
//! The default language is French, as with the official client.
//!
//! The UI reads strings through [`tr`] and [`tr_args`]. Slint bindings depend
//! on a `lang` property, so they re-evaluate when [`set_locale`] changes it.
//!
//! A message missing from the active catalogue is read from the French one.
//! A message absent from every catalogue is returned as its id, so a missing
//! translation shows as its key instead of hiding the control.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use fluent_bundle::FluentValue;
use fluent_templates::{static_loader, Loader};
use unic_langid::{langid, LanguageIdentifier};

// The catalogues, one Fluent bundle per language directory under `locales/`.
// Missing messages fall back to French.
static_loader! {
    static CATALOGUES = {
        locales: "./locales",
        fallback_language: "fr",
        // Slint and Android lay out bidirectional text themselves. The isolate
        // marks Fluent adds around arguments would only show as missing glyphs.
        customise: |bundle| bundle.set_use_isolating(false),
    };
}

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

/// Fluent language of each [`LOCALES`] entry, in the same order.
static LANGUAGES: [LanguageIdentifier; LOCALES.len()] =
    [langid!("fr"), langid!("it"), langid!("en"), langid!("es")];

/// Index of the active locale in [`LOCALES`]. Atomic because every binding on
/// the UI thread reads it and nothing may block there.
static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// Active locale.
pub fn locale() -> &'static Locale {
    &LOCALES[CURRENT.load(Ordering::Relaxed)]
}

/// Activates a catalogue. Returns `false` when the language is not available
/// and keeps the previous locale.
pub fn set_locale(id: &str) -> bool {
    match find_locale(id) {
        Some(index) => {
            CURRENT.store(index, Ordering::Relaxed);
            true
        }
        None => false,
    }
}

/// Matches a user or system language tag (`fr`, `fr-CA`, `en_US`) to a
/// catalogue, falling back to the default locale.
pub fn pick_locale(preferred: &str) -> &'static Locale {
    &LOCALES[find_locale(preferred).unwrap_or(0)]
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

/// Returns the index in [`LOCALES`] of the catalogue matching a language tag.
/// Only the primary language subtag counts, so `fr-CA` selects French.
fn find_locale(id: &str) -> Option<usize> {
    let primary = id.split(['-', '_']).next()?.trim().to_ascii_lowercase();
    LOCALES.iter().position(|l| l.id == primary)
}

/// Translates `key` without arguments.
pub fn tr(key: &str) -> String {
    tr_args(key, &[])
}

/// Translates `key` with named arguments, in the active catalogue.
///
/// An id of the form `message.attribute` reads a Fluent attribute. A message
/// that uses a variable missing from `args` cannot be formatted and is
/// returned as its id, like an unknown message.
pub fn tr_args(key: &str, args: &[(&str, &str)]) -> String {
    let lang = &LANGUAGES[CURRENT.load(Ordering::Relaxed)];
    translate(&*CATALOGUES, lang, key, args)
}

/// Reads `key` from `loader`, with the French catalogue as last resort.
fn translate(
    loader: &impl Loader,
    lang: &LanguageIdentifier,
    key: &str,
    args: &[(&str, &str)],
) -> String {
    if args.is_empty() {
        return loader
            .try_lookup(lang, key)
            .unwrap_or_else(|| key.to_owned());
    }
    // The loader indexes arguments by owned keys; values stay borrowed.
    let mut values: HashMap<Cow<'static, str>, FluentValue<'_>> = HashMap::new();
    for (name, value) in args {
        values.insert(Cow::Owned((*name).to_owned()), FluentValue::from(*value));
    }
    loader
        .try_lookup_with_args(lang, key, &values)
        .unwrap_or_else(|| key.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every test changes the process-wide locale, so they run one at a time.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn serial() -> std::sync::MutexGuard<'static, ()> {
        SERIAL.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn default_locale_is_french() {
        let _guard = serial();
        assert_eq!(locale(), &LOCALES[0]);
        assert_eq!(locale().id, DEFAULT_LOCALE);
        assert_eq!(locale().lcid, 1036);
        // The brand name is the same in every catalogue.
        assert_eq!(tr("app-name"), "Rustnote");
    }

    #[test]
    fn set_locale_matches_the_primary_subtag_only() {
        let _guard = serial();
        assert!(set_locale("en"));
        assert_eq!(locale().id, "en");
        assert_eq!(locale().lcid, 1033);
        assert!(set_locale("fr-CA"));
        assert_eq!(locale().id, "fr");
        assert!(set_locale("ES"));
        assert_eq!(locale().id, "es");
        assert!(set_locale("it_IT"));
        assert_eq!(locale().id, "it");
        // An unknown language keeps the previous locale.
        assert!(!set_locale("de"));
        assert_eq!(locale().id, "it");
        assert!(!set_locale(""));
        assert_eq!(locale().id, "it");
        set_locale(DEFAULT_LOCALE);
    }

    #[test]
    fn pick_locale_falls_back_to_the_default() {
        assert_eq!(pick_locale("en-GB").id, "en");
        assert_eq!(pick_locale("es").id, "es");
        assert_eq!(pick_locale("pt_BR"), &LOCALES[0]);
        assert_eq!(pick_locale("").id, DEFAULT_LOCALE);
    }

    #[test]
    fn accept_language_lists_the_locale_before_english() {
        let _guard = serial();
        set_locale("fr");
        assert_eq!(accept_language(), "fr, fr-*:q=0.9, en;q=0.5");
        set_locale("en");
        assert_eq!(accept_language(), "en");
        set_locale(DEFAULT_LOCALE);
    }

    #[test]
    fn unknown_key_is_returned_unchanged() {
        let _guard = serial();
        assert_eq!(tr("no-such-message"), "no-such-message");
        assert_eq!(tr_args("no-such-message", &[("n", "1")]), "no-such-message");
    }

    #[test]
    fn locale_order_and_identifiers_agree() {
        for (index, locale) in LOCALES.iter().enumerate() {
            assert_eq!(LANGUAGES[index].language.as_str(), locale.id);
            assert_eq!(find_locale(locale.id), Some(index));
        }
    }

    // A catalogue of known content, so that fallback and arguments are tested
    // against fixed messages and not against the shipped translation files.
    static_loader! {
        static FIXTURE = {
            locales: "./tests/fixtures/locales",
            fallback_language: "fr",
            customise: |bundle| bundle.set_use_isolating(false),
        };
    }

    const FR: LanguageIdentifier = langid!("fr");
    const EN: LanguageIdentifier = langid!("en");
    // The fixture has no Italian catalogue.
    const IT: LanguageIdentifier = langid!("it");

    #[test]
    fn translates_in_the_requested_language() {
        assert_eq!(
            translate(&*FIXTURE, &FR, "greeting", &[("name", "Alice")]),
            "Bonjour Alice !"
        );
        assert_eq!(
            translate(&*FIXTURE, &EN, "greeting", &[("name", "Alice")]),
            "Hello Alice!"
        );
        assert_eq!(
            translate(&*FIXTURE, &FR, "items", &[("count", "3")]),
            "3 éléments"
        );
        assert_eq!(
            translate(&*FIXTURE, &EN, "items", &[("count", "3")]),
            "3 items"
        );
    }

    #[test]
    fn arguments_without_isolate_marks() {
        let text = translate(
            &*FIXTURE,
            &FR,
            "signed-in",
            &[("name", "Léa"), ("class", "2de 3")],
        );
        assert_eq!(text, "Bienvenue, Léa, classe de 2de 3");
        assert!(!text.contains('\u{2068}') && !text.contains('\u{2069}'));
    }

    #[test]
    fn missing_argument_returns_the_id() {
        // Fluent refuses to format a pattern with an unknown variable, so the
        // message counts as unresolved, like an unknown id.
        assert_eq!(translate(&*FIXTURE, &FR, "greeting", &[]), "greeting");
        assert_eq!(
            translate(&*FIXTURE, &FR, "signed-in", &[("name", "Léa")]),
            "signed-in"
        );
    }

    #[test]
    fn missing_message_falls_back_to_french() {
        // The Spanish fixture has one message; the others come from French.
        let es = langid!("es");
        assert_eq!(
            translate(&*FIXTURE, &es, "items", &[("count", "3")]),
            "3 elementos"
        );
        assert_eq!(
            translate(&*FIXTURE, &es, "only-fr", &[]),
            "Seulement en français"
        );
        assert_eq!(
            translate(&*FIXTURE, &EN, "only-fr", &[]),
            "Seulement en français"
        );
        // A language without a catalogue reads French too.
        assert_eq!(
            translate(&*FIXTURE, &IT, "only-fr", &[]),
            "Seulement en français"
        );
    }

    #[test]
    fn reads_attributes() {
        assert_eq!(
            translate(&*FIXTURE, &FR, "account.tip", &[("name", "Bob")]),
            "Ouvre le compte de Bob"
        );
        assert_eq!(
            translate(&*FIXTURE, &EN, "account.tip", &[("name", "Bob")]),
            "Opens the account of Bob"
        );
    }
}
