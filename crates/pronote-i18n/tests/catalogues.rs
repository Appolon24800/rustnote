//! Compares the shipped catalogues with the French one.
//!
//! French is the reference: every other catalogue must translate the same
//! messages and attributes, or the interface mixes languages on one screen.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use fluent_syntax::ast;
use fluent_syntax::parser::parse;
use pronote_i18n::{DEFAULT_LOCALE, LOCALES};

#[test]
#[ignore = "the Italian and Spanish catalogues are still being written; run with `cargo test -p pronote-i18n -- --ignored` once they are complete"]
fn every_catalogue_has_the_keys_of_the_french_one() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
    let french = catalogue_keys(&root, DEFAULT_LOCALE);
    assert!(
        !french.is_empty(),
        "no French messages under {}",
        root.display()
    );

    let mut problems = Vec::new();
    for locale in LOCALES.iter().filter(|l| l.id != DEFAULT_LOCALE) {
        let keys = catalogue_keys(&root, locale.id);
        if keys.is_empty() {
            problems.push(format!("{}: no catalogue", locale.id));
        }
        for key in french.difference(&keys) {
            problems.push(format!("{locale}: missing {key}", locale = locale.id));
        }
        for key in keys.difference(&french) {
            problems.push(format!(
                "{}: {key} is not in the French catalogue",
                locale.id
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "{} reference keys.\n{}",
        french.len(),
        problems.join("\n")
    );
}

/// Message ids and `message.attribute` ids of one catalogue: the language
/// directory and a `<lang>.ftl` file next to it, as the loader reads them.
fn catalogue_keys(root: &Path, locale: &str) -> BTreeSet<String> {
    let mut files = Vec::new();
    collect_ftl(&root.join(locale), &mut files);
    collect_ftl(&root.join(format!("{locale}.ftl")), &mut files);
    let mut keys = BTreeSet::new();
    for file in files {
        let text =
            std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        keys.extend(keys_of(&text));
    }
    keys
}

fn collect_ftl(path: &Path, files: &mut Vec<PathBuf>) {
    if path.is_dir() {
        for entry in std::fs::read_dir(path).expect("read catalogue directory") {
            collect_ftl(&entry.expect("catalogue entry").path(), files);
        }
    } else if path.is_file() && path.extension().is_some_and(|e| e == "ftl") {
        files.push(path.to_owned());
    }
}

fn keys_of(text: &str) -> Vec<String> {
    let resource =
        parse(text).unwrap_or_else(|(_, errors)| panic!("Fluent syntax errors: {errors:#?}"));
    let mut keys = Vec::new();
    for entry in &resource.body {
        let ast::Entry::Message(message) = entry else {
            continue;
        };
        keys.push(message.id.name.to_owned());
        for attribute in &message.attributes {
            keys.push(format!("{}.{}", message.id.name, attribute.id.name));
        }
    }
    keys
}
