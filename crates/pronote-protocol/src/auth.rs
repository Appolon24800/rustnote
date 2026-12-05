//! Authentication helpers that do not need a live session.
//!
//! The request sequence itself lives in [`crate::session::Session::login`].
//!
//! Keys and IVs follow the official client. The AES key is the MD5 of a key
//! material and the IV is passed already hashed; [`crate::crypto::md5`] and the
//! `iv` argument stand for them here.

use serde_json::Value;

use crate::crypto::{aes_decrypt, aes_encrypt, from_hex, hex_upper, md5, sha256};
use crate::error::{Error, Result};
use crate::session::AuthInfo;

/// Action codes of the `actionsDoubleAuth` list an `Authentification` response
/// carries when the account's double authentication needs something from the
/// client before data can be read.
pub mod double_auth {
    /// The account must change its password first.
    pub const PERSONALISE_PASSWORD: i64 = 0;
    /// The account has not chosen its double authentication strategy yet.
    pub const CHOOSE_STRATEGY: i64 = 1;
    /// The account must choose a PIN and say whether devices get registered.
    pub const CHOOSE_PIN_AND_SOURCE: i64 = 2;
    /// The client must verify the account PIN, then register the device.
    pub const ENTER_PIN_AND_SOURCE: i64 = 3;
    /// The client must set a new PIN, then register the device.
    pub const RESET_PIN_AND_SOURCE: i64 = 4;
    /// The client must register the device; no PIN is asked.
    pub const ENTER_SOURCE_FOR_NOTIFICATIONS: i64 = 5;
}

/// Values of `mode` in a `SecurisationCompteDoubleAuth` registration.
pub mod double_auth_mode {
    /// No strategy chosen yet.
    pub const NOT_CHOSEN: i64 = 0;
    /// No double authentication.
    pub const DISABLED: i64 = 1;
    /// The server notifies the user of each new device.
    pub const NOTIFICATION_ONLY: i64 = 2;
    /// Each new device must enter the account PIN.
    pub const PIN: i64 = 3;
}

/// Builds the AES key material of the password login.
///
/// When `mode_comp_log` is set the identifiant is trimmed and lower-cased;
/// when `mode_comp_mdp` is set the password is lower-cased. The password is
/// always trimmed. `mtp` is the upper-case SHA-256 of `alea` and the password,
/// and the key is the MD5 of the identifiant followed by `mtp`.
pub fn password_challenge_key(
    identifiant: &str,
    password: &str,
    alea: &str,
    mode_comp_log: bool,
    mode_comp_mdp: bool,
) -> [u8; 16] {
    let login = if mode_comp_log {
        identifiant.trim().to_lowercase()
    } else {
        identifiant.to_owned()
    };
    let password = password.trim();
    let password = if mode_comp_mdp {
        password.to_lowercase()
    } else {
        password.to_owned()
    };
    let mtp = hex_upper(&sha256(format!("{alea}{password}").as_bytes()));
    md5(format!("{login}{mtp}").as_bytes())
}

/// Solved `Authentification` challenge for the password login.
///
/// `challenge` is the hex string from `Identification`. The client sends
/// `AES(md5(identifiant + mtp), iv, challenge)` as hex, where
/// `mtp = upper(hex(sha256(alea + password)))`. The server decrypts twice and
/// drops alternate characters itself, so the challenge goes on the wire as it
/// came. `mode_comp_log` and `mode_comp_mdp` say whether the identifiant and
/// the password are compared in lower case.
pub fn solve_password_challenge(
    identifiant: &str,
    password: &str,
    alea: &str,
    challenge: &str,
    mode_comp_log: bool,
    mode_comp_mdp: bool,
    iv: &[u8; 16],
) -> Result<String> {
    let key = password_challenge_key(identifiant, password, alea, mode_comp_log, mode_comp_mdp);
    Ok(hex_upper(&aes_encrypt(&key, iv, challenge.as_bytes())))
}

