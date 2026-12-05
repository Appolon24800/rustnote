//! Reads the session attributes from an espace page.
//!
//! The espace page (`mobile.eleve.html`, `parent.html`, ...) carries a call
//! such as `Start({"h":1600529,"d":true,"a":6})` or
//! `Start({h:'2052117',sCrA:true,sCoA:true,a:3,d:true})`. Keys may be quoted or
//! bare, values may be numbers, booleans or quoted strings. Recent instances
//! name the encryption and compression flags `CrA` and `CoA` (true means the
//! client must encrypt or compress); older pages name them `sCrA` and `sCoA`
//! with the opposite meaning. Both are accepted.

use std::sync::OnceLock;

use regex::Regex;
use scraper::{Html, Selector};
use serde_json::{Map, Value};

use crate::error::{Error, Result};

/// Session attributes announced by the espace page.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct SessionAttributes {
    /// `h`: session number, used in every request URL and body.
    pub session_id: i64,
    /// `a`: espace number (`6` mobile élève, `3` élève, `7` mobile parent, ...).
    pub space: i64,
    /// The instance accepts payloads as plain JSON objects. False when the
    /// page says `CrA: true` or `sCrA: false`: payloads must then be encrypted.
    pub skip_encrypt: bool,
    /// The instance accepts uncompressed payloads. False when the page says
    /// `CoA: true` or `sCoA: false`.
    pub skip_compress: bool,
    /// `http: true` asks for the RSA-protected IV (plain-HTTP instances).
    pub rsa_iv: bool,
    /// `d`: demonstration instance.
    pub demo: bool,
    /// `g`: access mode. Modes 3 through 5 can carry delegated credentials.
    pub access_mode: Option<i64>,
    /// `e`, `f`: identifiant and password handed over by an ENT.
    pub ent_identifiant: Option<String>,
    pub ent_password: Option<String>,
}

impl SessionAttributes {
    /// Credentials of a supported delegated session, if the page supplied both.
    pub(crate) fn delegated_credentials(&self) -> Option<(&str, &str)> {
        if !matches!(self.access_mode, Some(3..=5)) {
            return None;
        }
        let login = self
            .ent_identifiant
            .as_deref()
            .filter(|value| !value.trim().is_empty())?;
        let password = self
            .ent_password
            .as_deref()
            .filter(|value| !value.trim().is_empty())?;
        Some((login, password))
    }
}

const MAX_PAGE_BYTES: usize = 8 * 1024 * 1024;
const MAX_START_BYTES: usize = 64 * 1024;
const MAX_DEPTH: usize = 16;

fn identifier(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$')
}

fn start_object(html: &str) -> Option<Map<String, Value>> {
    if html.len() > MAX_PAGE_BYTES {
        return None;
    }
    let html = html.trim();
    if let Some(after) = html.strip_prefix("Start") {
        let (object, remaining) = start_call(after)?;
        return matches!(remaining.trim(), "" | ";").then_some(object);
    }
    let document = Html::parse_document(html);
    let selector = Selector::parse("body[onload], script:not([src])").expect("valid selector");
    let mut found = None;
    for element in document.select(&selector) {
        let source = if let Some(onload) = element.value().attr("onload") {
            onload.to_owned()
        } else {
            if element.value().attr("type").is_some_and(|kind| {
                !matches!(
                    kind,
                    "module" | "text/javascript" | "application/javascript"
                )
            }) {
                continue;
            }
            element.text().collect()
        };
        for call in script_calls(&source) {
            let object = call?;
            if found.replace(object).is_some() {
                return None;
            }
        }
    }
    found
}

fn script_calls(mut source: &str) -> impl Iterator<Item = Option<Map<String, Value>>> + '_ {
    std::iter::from_fn(move || {
        while let Some(byte) = source.as_bytes().first() {
            if let Some(comment) = source.strip_prefix("//") {
                source = comment.find(['\n', '\r']).map_or("", |end| &comment[end..]);
            } else if let Some(comment) = source.strip_prefix("/*") {
                source = comment.find("*/").map_or("", |end| &comment[end + 2..]);
            } else if matches!(byte, b'\'' | b'"' | b'`') {
                source = quoted_end(source).map_or("", |end| &source[end..]);
            } else if identifier(*byte) {
                let end = source.bytes().take_while(|byte| identifier(*byte)).count();
                let (word, rest) = source.split_at(end);
                source = rest;
                if word == "Start" && rest.trim_start().starts_with('(') {
                    // Skip the parsed argument so identifier-like property names
                    // cannot be mistaken for additional calls.
                    return Some(match start_call(source) {
                        Some((object, remaining)) => {
                            source = remaining;
                            Some(object)
                        }
                        None => {
                            source = "";
                            None
                        }
                    });
                }
            } else {
                source = &source[source.chars().next()?.len_utf8()..];
            }
        }
        None
    })
}

