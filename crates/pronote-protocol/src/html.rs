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

/// Text of the `Start({...})` argument, without the outer braces.
fn start_argument(html: &str) -> Option<&str> {
    let bytes = html.as_bytes();
    let mut i = 0;
    while let Some(pos) = html[i..].find("Start") {
        let start = i + pos;
        i = start + 5;
        let before_ok = start == 0 || {
            let b = bytes[start - 1];
            !(b.is_ascii_alphanumeric() || b == b'_' || b == b'$')
        };
        if !before_ok {
            continue;
        }
        let mut j = i;
        let n = bytes.len();
        while j < n && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= n || bytes[j] != b'(' {
            continue;
        }
        j += 1;
        while j < n && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= n || bytes[j] != b'{' {
            continue;
        }
        let body_start = j + 1;
        let mut k = body_start;
        let mut quote = 0u8;
        while k < n {
            let b = bytes[k];
            if quote != 0 {
                if b == quote {
                    quote = 0;
                }
            } else if b == b'\'' || b == b'"' {
                quote = b;
            } else if b == b'}' {
                return Some(&html[body_start..k]);
            }
            k += 1;
        }
        return None;
    }
    None
}

/// Splits `text` on `separator` outside quotes and nested brackets.
fn split_outside(text: &str, separator: u8) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut quote = 0u8;
    let mut start = 0;
    for (i, &b) in bytes.iter().enumerate() {
        if quote != 0 {
            if b == quote {
                quote = 0;
            }
            continue;
        }
        match b {
            b'\'' | b'"' => quote = b,
            b'{' | b'[' | b'(' => depth += 1,
            b'}' | b']' | b')' => depth -= 1,
            b if b == separator && depth == 0 => {
                parts.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

fn unquote(text: &str) -> &str {
    let text = text.trim();
    if text.len() >= 2 {
        let bytes = text.as_bytes();
        let (first, last) = (bytes[0], bytes[bytes.len() - 1]);
        if (first == b'\'' && last == b'\'') || (first == b'"' && last == b'"') {
            return &text[1..text.len() - 1];
        }
    }
    text
}

fn parse_bool(text: &str) -> bool {
    text.trim().eq_ignore_ascii_case("true")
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
    pattern.is_match(html) && start_argument(html).is_none()
}

/// Extracts the `Start({...})` argument from the espace page.
///
/// Returns [`Error::IpSuspended`] when the page says the IP is suspended, and
/// [`Error::Protocol`] when there is no `Start` call at all.
pub fn parse_start_attributes(html: &str) -> Result<SessionAttributes> {
    let argument = match start_argument(html) {
        Some(argument) => argument,
        None if is_ip_suspended(html) => return Err(Error::IpSuspended),
        None => {
            return Err(Error::Protocol(
                "the page has no Start({...}) call; check that the URL is an espace page".into(),
            ))
        }
    };
    let argument = argument
        .replace("&quot;", "\"")
        .replace("&#34;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'");
    let mut pairs: Vec<(&str, String)> = Vec::new();
    for part in split_outside(&argument, b',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let mut pieces = split_outside(part, b':');
        if pieces.len() < 2 {
            return Err(Error::Protocol("invalid Start attribute".into()));
        }
        let key = unquote(pieces.remove(0));
        let value = unquote(&pieces.join(":")).to_owned();
        pairs.push((key, value));
    }
    let number = |key: &str| -> Result<i64> {
        pairs
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| {
                v.parse()
                    .map_err(|_| Error::Protocol(format!("invalid Start {key}")))
            })
            .unwrap_or_else(|| Err(Error::Protocol(format!("the Start call has no `{key}`"))))
    };
    let flag = |key: &str| {
        pairs
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| parse_bool(v))
    };
    let text = |key: &str| {
        pairs
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.clone())
    };
    Ok(SessionAttributes {
        session_id: number("h")?,
        space: number("a").unwrap_or(0),
        // `CrA`/`CoA` are the current names (true means the client must do it);
        // `sCrA`/`sCoA` are their negated predecessors. Without either, the
        // instance takes plain JSON.
        skip_encrypt: flag("CrA").map(|v| !v).or(flag("sCrA")).unwrap_or(true),
        skip_compress: flag("CoA").map(|v| !v).or(flag("sCoA")).unwrap_or(true),
        rsa_iv: flag("http").unwrap_or(false),
        demo: flag("d").unwrap_or(false),
        access_mode: number("g").ok(),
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
            r#"<body onload='try { Start ({h:"77", a:3, e:"ABCD", f:'EFGH', p: "eleve.html"}) } catch (e) {}'>"#,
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
    fn split_ignores_separators_inside_quotes_and_brackets() {
        assert_eq!(
            split_outside("a:1, b:'x,y', c:{d:2}, e", b','),
            ["a:1", " b:'x,y'", " c:{d:2}", " e"]
        );
        assert_eq!(split_outside("a", b','), ["a"]);
    }
}