/// Builds the AES key material for an ENT login: the MD5 of the upper-case
/// SHA-256 hex of the trimmed password. `alea` is empty on every instance met
/// so far; it is prepended like the password login does.
pub fn ent_challenge_key(alea: &str, password: &str) -> [u8; 16] {
    let mtp = hex_upper(&sha256(format!("{}{}", alea, password.trim()).as_bytes()));
    md5(mtp.as_bytes())
}

/// Solved challenge for an ENT login: the key is `md5(upper(hex(sha256(password))))`.
pub fn solve_ent_challenge(password: &str, challenge: &str, iv: &[u8; 16]) -> Result<String> {
    let key = ent_challenge_key("", password);
    Ok(hex_upper(&aes_encrypt(&key, iv, challenge.as_bytes())))
}

/// Derives the session key from the `cle` value of a successful
/// `Authentification`: decrypt `cle` with the challenge key, split the
/// resulting `"1,2,3"` string into bytes, and take `md5` of those bytes.
pub fn session_key_from_cle(
    cle: &str,
    challenge_key: &[u8; 16],
    iv: &[u8; 16],
) -> Result<[u8; 16]> {
    const MAX_KEY_BYTES: usize = 256;
    let invalid = || Error::Crypto("invalid encrypted payload".into());
    if cle.len() > MAX_KEY_BYTES * 8 {
        return Err(invalid());
    }
    let cipher = from_hex(cle).ok_or_else(invalid)?;
    let plain = aes_decrypt(challenge_key, iv, &cipher).ok_or_else(invalid)?;
    let list = std::str::from_utf8(&plain).map_err(|_| invalid())?;
    let mut bytes = Vec::new();
    for item in list.split(',') {
        let item = item.trim();
        if bytes.len() == MAX_KEY_BYTES
            || item.is_empty()
            || !item.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(invalid());
        }
        bytes.push(item.parse::<u8>().map_err(|_| invalid())?);
    }
    Ok(md5(&bytes))
}

/// A QR code as printed by PRONOTE: `{"login": "<hex>", "jeton": "<hex>", "url": "<page>"}`.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct QrCode {
    pub login: String,
    pub jeton: String,
    pub url: String,
    #[serde(default, rename = "avecPageConnexion")]
    pub with_login_page: bool,
}

/// Decrypts a QR code with its 4-digit PIN. Both fields are AES-encrypted with
/// `md5(pin)` and a zero IV. Returns `(login, jeton)`.
pub fn decrypt_qr_code(qr: &QrCode, pin: &str) -> Result<(String, String)> {
    const MAX_QR_HEX: usize = 4096;
    let invalid = || Error::AuthFailed("invalid QR code or confirmation PIN".into());
    if pin.len() != 4
        || !pin.bytes().all(|byte| byte.is_ascii_digit())
        || qr.login.len() > MAX_QR_HEX
        || qr.jeton.len() > MAX_QR_HEX
    {
        return Err(invalid());
    }
    let key = md5(pin.as_bytes());
    let iv = [0u8; 16];
    let decrypt = |hex: &str| {
        let cipher = from_hex(hex)?;
        let plain = aes_decrypt(&key, &iv, &cipher)?;
        let text = String::from_utf8(plain).ok()?;
        (!text.trim().is_empty() && !text.chars().any(char::is_control)).then_some(text)
    };
    let login = decrypt(&qr.login);
    let token = decrypt(&qr.jeton);
    login.zip(token).ok_or_else(invalid)
}

/// Actions of the `actionsDoubleAuth` field, as numbers. The field is a typed
/// list whose `V` holds a JSON array of codes; a plain array or a single code
/// are accepted too.
pub fn double_auth_actions(data: &Value) -> Vec<i64> {
    checked_double_auth_actions(data).unwrap_or_default()
}