fn quoted_end(source: &str) -> Option<usize> {
    let quote = *source.as_bytes().first()?;
    let mut escaped = false;
    for (index, byte) in source.bytes().enumerate().skip(1) {
        if escaped {
            escaped = false;
        } else if byte == b'\\' {
            escaped = true;
        } else if byte == quote {
            return Some(index + 1);
        }
    }
    None
}

fn start_call(input: &str) -> Option<(Map<String, Value>, &str)> {
    let remainder = input.trim_start().strip_prefix('(')?;
    let mut limit = remainder.len().min(MAX_START_BYTES);
    while !remainder.is_char_boundary(limit) {
        limit -= 1;
    }
    let mut literal = Literal(&remainder[..limit]);
    let Value::Object(object) = literal.value(0)? else {
        return None;
    };
    literal.take(')')?;
    let consumed = limit - literal.0.len();
    Some((object, &remainder[consumed..]))
}

struct Literal<'a>(&'a str);

impl Literal<'_> {
    fn take(&mut self, character: char) -> Option<()> {
        self.0 = self.0.trim_start().strip_prefix(character)?;
        Some(())
    }

    fn key(&mut self) -> Option<String> {
        self.0 = self.0.trim_start();
        if self.0.starts_with(['"', '\'']) {
            return self.string();
        }
        let length = self.0.bytes().take_while(|byte| identifier(*byte)).count();
        let (key, rest) = self.0.split_at(length);
        if key.is_empty() || key.as_bytes()[0].is_ascii_digit() {
            return None;
        }
        self.0 = rest;
        Some(key.into())
    }

    fn string(&mut self) -> Option<String> {
        let end = quoted_end(self.0)?;
        let (string, rest) = self.0.split_at(end);
        self.0 = rest;
        let mut json = String::with_capacity(end);
        json.push('"');
        let mut chars = string[1..end - 1].chars();
        while let Some(character) = chars.next() {
            match character {
                '\\' => match chars.next()? {
                    '\'' => json.push('\''),
                    'x' => {
                        json.push_str("\\u00");
                        json.push(chars.next()?);
                        json.push(chars.next()?);
                    }
                    escape => {
                        json.push('\\');
                        json.push(escape);
                    }
                },
                '"' => json.push_str("\\\""),
                other => json.push(other),
            }
        }
        json.push('"');
        serde_json::from_str(&json).ok()
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.0 = self.0.trim_start();
        match self.0.as_bytes().first()? {
            b'{' => {
                self.take('{')?;
                let mut entries = Map::new();
                while self.take('}').is_none() {
                    let key = self.key()?;
                    self.take(':')?;
                    let value = self.value(depth + 1)?;
                    if entries.insert(key, value).is_some() {
                        return None;
                    }
                    if self.take(',').is_none() {
                        self.take('}')?;
                        break;
                    }
                }
                Some(Value::Object(entries))
            }
            b'[' => {
                self.take('[')?;
                let mut entries = Vec::new();
                while self.take(']').is_none() {
                    entries.push(self.value(depth + 1)?);
                    if self.take(',').is_none() {
                        self.take(']')?;
                        break;
                    }
                }
                Some(Value::Array(entries))
            }
            b'"' | b'\'' => self.string().map(Value::String),
            _ => {
                let end = self.0.find(|character: char| {
                    character.is_whitespace() || matches!(character, ',' | ']' | '}')
                })?;
                let (word, rest) = self.0.split_at(end);
                self.0 = rest;
                if word.eq_ignore_ascii_case("true") {
                    Some(Value::Bool(true))
                } else if word.eq_ignore_ascii_case("false") {
                    Some(Value::Bool(false))
                } else {
                    serde_json::from_str::<Value>(word)
                        .ok()
                        .filter(|value| value.is_number() || value.is_null())
                }
            }
        }
    }
}

