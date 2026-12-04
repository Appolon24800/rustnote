//! Authentication helpers that do not need a live session.
//!
//! The request sequence itself lives in [`crate::session::Session::login`].

use serde_json::Value;

use crate::error::Result;

/// Solved `Authentification` challenge for the password login.
///
/// `challenge` is the hex string from `Identification`. The client sends
/// `AES(md5(identifiant + mtp), iv, challenge)` as hex, where
/// `mtp = upper(hex(sha256(alea + password)))`. The server decrypts twice and
/// drops alternate characters itself. `mode_comp_log` and `mode_comp_mdp`
/// say whether the identifiant and the password are compared in lower case.
pub fn solve_password_challenge(
    _identifiant: &str,
    _password: &str,
    _alea: &str,
    _challenge: &str,
    _mode_comp_log: bool,
    _mode_comp_mdp: bool,
    _iv: &[u8; 16],
) -> Result<String> {
    todo!("challenge for the password login")
}

/// Solved challenge for an ENT login: the key is `md5(upper(hex(sha256(password))))`.
pub fn solve_ent_challenge(_password: &str, _challenge: &str, _iv: &[u8; 16]) -> Result<String> {
    todo!("challenge for the ENT login")
}

/// Derives the session key from the `cle` value of a successful
/// `Authentification`: decrypt `cle` with the challenge key, split the
/// resulting `"1,2,3"` string into bytes, and take `md5` of those bytes.
pub fn session_key_from_cle(
    _cle: &str,
    _challenge_key: &[u8; 16],
    _iv: &[u8; 16],
) -> Result<[u8; 16]> {
    todo!("session key derivation")
}

/// A QR code as printed by PRONOTE: `{"login": "<hex>", "jeton": "<hex>", "url": "<page>"}`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct QrCode {
    pub login: String,
    pub jeton: String,
    pub url: String,
    #[serde(default, rename = "avecPageConnexion")]
    pub with_login_page: bool,
}

/// Decrypts a QR code with its 4-digit PIN. Both fields are AES-encrypted with
/// `md5(pin)` and a zero IV. Returns `(login, jeton)`.
pub fn decrypt_qr_code(_qr: &QrCode, _pin: &str) -> Result<(String, String)> {
    todo!("QR code decryption")
}

/// Parses the body of an `Authentification` response.
pub fn parse_auth_response(_data: &Value) -> Result<crate::session::AuthInfo> {
    todo!("Authentification response")
}