pub(crate) fn checked_double_auth_actions(data: &Value) -> Result<Vec<i64>> {
    fn numbers(value: &Value) -> Option<Vec<i64>> {
        match value {
            Value::Array(items) => items.iter().map(Value::as_i64).collect(),
            Value::Number(number) => Some(vec![number.as_i64()?]),
            _ => None,
        }
    }

    let Some(value) = data
        .get("actionsDoubleAuth")
        .filter(|value| !value.is_null())
    else {
        return Ok(Vec::new());
    };
    let value = value.get("V").unwrap_or(value);
    let list = if let Some(text) = value.as_str() {
        serde_json::from_str(text).ok().as_ref().and_then(numbers)
    } else {
        numbers(value)
    };
    let list =
        list.ok_or_else(|| Error::Protocol("invalid double authentication actions".into()))?;
    if list.iter().any(|action| !(0..=5).contains(action)) {
        return Err(Error::Unsupported(
            "unknown double authentication action".into(),
        ));
    }
    Ok(list)
}

/// Parses the body of an `Authentification` response.
///
/// A numeric `Acces` means the login was refused with [`Error::AuthFailed`]. Without `cle` the server did not open a session,
/// which is what a wrong password or an expired QR code produces.
pub fn parse_auth_response(data: &Value) -> Result<AuthInfo> {
    if let Some(code) = data.get("Acces").and_then(Value::as_i64) {
        return Err(Error::AuthFailed(format!("access refused (code {code})")));
    }
    if data.get("cle").and_then(Value::as_str).is_none() {
        return Err(Error::AuthFailed(
            "the server did not open a session".into(),
        ));
    }
    let actions = checked_double_auth_actions(data)?;
    Ok(AuthInfo {
        label: data
            .get("libelleUtil")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        last_connection: data
            .pointer("/derniereConnexion/V")
            .and_then(Value::as_str)
            .map(str::to_owned),
        mobile_token: data
            .get("jetonConnexionAppliMobile")
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
            .map(str::to_owned),
        needs_pin: actions.contains(&double_auth::ENTER_PIN_AND_SOURCE)
            || actions.contains(&double_auth::CHOOSE_PIN_AND_SOURCE),
    })
}