/// True when an espace page says the caller's IP address is suspended. The
/// server sends such a page instead of the espace page after repeated failed
/// logins. The check looks for a suspension notice that mentions an IP address
/// on a page without a `Start` call.
pub fn is_ip_suspended(html: &str) -> bool {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    let pattern = PATTERN.get_or_init(|| {
        // "IP" near "suspend" in either order, within one stretch of text.
        Regex::new(r"(?i)\bip\b[^<]{0,160}uspend|uspend[^<]{0,160}\bip\b").expect("valid regex")
    });
    pattern.is_match(html) && start_object(html).is_none()
}

/// Extracts the `Start({...})` argument from the espace page.
///
/// Returns [`Error::IpSuspended`] when the page says the IP is suspended, and
/// [`Error::Protocol`] when there is no `Start` call at all.
pub fn parse_start_attributes(html: &str) -> Result<SessionAttributes> {
    let Some(attributes) = start_object(html) else {
        return if is_ip_suspended(html) {
            Err(Error::IpSuspended)
        } else {
            Err(Error::Protocol(
                "the page has no complete Start call".into(),
            ))
        };
    };
    let number = |key| {
        attributes
            .get(key)
            .and_then(|value| value.as_i64().or_else(|| value.as_str()?.parse().ok()))
    };
    let positive = |key| {
        number(key)
            .filter(|number| *number > 0)
            .ok_or_else(|| Error::Protocol(format!("invalid Start {key}")))
    };
    let flag = |key| -> Result<Option<bool>> {
        attributes
            .get(key)
            .map(|value| {
                value
                    .as_bool()
                    .or_else(|| match value.as_str()?.to_ascii_lowercase().as_str() {
                        "true" => Some(true),
                        "false" => Some(false),
                        _ => None,
                    })
                    .ok_or_else(|| Error::Protocol(format!("invalid Start {key}")))
            })
            .transpose()
    };
    let text = |key| {
        attributes
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    Ok(SessionAttributes {
        session_id: positive("h")?,
        space: positive("a")?,
        skip_encrypt: flag("CrA")?
            .map(|value| !value)
            .or(flag("sCrA")?)
            .unwrap_or(true),
        skip_compress: flag("CoA")?
            .map(|value| !value)
            .or(flag("sCoA")?)
            .unwrap_or(true),
        rsa_iv: flag("http")?.unwrap_or(false),
        demo: flag("d")?.unwrap_or(false),
        access_mode: number("g"),
        ent_identifiant: text("e"),
        ent_password: text("f"),
    })
}

redacted_debug!(SessionAttributes);

#[cfg(test)]
mod tests {
    use super::*;

    const MOBILE: &str = "<script nonce=\"8078DB21ED87A245BE945A4ACC8AA6D7\">(function(){\nIE.msgTitreErreurPage= \"Erreur\";\nwindow.addEventListener(\"load\", () => {try{Start ({\"h\":1549478,\"d\":true,\"a\":6});} catch (e) {IE.sendLogFailStart (1549478, e)}});\n}())</script>";

    #[test]
    fn reads_mobile_json_form() {
        let a = parse_start_attributes(r#"<body onload='try { Start ({"h":1600529,"d":true,"a":6}) } catch (e) { messageErreur (e) } '></body>"#).unwrap();
        assert_eq!(a.session_id, 1600529);
        assert_eq!(a.space, 6);
        assert!(a.demo);
        assert!(a.skip_encrypt && a.skip_compress);
        assert!(!a.rsa_iv);
        assert!(a.ent_identifiant.is_none());
    }

    #[test]
    fn reads_desktop_bare_form() {
        let a = parse_start_attributes(r#"<body onload="try { Start ({h:'2052117',sCrA:true,sCoA:true,a:3,d:true}) } catch (e) { messageErreur (e) } ">"#).unwrap();
        assert_eq!(a.session_id, 2052117);
        assert_eq!(a.space, 3);
        assert!(a.skip_encrypt && a.skip_compress && a.demo);
    }

    #[test]
    fn reads_the_served_mobile_page() {
        let a = parse_start_attributes(MOBILE).unwrap();
        assert_eq!(a.session_id, 1549478);
        assert_eq!(a.space, 6);
        assert!(a.demo && a.skip_encrypt && a.skip_compress && !a.rsa_iv);
    }

    #[test]
    fn newer_positive_flags_win_over_older_ones() {
        let a = parse_start_attributes(
            r#"Start({h:'12',sCrA:true,CrA:true,sCoA:true,CoA:true,a:7,http:true})"#,
        )
        .unwrap();
        assert!(!a.skip_encrypt && !a.skip_compress && a.rsa_iv);
        let a =
            parse_start_attributes(r#"Start({h:12,CrA:false,CoA:false,a:7,http:false,d:false})"#)
                .unwrap();
        assert!(a.skip_encrypt && a.skip_compress && !a.rsa_iv && !a.demo);
        let a = parse_start_attributes(r#"Start({h:'12',sCrA:false,sCoA:false,a:'3'})"#).unwrap();
        assert!(!a.skip_encrypt && !a.skip_compress);
    }

    #[test]
    fn reads_ent_handover_values() {
        let a = parse_start_attributes(
            r#"<body onload='try { Start ({h:"77", a:3, e:"ABCD", f:&#39;EFGH&#39;, p: "eleve.html"}) } catch (e) {}'>"#,
        )
        .unwrap();
        assert_eq!(a.ent_identifiant.as_deref(), Some("ABCD"));
        assert_eq!(a.ent_password.as_deref(), Some("EFGH"));
        assert_eq!(a.session_id, 77);
        assert_eq!(a.space, 3);
    }

    #[test]
    fn tolerates_whitespace_entities_and_other_start_mentions() {
        let a = parse_start_attributes(
            "<body onload=\"try { Start( { 'h' : 5 , &quot;a&quot; : &quot;9&quot; , d : TRUE } ) } catch (e) { sendLogFailStart (5, e) } \">",
        )
        .unwrap();
        assert_eq!(a.session_id, 5);
        assert_eq!(a.space, 9);
        assert!(a.demo);
        let a = parse_start_attributes("Start({h:1,a:2,avecBalise:{x:1,y:2}})").unwrap();
        assert_eq!((a.session_id, a.space), (1, 2));
    }

    #[test]
    fn rejects_pages_without_a_start_call() {
        let err = parse_start_attributes("<html><body>Maintenance</body></html>").unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        let err = parse_start_attributes("Start ({});").unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        let err = parse_start_attributes("Start ({h:'x',a:1})").unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
        let err = parse_start_attributes("Start ({h:5,broken})").unwrap_err();
        assert!(matches!(err, Error::Protocol(_)));
    }

    #[test]
    fn detects_a_suspended_ip_address() {
        assert!(is_ip_suspended(
            "<html><body><p>Votre adresse IP a &eacute;t&eacute; suspendue apr&egrave;s de nombreux &eacute;checs de connexion.</p></body></html>"
        ));
        assert!(is_ip_suspended(
            "<p>Suspended account: your IP is blocked</p>"
        ));
        assert!(!is_ip_suspended(MOBILE));
        assert!(!is_ip_suspended(
            "<html><body>Bienvenue sur PRONOTE</body></html>"
        ));
        let err =
            parse_start_attributes("<html><body><p>IP suspendue</p></body></html>").unwrap_err();
        assert!(matches!(err, Error::IpSuspended));
    }

    #[test]
    fn start_parser_skips_inert_text_and_reads_nested_literals_and_escapes() {
        let html = r#"<p>Start({h:99,a:7})</p><script>
          // Start({h:99,a:7})
          let ignored = "Start({h:99,a:7})";
          Start({extra:[{nested:"b,}c"}, true], h:1, a:6, g:3, e:'a\'b', f:"x\u0041"});
        </script>"#;
        let attrs = parse_start_attributes(html).unwrap();
        assert_eq!((attrs.session_id, attrs.space), (1, 6));
        assert_eq!(attrs.delegated_credentials(), Some(("a'b", "xA")));
        for bad in [
            "<p>Start({h:1,a:6})</p>",
            "Start({h:1,a:6}",
            "Start({h:1,a:0})",
            "Start({h:1,a:6,a:7})",
            "Start({h:1,a:6,extra:[malformed()]})",
            "<script>Start({h:1,a:6}); Start({h:2,a:7});</script>",
        ] {
            assert!(parse_start_attributes(bad).is_err());
        }
    }
}
