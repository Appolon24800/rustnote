//! Reads the session attributes from an espace page.
//!
//! The espace page (`mobile.eleve.html`, `parent.html`, ...) carries a call
//! such as `Start({"h":1600529,"d":true,"a":6})` or
//! `Start({h:'2052117',sCrA:true,sCoA:true,a:3,d:true})` in the body's `onload`
//! attribute. Keys may be quoted or bare, values may be numbers, booleans or
//! quoted strings.

use crate::error::Result;

/// Session attributes announced by the espace page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionAttributes {
    /// `h`: session number, used in every request URL and body.
    pub session_id: i64,
    /// `a`: espace number (`6` mobile élève, `3` élève, `7` mobile parent, ...).
    pub space: i64,
    /// `sCrA: true` means the server accepts unencrypted payloads.
    pub skip_encrypt: bool,
    /// `sCoA: true` means the server accepts uncompressed payloads.
    pub skip_compress: bool,
    /// `http: true` asks for the RSA-protected IV (plain-HTTP instances).
    pub rsa_iv: bool,
    /// `d`: demonstration instance.
    pub demo: bool,
    /// `e`, `f`: identifiant and password handed over by an ENT.
    pub ent_identifiant: Option<String>,
    pub ent_password: Option<String>,
}

/// Extracts the `Start({...})` argument from the espace page.
///
/// Returns [`Error::IpSuspended`] when the page says the IP is suspended.
pub fn parse_start_attributes(html: &str) -> Result<SessionAttributes> {
    let _ = html;
    todo!("regex over `Start ?({{...}})`, then split on commas at depth 0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mobile_json_form() {
        let a = parse_start_attributes(r#"<body onload='try { Start ({"h":1600529,"d":true,"a":6}) } catch (e) { messageErreur (e) } '></body>"#).unwrap();
        assert_eq!(a.session_id, 1600529);
        assert_eq!(a.space, 6);
        assert!(a.demo);
        assert!(!a.skip_encrypt);
    }

    #[test]
    fn reads_desktop_bare_form() {
        let a = parse_start_attributes(r#"<body onload="try { Start ({h:'2052117',sCrA:true,sCoA:true,a:3,d:true}) } catch (e) { messageErreur (e) } ">"#).unwrap();
        assert_eq!(a.session_id, 2052117);
        assert_eq!(a.space, 3);
        assert!(a.skip_encrypt && a.skip_compress && a.demo);
    }
}