redacted_debug!(QrCode);

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Raw IV material the independent vectors were made with.
    const IV_MATERIAL: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    /// The IV the functions take: the MD5 of the material, as a session uses it.
    fn iv() -> [u8; 16] {
        md5(&IV_MATERIAL)
    }
    const CHALLENGE: &str = "3363DD1D56CC32C85ABBF9A40D353BC6";

    #[test]
    fn password_challenge_matches_an_independent_vector() {
        // Made with the Python `cryptography` package for the demonstration
        // account's identification values (lower-case identifiant mode).
        let solved = solve_password_challenge(
            "Demonstration",
            "pronotevs",
            "{6AD5E32E-D36B-C1E1-EFF0-930984332A6E}",
            CHALLENGE,
            true,
            false,
            &iv(),
        )
        .unwrap();
        assert_eq!(solved, "2BFF8E238D624A32F0ABDDD1886C4C187BB6798A4C77F83DE08B5E7E4115A21A542425742B0E10A97ED96E4DE7DFC5C7");
        // The challenge hex string itself is the plain text (32 bytes, padded
        // to 48): the client sends every character of it.
        assert_eq!(solved.len(), 96);
    }

    #[test]
    fn comparison_modes_fold_case_and_spaces() {
        let reference = password_challenge_key("User", "Secret", "", false, false);
        // The password is always trimmed; the identifiant only with its mode.
        assert_eq!(
            password_challenge_key("User", " Secret ", "", false, false),
            reference
        );
        assert_ne!(
            password_challenge_key(" User", "Secret", "", false, false),
            reference
        );
        assert_ne!(
            password_challenge_key("user", "Secret", "", false, false),
            reference
        );
        assert_ne!(
            password_challenge_key("User", "secret", "", false, false),
            reference
        );
        // With both modes, case and surrounding spaces do not matter.
        let folded = password_challenge_key("USER ", " Secret ", "", true, true);
        assert_eq!(
            folded,
            password_challenge_key("user", "secret", "", true, true)
        );
        assert_eq!(
            folded,
            password_challenge_key("user", "secret", "", false, false)
        );
        assert_ne!(folded, reference);
        // Each mode acts on its own field.
        assert_eq!(
            password_challenge_key("USER", "Secret", "", true, false),
            password_challenge_key("user", "Secret", "", false, false)
        );
        assert_eq!(
            password_challenge_key("User", "SECRET", "", false, true),
            password_challenge_key("User", "secret", "", false, false)
        );
        // The alea takes part in the password hash, not in the login.
        assert_ne!(
            password_challenge_key("User", "Secret", "a", false, false),
            reference
        );
    }

    #[test]
    fn ent_challenge_matches_an_independent_vector() {
        let solved = solve_ent_challenge(
            "MotDePasseENT!",
            "AABBCCDDEEFF00112233445566778899AABBCCDDEEFF00112233445566778899",
            &iv(),
        )
        .unwrap();
        assert_eq!(solved, "D265E7406E504817F85F64236596DD1FD9F0B61E858CF7CB2BC4CD45D8FA0B3C447F8157124D1DB971E72FD0AB22F21A70184CE3307380FF6653612D540FA8F456387E4EAE5ED32856C4E615E0045DCC");
        assert_eq!(
            ent_challenge_key("", "MotDePasseENT!"),
            md5(b"2660174BA512B152EC0CD6C052B9E29B19E7AEA591F15EE9363780476F884F1F")
        );
    }

    #[test]
    fn session_key_comes_from_the_decrypted_cle() {
        // `cle` was encrypted by Python with AES-128-CBC under the challenge
        // key, holding the UTF-8 text "12,255,0,7,128,1,2,3,4,5,6,7,8,9,10,11".
        let challenge_key: [u8; 16] = [
            0x77, 0x76, 0xf4, 0x86, 0xd7, 0x38, 0x62, 0xe8, 0xce, 0x33, 0x70, 0x64, 0x3f, 0xa2,
            0x64, 0x80,
        ];
        let key = session_key_from_cle(
            "61F7556F53C9490F514ABECD83CCF23AC3065F8A41C1B1D4EBA1985520E00F4136A572700657023E65782187B88B3AD7",
            &challenge_key,
            &iv(),
        )
        .unwrap();
        assert_eq!(hex_upper(&key), "4A2DD26C05859D0F6CA0807BADF276CA");
        // Hex case does not matter; garbage does.
        assert!(session_key_from_cle("zz", &challenge_key, &iv()).is_err());
        assert!(session_key_from_cle("00", &challenge_key, &iv()).is_err());
        let wrong_iv = [9u8; 16];
        assert!(session_key_from_cle(
            "61F7556F53C9490F514ABECD83CCF23AC3065F8A41C1B1D4EBA1985520E00F4136A572700657023E65782187B88B3AD7",
            &challenge_key,
            &wrong_iv
        )
        .is_err());
    }

    #[test]
    fn encrypted_key_handoff_rejects_malformed_lists_uniformly() {
        let key = [1; 16];
        let iv = [2; 16];
        for plaintext in ["", "1,,2", "1,2,", "1,+2", "1,256", "private"] {
            let ciphertext = hex_upper(&aes_encrypt(&key, &iv, plaintext.as_bytes()));
            assert_eq!(
                session_key_from_cle(&ciphertext, &key, &iv),
                Err(Error::Crypto("invalid encrypted payload".into()))
            );
        }
        assert_eq!(
            session_key_from_cle("not-hex", &key, &iv),
            Err(Error::Crypto("invalid encrypted payload".into()))
        );
    }

    #[test]
    fn qr_code_decrypts_with_its_pin() {
        let qr = QrCode {
            login: "15135e7f852f110b2cce9ca856da6a1d".into(),
            jeton: "698b39ad5d5a0576ada6cd2c84177ef3".into(),
            url: "/pronote/mobile.eleve.html".into(),
            with_login_page: false,
        };
        assert_eq!(
            decrypt_qr_code(&qr, "1234").unwrap(),
            ("demo.eleve".into(), "jeton-été".into())
        );
        assert!(matches!(
            decrypt_qr_code(&qr, "0000"),
            Err(Error::AuthFailed(_))
        ));
        let mut broken = qr.clone();
        broken.login = "nothex".into();
        assert!(decrypt_qr_code(&broken, "1234").is_err());
        let parsed: QrCode = serde_json::from_str(
            r#"{"login":"a","jeton":"b","url":"/pronote/eleve.html","avecPageConnexion":true}"#,
        )
        .unwrap();
        assert!(parsed.with_login_page);
    }

    #[test]
    fn qr_failures_share_one_error_and_validate_both_fields() {
        let key = md5(b"0123");
        let encode = |plaintext: &[u8]| hex_upper(&aes_encrypt(&key, &[0; 16], plaintext));
        let valid = QrCode {
            login: encode(b"user"),
            jeton: encode(b"token"),
            url: "https://school.example/mobile.eleve.html".into(),
            with_login_page: false,
        };
        assert_eq!(
            decrypt_qr_code(&valid, "0123").unwrap(),
            ("user".into(), "token".into())
        );
        let invalid = || Error::AuthFailed("invalid QR code or confirmation PIN".into());
        for pin in ["123", "12345", "０１２３", "123x", "0124"] {
            assert_eq!(decrypt_qr_code(&valid, pin), Err(invalid()));
        }
        for login in [
            encode(b""),
            encode(b"bad\0login"),
            "x".to_owned(),
            "0".repeat(4098),
        ] {
            let qr = QrCode {
                login,
                ..valid.clone()
            };
            assert_eq!(decrypt_qr_code(&qr, "0123"), Err(invalid()));
        }
    }

    #[test]
    fn auth_response_is_parsed_and_refusals_are_typed() {
        let ok = parse_auth_response(&json!({
            "libelleUtil": "PARENT Fanny",
            "cle": "ABCD",
            "derniereConnexion": {"_T": 7, "V": "06/07/2023 09:23:59"},
            "jetonConnexionAppliMobile": "TOKEN",
            "actionsDoubleAuth": {"_T": 26, "V": "[3,5]"}
        }))
        .unwrap();
        assert_eq!(ok.label, "PARENT Fanny");
        assert_eq!(ok.last_connection.as_deref(), Some("06/07/2023 09:23:59"));
        assert_eq!(ok.mobile_token.as_deref(), Some("TOKEN"));
        assert!(ok.needs_pin);
        let plain = parse_auth_response(&json!({"libelleUtil": "X", "cle": "AB"})).unwrap();
        assert_eq!(
            (
                plain.label.as_str(),
                plain.mobile_token.is_none(),
                plain.needs_pin
            ),
            ("X", true, false)
        );
        let notify_only =
            parse_auth_response(&json!({"cle": "AB", "actionsDoubleAuth": "[5]"})).unwrap();
        assert!(!notify_only.needs_pin);
        let refused = parse_auth_response(
            &json!({"Acces": 1, "AccesMessage": {"titre": "t", "message": "mdp"}}),
        )
        .unwrap_err();
        assert_eq!(refused, Error::AuthFailed("access refused (code 1)".into()));
        let bare = parse_auth_response(&json!({"Acces": 5})).unwrap_err();
        assert_eq!(bare, Error::AuthFailed("access refused (code 5)".into()));
        assert!(matches!(
            parse_auth_response(&json!({"libelleUtil": "X"})),
            Err(Error::AuthFailed(_))
        ));
    }

    #[test]
    fn double_auth_actions_accept_every_list_form() {
        assert_eq!(
            double_auth_actions(&json!({"actionsDoubleAuth": {"_T": 26, "V": "[3,5]"}})),
            [3, 5]
        );
        assert_eq!(
            double_auth_actions(&json!({"actionsDoubleAuth": {"V": [5]}})),
            [5]
        );
        assert_eq!(
            double_auth_actions(&json!({"actionsDoubleAuth": [1, 2]})),
            [1, 2]
        );
        assert_eq!(double_auth_actions(&json!({"actionsDoubleAuth": "3"})), [3]);
        assert_eq!(double_auth_actions(&json!({"actionsDoubleAuth": 5})), [5]);
        assert!(double_auth_actions(&json!({})).is_empty());
        assert!(double_auth_actions(&json!({"actionsDoubleAuth": "abc"})).is_empty());
    }
}
