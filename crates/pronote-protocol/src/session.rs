//! A PRONOTE session: creation, request numbering, payload compression and
//! encryption, and the login calls.
//!
//! # Sequence
//!
//! 1. `GET <instance>/<espace page>` yields [`SessionAttributes`] from the
//!    page's `Start({...})` call.
//! 2. `FonctionParametres` sends the new IV and returns the instance settings
//!    ([`InstanceParams`]). From here on payloads use that IV.
//! 3. [`Session::login`] runs `Identification` and `Authentification`, then
//!    switches to the session key derived from the `cle` value.
//! 4. `ParametresUtilisateur` returns the user's resource and tab rights.
//! 5. Any data function through [`Session::call`].
//!
//! Request numbers start at 1 and advance by 2 per request (the response counts
//! as one). The number is sent AES-encrypted as hex, both in the URL and in the
//! `no` field. A request whose number the server does not expect ends the
//! session, which is why [`Session::call`] logs in again once when that
//! happens.
//!
//! Dates and times are those of the instance; it has no time zone.

use std::fmt;
use std::sync::Arc;
use std::time::Instant;

use chrono::{NaiveDate, NaiveDateTime};
use serde_json::{json, Value};
use url::Url;

use crate::api::typed;
use crate::auth::{self, double_auth, double_auth_mode};
use crate::crypto::{
    self, aes_decrypt, aes_encrypt, base64_encode, deflate_raw, from_hex, hex_lower, hex_upper,
    inflate_raw, md5, random_bytes,
};
use crate::error::{Error, Result};
use crate::html::{self, SessionAttributes};
use crate::space::Space;
use crate::transport::{Request as HttpRequest, Transport};

/// Parameters for opening a session.
#[derive(Clone)]
pub struct SessionConfig {
    /// Full URL of an espace page, for example
    /// `https://host/pronote/mobile.eleve.html`. Query parameters are ignored.
    pub url: Url,
    pub space: Space,
    /// Use the `mobile.` page and a mobile user agent.
    pub mobile: bool,
    pub user_agent: String,
    /// `Accept-Language` header and the `ielang` cookie sent to the instance,
    /// so that server-side labels match the UI language.
    pub accept_language: String,
    pub transport: Arc<dyn Transport>,
}

/// One school period (trimester, semester) of the year.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PeriodRef {
    /// Numeric id (`N`) on instances that use numbers; `0` otherwise.
    pub id: i64,
    pub name: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// Id as the instance writes it when it is not a number: recent instances
    /// write `"<table>#<key>"` strings that change from one session to the
    /// next.
    #[serde(default)]
    pub raw_id: Option<String>,
    /// Genre (`G`) of the period in the `ListePeriodes` of `FonctionParametres`
    /// (1 trimester, 2 semester, 3 year, 0 none).
    #[serde(default)]
    pub genre: Option<i64>,
    /// Genre of the same period in the period lists of the tabs that show
    /// grades and reports. Reports need this one. Filled after [`Session::login`].
    #[serde(default)]
    pub tab_genre: Option<i64>,
}

impl PeriodRef {
    /// Builds a period from one item of `General.ListePeriodes`. `None` when
    /// the item has no id or no dates.
    pub fn from_json(period: &Value) -> Option<PeriodRef> {
        let (id, raw_id) = id_parts(period.get("N"))?;
        Some(PeriodRef {
            id,
            name: period
                .get("L")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            start: typed::parse_date(period.pointer("/dateDebut/V").and_then(Value::as_str)?)?,
            end: typed::parse_date(period.pointer("/dateFin/V").and_then(Value::as_str)?)?,
            raw_id,
            genre: period.get("G").and_then(Value::as_i64),
            tab_genre: None,
        })
    }

    /// The id as the request payloads carry it: the text id, or the number.
    pub fn id_value(&self) -> Value {
        match &self.raw_id {
            Some(raw) => Value::String(raw.clone()),
            None => Value::from(self.id),
        }
    }

    /// `{"N", "G", "L"}` with the genre of `FonctionParametres`, for the
    /// requests that take a period the way the instance lists it.
    pub fn element(&self) -> Value {
        let mut element = json!({ "N": self.id_value(), "L": self.name });
        if let Some(genre) = self.genre {
            element["G"] = Value::from(genre);
        }
        element
    }

    /// `{"N", "G", "L"}` with the genre of the tab period lists, which the
    /// report requests need. Falls back to the genre of `FonctionParametres`.
    pub fn tab_element(&self) -> Value {
        let mut element = self.element();
        if let Some(genre) = self.tab_genre {
            element["G"] = Value::from(genre);
        }
        element
    }
}

/// Splits an element id into its numeric and text forms.
fn id_parts(value: Option<&Value>) -> Option<(i64, Option<String>)> {
    match value {
        Some(Value::Number(n)) => Some((n.as_i64().unwrap_or(0), None)),
        Some(Value::String(text)) => Some((text.parse().unwrap_or(0), Some(text.clone()))),
        _ => None,
    }
}

/// Instance-wide settings from `FonctionParametres`.
#[derive(Debug, Clone, Default)]
pub struct InstanceParams {
    /// First Monday of the school year (`General.PremierLundi`).
    pub first_monday: Option<NaiveDate>,
    /// Last day of the school year (`General.DerniereDate`).
    pub last_date: Option<NaiveDate>,
    /// Instance version such as "2026.2.9".
    pub version: Option<String>,
    pub periods: Vec<PeriodRef>,
    /// The complete `donnees` object, for anything not modelled above.
    pub raw: Value,
    /// First day of the school year (`General.PremiereDate`).
    pub first_date: Option<NaiveDate>,
    /// Server time at the moment of the answer (`DateServeurHttp`).
    pub server_date: Option<NaiveDateTime>,
    /// Date a demonstration instance pretends it is (`DateDemo`).
    pub demo_date: Option<NaiveDateTime>,
    /// `identifiantNav`: value the instance assigns to this client. Send it
    /// back through [`SessionOptions::client_identifier`] on later sessions so
    /// that the instance recognises the device.
    pub identifiant_nav: Option<String>,
}

impl InstanceParams {
    /// Reads the `donnees` of a `FonctionParametres` answer.
    pub fn from_fonction_parametres(data: &Value) -> Result<InstanceParams> {
        let general = data.get("General").ok_or_else(|| {
            Error::Protocol("the FonctionParametres answer has no General block".into())
        })?;
        let text = |path: &str| {
            general
                .pointer(path)
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let date = |path: &str| {
            general
                .pointer(path)
                .and_then(Value::as_str)
                .and_then(typed::parse_date)
        };
        let periods = typed::list_items(general.get("ListePeriodes").unwrap_or(&Value::Null))
            .iter()
            .filter_map(PeriodRef::from_json)
            .collect();
        Ok(InstanceParams {
            first_monday: date("/PremierLundi/V"),
            first_date: date("/PremiereDate/V"),
            last_date: date("/DerniereDate/V"),
            version: text("/versionPN"),
            periods,
            server_date: data
                .pointer("/DateServeurHttp/V")
                .and_then(Value::as_str)
                .and_then(typed::parse_datetime),
            demo_date: data
                .pointer("/DateDemo/V")
                .and_then(Value::as_str)
                .and_then(typed::parse_datetime),
            identifiant_nav: data
                .get("identifiantNav")
                .and_then(Value::as_str)
                .map(str::to_owned),
            raw: data.clone(),
        })
    }

    /// Week number of `date`, counting from [`InstanceParams::first_monday`]:
    /// `1 + (date - first_monday).days / 7`.
    pub fn week_of(&self, date: NaiveDate) -> Option<i64> {
        self.first_monday
            .map(|first| 1 + (date - first).num_days() / 7)
    }
}

/// Result of a successful login.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AuthInfo {
    /// Display name, for example "PARENT Fanny".
    pub label: String,
    pub last_connection: Option<String>,
    /// `jetonConnexionAppliMobile`: reusable password token for QR and
    /// mobile-token logins.
    pub mobile_token: Option<String>,
    /// The account requires PIN verification before data can be read.
    pub needs_pin: bool,
}

/// How to authenticate.
#[derive(Debug, Clone)]
pub enum Credentials {
    /// Identifiant and password, as with the web client.
    Password {
        identifiant: String,
        password: String,
        /// The credentials come from an ENT (`pourENT`).
        pour_ent: bool,
    },
    /// QR-code login. `login` and `jeton` are the decrypted QR fields, `pin`
    /// the 4-digit code chosen when the QR code was generated.
    QrCode {
        login: String,
        jeton: String,
        /// Stable application UUID; must not change between logins.
        app_uuid: String,
        /// Account PIN when the account requires it.
        account_pin: Option<String>,
        /// Name under which this device gets registered.
        device_name: Option<String>,
    },
    /// Re-login with the token from a previous QR-code login.
    MobileToken {
        login: String,
        token: String,
        app_uuid: String,
        account_pin: Option<String>,
        device_name: Option<String>,
    },
}

impl Credentials {
    /// The application UUID of QR-code and token logins, or `None`.
    pub fn app_uuid(&self) -> Option<&str> {
        match self {
            Credentials::Password { .. } => None,
            Credentials::QrCode { app_uuid, .. } | Credentials::MobileToken { app_uuid, .. } => {
                Some(app_uuid)
            }
        }
    }

    /// The account PIN stored with QR-code and token credentials.
    pub fn account_pin(&self) -> Option<&str> {
        match self {
            Credentials::Password { .. } => None,
            Credentials::QrCode { account_pin, .. }
            | Credentials::MobileToken { account_pin, .. } => account_pin.as_deref(),
        }
    }

    /// The device name stored with QR-code and token credentials.
    pub fn device_name(&self) -> Option<&str> {
        match self {
            Credentials::Password { .. } => None,
            Credentials::QrCode { device_name, .. }
            | Credentials::MobileToken { device_name, .. } => device_name.as_deref(),
        }
    }

    fn login(&self) -> &str {
        match self {
            Credentials::Password { identifiant, .. } => identifiant,
            Credentials::QrCode { login, .. } | Credentials::MobileToken { login, .. } => login,
        }
    }

    fn secret(&self) -> &str {
        match self {
            Credentials::Password { password, .. } => password,
            Credentials::QrCode { jeton, .. } => jeton,
            Credentials::MobileToken { token, .. } => token,
        }
    }

    /// The same credentials with the mobile token of the latest login. A
    /// QR-code login turns into a token login as soon as the instance returns
    /// a token, because the QR secret expires after ten minutes.
    fn with_mobile_token(&self, token: Option<&str>) -> Credentials {
        let Some(token) = token.filter(|t| !t.is_empty()).map(str::to_owned) else {
            return self.clone();
        };
        match self {
            Credentials::Password { .. } => self.clone(),
            Credentials::QrCode {
                login,
                app_uuid,
                account_pin,
                device_name,
                ..
            }
            | Credentials::MobileToken {
                login,
                app_uuid,
                account_pin,
                device_name,
                ..
            } => Credentials::MobileToken {
                login: login.clone(),
                token,
                app_uuid: app_uuid.clone(),
                account_pin: account_pin.clone(),
                device_name: device_name.clone(),
            },
        }
    }
}

/// Settings for [`Session::open_with`] that [`SessionConfig`] does not carry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionOptions {
    /// `identifiantNav` the instance returned for this device on an earlier
    /// session. Sent back so that the instance recognises the device, which
    /// spares the PIN on accounts that ask for it.
    pub client_identifier: Option<String>,
    /// Append `login=true` to the espace page so that an instance delegating
    /// its login to an ENT does not redirect away. Needed for QR-code and
    /// token logins on such instances, and for password logins that do not
    /// come from an ENT.
    pub bypass_cas: bool,
}

/// Options of [`Session::login_with`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoginOptions {
    /// PIN of the account's double authentication, when the account asks for
    /// it and the credentials do not already carry it.
    pub account_pin: Option<String>,
    /// Name under which this device gets registered on the account.
    pub device_name: Option<String>,
    /// Device model and platform sent with the identification, as the
    /// official app does, so that the account's notifications name the device.
    pub device_model: Option<String>,
    pub device_platform: Option<String>,
}

/// Everything a call returned: `dataSec.data`, the `Signature` block (unread
/// counts, notifications) and the files the server sent beside the data.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reply {
    pub data: Value,
    pub signature: Value,
    pub files: Vec<String>,
}

/// A request to a PRONOTE function.
#[derive(Debug, Clone)]
pub struct Request {
    /// Function name, for example `PageEmploiDuTemps`.
    pub function: &'static str,
    /// Tab (`onglet`) number sent as the signature.
    pub onglet: Option<u32>,
    /// Payload placed under `data`.
    pub data: Value,
    /// For parent accounts: `(N, G)` of the child the request is for. Ids
    /// that are not numbers go through [`Session::select_member`] instead.
    pub member: Option<(i64, i64)>,
}

impl Request {
    pub fn new(function: &'static str, onglet: u32, data: Value) -> Self {
        Self {
            function,
            onglet: Some(onglet),
            data,
            member: None,
        }
    }

    /// Request without a tab, for functions that belong to none. The
    /// signature then names the root tab (0).
    pub fn general(function: &'static str, data: Value) -> Self {
        Self {
            function,
            onglet: None,
            data,
            member: None,
        }
    }

    /// Sets the child for parent accounts and returns the request.
    pub fn with_member(mut self, numero: i64, genre: i64) -> Self {
        self.member = Some((numero, genre));
        self
    }
}

/// Query the official app adds to the espace page.
const PAGE_QUERY: &str = "fd=1&bydlg=A6ABB224-12DD-4E31-AD3E-8A39A1C2C335";

/// `ielang` cookie value for an `Accept-Language` value that names one of the
/// four interface languages first. `None` for anything else.
fn language_cookie(accept_language: &str) -> Option<String> {
    let tag = accept_language
        .split(',')
        .next()?
        .trim()
        .to_ascii_lowercase();
    let base = tag.split('-').next().unwrap_or("");
    match base {
        "fr" => Some("1036".into()),
        "it" => Some("1040".into()),
        "en" => Some("1033".into()),
        "es" => Some("3082".into()),
        _ => None,
    }
}

/// Instance root of an espace page URL: everything before the page name, with
/// a trailing slash. `https://host/pronote/mobile.eleve.html` gives
/// `https://host/pronote/`; a URL without a page keeps its whole path.
pub fn instance_root(url: &Url) -> Result<Url> {
    let mut root = url.clone();
    root.set_query(None);
    root.set_fragment(None);
    let _ = root.set_username("");
    let _ = root.set_password(None);
    let path = url.path();
    let last = path.rsplit('/').next().unwrap_or("");
    let directory = if last.contains('.') {
        &path[..path.len() - last.len()]
    } else {
        path
    };
    let directory = if directory.ends_with('/') {
        directory.to_owned()
    } else {
        format!("{directory}/")
    };
    root.set_path(&directory);
    Ok(root)
}

/// An authenticated session with a PRONOTE instance.
pub struct Session {
    attributes: SessionAttributes,
    params: InstanceParams,
    user_params: Value,
    transport: Arc<dyn Transport>,
    config: SessionConfig,
    options: SessionOptions,
    root: Url,
    /// AES key of the current stage: `md5("")` until `Authentification`.
    key: [u8; 16],
    /// IV of the current stage: zeros until `FonctionParametres` answered.
    iv: [u8; 16],
    order: i64,
    credentials: Option<Credentials>,
    login_options: LoginOptions,
    member: Option<Value>,
    logged_in: bool,
    server_clock: Option<(NaiveDateTime, Instant)>,
    last_signature: Value,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("root", &self.root)
            .field("attributes", &self.attributes)
            .field("order", &self.order)
            .field("logged_in", &self.logged_in)
            .finish()
    }
}

impl Session {
    /// Performs steps 1 and 2 of the sequence: fetches the espace page and
    /// calls `FonctionParametres` with a fresh IV.
    pub async fn open(config: SessionConfig) -> Result<Session> {
        Self::open_with(config, &SessionOptions::default()).await
    }

    /// Opens a session with the settings of [`Session::open`] plus
    /// `options` (client identifier, ENT bypass).
    pub async fn open_with(config: SessionConfig, options: &SessionOptions) -> Result<Session> {
        let root = instance_root(&config.url)?;
        let mut session = Session {
            attributes: SessionAttributes::default(),
            params: InstanceParams::default(),
            user_params: Value::Null,
            transport: config.transport.clone(),
            config,
            options: options.clone(),
            root,
            key: md5(b""),
            iv: [0u8; 16],
            order: 1,
            credentials: None,
            login_options: LoginOptions::default(),
            member: None,
            logged_in: false,
            server_clock: None,
            last_signature: Value::Null,
        };
        session.handshake().await?;
        Ok(session)
    }

    /// GETs the espace page and runs `FonctionParametres`. Used by
    /// [`Session::open_with`] and by the automatic re-login.
    async fn handshake(&mut self) -> Result<()> {
        let page = self.config.space.page(self.config.mobile);
        if let Some(lcid) = language_cookie(&self.config.accept_language) {
            self.transport.set_cookie(&self.root, "ielang", &lcid);
        }
        let mut query = PAGE_QUERY.to_owned();
        if self.options.bypass_cas {
            query.push_str("&login=true");
        }
        let url = self
            .root
            .join(&format!("{page}?{query}"))
            .map_err(|e| Error::Protocol(format!("bad espace page URL: {e}")))?;
        let response = self
            .transport
            .request(HttpRequest::get(url))
            .await
            .map_err(|e| Error::Transport(format!("loading the espace page: {e}")))?;
        if response.status != 200 {
            return Err(Error::Http {
                status: response.status,
                body: response
                    .text()
                    .map(|t| t.chars().take(300).collect())
                    .unwrap_or_default(),
            });
        }
        let html = response.text()?;
        self.attributes = html::parse_start_attributes(&html)?;
        self.order = 1;
        self.key = md5(b"");
        self.iv = [0u8; 16];

        // The new IV travels RSA-protected on plain-HTTP instances.
        let iv_material: [u8; 16] = random_bytes(16)
            .as_slice()
            .try_into()
            .expect("16 random bytes");
        let uuid = if self.attributes.rsa_iv {
            base64_encode(&crypto::rsa_encrypt_session_iv(&iv_material)?)
        } else {
            base64_encode(&iv_material)
        };
        let data = json!({
            "Uuid": uuid,
            "identifiantNav": self.options.client_identifier,
        });
        // The answer already uses the new IV.
        let new_iv = md5(&iv_material);
        let encoded = self.encode_data_sec(&json!({ "data": data }))?;
        let answer = self
            .exchange("FonctionParametres", encoded, Some((self.key, new_iv)))
            .await?;
        self.iv = new_iv;
        let data = answer
            .pointer("/dataSec/data")
            .cloned()
            .unwrap_or(Value::Null);
        self.params = InstanceParams::from_fonction_parametres(&data)?;
        self.server_clock = self
            .params
            .demo_date
            .or(self.params.server_date)
            .map(|date| (date, Instant::now()));
        Ok(())
    }

    pub fn attributes(&self) -> &SessionAttributes {
        &self.attributes
    }

    pub fn params(&self) -> &InstanceParams {
        &self.params
    }

    /// `ParametresUtilisateur` `donnees`, available after [`Session::login`].
    pub fn user_params(&self) -> &Value {
        &self.user_params
    }

    /// Instance root every function URL and file URL is relative to, for
    /// example `https://host/pronote/`.
    pub fn root(&self) -> &Url {
        &self.root
    }

    /// The space the session was opened for.
    pub fn space(&self) -> Space {
        self.config.space
    }

    /// True once [`Session::login`] succeeded and until [`Session::logout`].
    pub fn is_logged_in(&self) -> bool {
        self.logged_in
    }

    /// `identifiantNav` the instance assigned to this session, to pass back
    /// as [`SessionOptions::client_identifier`] on the next one.
    pub fn client_identifier(&self) -> Option<&str> {
        self.params.identifiant_nav.as_deref()
    }

    /// The `Signature` block of the last call: unread counts per tab,
    /// notification counters.
    pub fn last_signature(&self) -> &Value {
        &self.last_signature
    }

    /// The member (child) the requests are for on parent spaces: an element
    /// `{"N", "G", "L"}` taken from `ressource.listeRessources`.
    pub fn member(&self) -> Option<&Value> {
        self.member.as_ref()
    }

    /// The children of a parent account, as `ressource.listeRessources`
    /// lists them. Empty on other spaces.
    pub fn children(&self) -> Vec<Value> {
        typed::list_items(
            self.user_params
                .pointer("/ressource/listeRessources")
                .unwrap_or(&Value::Null),
        )
        .to_vec()
    }

    /// Instance time now: the server date of `FonctionParametres` moved
    /// forward by the time elapsed since, or the demonstration date on a
    /// demonstration instance.
    pub fn server_now(&self) -> Option<NaiveDateTime> {
        let (date, at) = self.server_clock?;
        let elapsed = chrono::Duration::from_std(at.elapsed()).ok()?;
        date.checked_add_signed(elapsed)
    }

    /// Logs in and loads `ParametresUtilisateur`. On success the session key
    /// is the one derived during authentication.
    pub async fn login(&mut self, credentials: &Credentials) -> Result<AuthInfo> {
        self.login_with(credentials, &LoginOptions::default()).await
    }

    /// Logs in with a PIN, a device name or a device description that the
    /// credentials do not carry.
    pub async fn login_with(
        &mut self,
        credentials: &Credentials,
        options: &LoginOptions,
    ) -> Result<AuthInfo> {
        let info = self.authenticate(credentials, options).await?;
        self.credentials = Some(credentials.with_mobile_token(info.mobile_token.as_deref()));
        self.login_options = options.clone();
        self.logged_in = true;
        Ok(info)
    }

    /// Runs `Identification`, `Authentification`, the double authentication
    /// and `ParametresUtilisateur`.
    async fn authenticate(
        &mut self,
        credentials: &Credentials,
        options: &LoginOptions,
    ) -> Result<AuthInfo> {
        let mut identifiant = credentials.login().to_owned();
        let mut password = credentials.secret().to_owned();
        let mut pour_ent = false;
        let mut app_uuid = String::new();
        let mut qr_mode = false;
        let mut token_mode = false;
        match credentials {
            // The espace page handed the ENT credentials over; the user's own
            // ones were for the ENT.
            Credentials::Password { pour_ent: true, .. } => {
                identifiant = self.attributes.ent_identifiant.clone().ok_or_else(|| {
                    Error::AuthFailed(
                        "the espace page carried no ENT credentials; run the ENT flow on the same transport first".into(),
                    )
                })?;
                password = self.attributes.ent_password.clone().unwrap_or_default();
                pour_ent = true;
            }
            Credentials::Password { .. } => {}
            Credentials::QrCode { app_uuid: uuid, .. } => {
                app_uuid = uuid.clone();
                qr_mode = true;
            }
            Credentials::MobileToken { app_uuid: uuid, .. } => {
                app_uuid = uuid.clone();
                token_mode = true;
            }
        }
        let appareil = match (&options.device_model, &options.device_platform) {
            (Some(model), Some(platform)) => json!({ "modele": model, "platforme": platform }),
            _ => Value::Null,
        };
        let identification = json!({
            "genreConnexion": 0,
            "genreEspace": self.attributes.space,
            "identifiant": identifiant,
            "pourENT": pour_ent,
            "enConnexionAuto": false,
            "demandeConnexionAuto": false,
            "enConnexionAppliMobile": token_mode,
            "demandeConnexionAppliMobile": qr_mode,
            "demandeConnexionAppliMobileJeton": qr_mode,
            "uuidAppliMobile": app_uuid,
            "loginTokenSAV": "",
            "informationsAppareil": appareil,
        });
        let identified = self
            .call_raw("Identification", Some(identification))
            .await?;
        // The instance names the login of a QR code again.
        if let Some(login) = identified.get("login").and_then(Value::as_str) {
            if !login.is_empty() {
                identifiant = login.to_owned();
            }
        }
        let challenge = identified
            .get("challenge")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::Protocol("Identification returned no challenge".into()))?
            .to_owned();
        let flag = |name: &str| {
            identified.get(name).map_or(false, |v| {
                v.as_i64() == Some(1) || v.as_bool() == Some(true)
            })
        };
        let alea = identified
            .get("alea")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let challenge_key = if pour_ent {
            auth::ent_challenge_key(&alea, &password)
        } else {
            auth::password_challenge_key(
                &identifiant,
                &password,
                &alea,
                flag("modeCompLog"),
                flag("modeCompMdp"),
            )
        };
        let solved = self.encrypt_hex(challenge.as_bytes());
        let authentication = json!({
            "connexion": 0,
            "challenge": solved,
            "espace": self.attributes.space,
        });
        let answer = self
            .call_raw("Authentification", Some(authentication))
            .await?;
        let mut info = auth::parse_auth_response(&answer)?;
        let cle = answer
            .get("cle")
            .and_then(Value::as_str)
            .unwrap_or_default();
        self.key = auth::session_key_from_cle(cle, &challenge_key, &self.iv)?;

        let actions = auth::double_auth_actions(&answer);
        if !actions.is_empty() {
            if let Some(token) = self.double_auth(credentials, &actions, options).await? {
                info.mobile_token = Some(token);
            }
        }
        self.user_params = self
            .call_raw("ParametresUtilisateur", Some(json!({})))
            .await?;
        if self.member.is_none() {
            self.member = self.children().into_iter().next();
        }
        self.enrich_period_genres();
        Ok(info)
    }

    /// Verifies the account PIN and registers the device when the
    /// `actionsDoubleAuth` of the authentication ask for it. Returns the new
    /// mobile token when the instance hands one over.
    async fn double_auth(
        &mut self,
        credentials: &Credentials,
        actions: &[i64],
        options: &LoginOptions,
    ) -> Result<Option<String>> {
        const ONE_TIME: [i64; 4] = [
            double_auth::PERSONALISE_PASSWORD,
            double_auth::CHOOSE_STRATEGY,
            double_auth::CHOOSE_PIN_AND_SOURCE,
            double_auth::RESET_PIN_AND_SOURCE,
        ];
        if actions.iter().any(|action| ONE_TIME.contains(action)) {
            return Err(Error::Unsupported(
                "the account asks for a one-time step (password change, strategy or PIN choice) that only the official client performs; do it there once".into(),
            ));
        }
        let with_pin = actions.contains(&double_auth::ENTER_PIN_AND_SOURCE);
        let with_registration =
            with_pin || actions.contains(&double_auth::ENTER_SOURCE_FOR_NOTIFICATIONS);
        if !with_registration {
            return Ok(None);
        }
        let mut code_pin = None;
        if with_pin {
            let pin = options
                .account_pin
                .as_deref()
                .or(credentials.account_pin())
                .filter(|pin| !pin.is_empty())
                .ok_or(Error::PinRequired)?;
            let code = self.encrypt_hex(pin.as_bytes());
            let answer = self
                .call_raw(
                    "SecurisationCompteDoubleAuth",
                    Some(json!({ "action": 0, "codePin": code })),
                )
                .await?;
            if answer.get("result").and_then(Value::as_bool) != Some(true) {
                return Err(Error::InvalidPin);
            }
            code_pin = Some(code);
        }
        let device_name = options
            .device_name
            .as_deref()
            .or(credentials.device_name())
            .map(str::to_owned);
        let mut registration = json!({
            "action": 3,
            "mode": if with_pin { double_auth_mode::PIN } else { double_auth_mode::NOTIFICATION_ONLY },
            "avecIdentification": device_name.is_some(),
            "strIdentification": device_name.unwrap_or_default(),
        });
        if let Some(code) = code_pin {
            registration["codePin"] = Value::String(code);
        }
        let answer = self
            .call_raw("SecurisationCompteDoubleAuth", Some(registration))
            .await?;
        Ok(answer
            .get("jetonConnexionAppliMobile")
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
            .map(str::to_owned))
    }

    /// Records in each period the genre the tab period lists use, which the
    /// report requests need.
    fn enrich_period_genres(&mut self) {
        let lists = self
            .user_params
            .pointer("/ressource/listeOngletsPourPeriodes")
            .map(typed::list_items)
            .unwrap_or_default();
        let mut genres: Vec<(Value, i64)> = Vec::new();
        for list in lists {
            for period in typed::list_items(list.get("listePeriodes").unwrap_or(&Value::Null)) {
                if let (Some(n), Some(g)) =
                    (period.get("N"), period.get("G").and_then(Value::as_i64))
                {
                    genres.push((n.clone(), g));
                }
            }
        }
        for period in &mut self.params.periods {
            period.tab_genre = genres
                .iter()
                .find(|(n, _)| *n == period.id_value())
                .map(|(_, g)| *g);
        }
    }

    /// Upper-case hex of a text encrypted with the current key and IV, as the
    /// PIN fields travel.
    fn encrypt_hex(&self, text: &[u8]) -> String {
        hex_upper(&aes_encrypt(&self.key, &self.iv, text))
    }

    /// The `dataSec` of a request body: the object itself when the instance
    /// takes plain JSON, otherwise its cipher text as hex.
    fn encode_data_sec(&self, body: &Value) -> Result<Value> {
        if self.attributes.skip_encrypt && self.attributes.skip_compress {
            return Ok(body.clone());
        }
        let text = serde_json::to_vec(body)
            .map_err(|e| Error::Protocol(format!("cannot serialise the payload: {e}")))?;
        let mut bytes = text;
        // Compression works on the hex text of the JSON, then encryption on
        // the compressed bytes.
        if !self.attributes.skip_compress {
            bytes = deflate_raw(hex_lower(&bytes).as_bytes());
        }
        if !self.attributes.skip_encrypt {
            return Ok(Value::String(hex_upper(&aes_encrypt(
                &self.key, &self.iv, &bytes,
            ))));
        }
        Ok(Value::String(hex_upper(&bytes)))
    }

    /// Undoes [`Session::encode_data_sec`] on an answer. `cipher` overrides
    /// key and IV for the answer of `FonctionParametres`.
    fn decode_data_sec(
        &self,
        data_sec: &Value,
        cipher: Option<([u8; 16], [u8; 16])>,
    ) -> Result<Value> {
        let (key, iv) = cipher.unwrap_or((self.key, self.iv));
        let Value::String(hex) = data_sec else {
            return match data_sec {
                Value::Object(_) => Ok(data_sec.clone()),
                _ => Err(Error::Protocol(format!("unexpected dataSec: {data_sec}"))),
            };
        };
        let mut bytes =
            from_hex(hex).ok_or_else(|| Error::Crypto("dataSec is not a hex string".into()))?;
        if !self.attributes.skip_encrypt {
            bytes = aes_decrypt(&key, &iv, &bytes).ok_or_else(|| {
                Error::Crypto("the answer does not decrypt with the session key".into())
            })?;
        }
        if !self.attributes.skip_compress {
            bytes = inflate_raw(&bytes)
                .map_err(|e| Error::Crypto(format!("the answer does not inflate: {e}")))?;
            let hex = String::from_utf8(bytes)
                .map_err(|_| Error::Crypto("the inflated answer is not hex text".into()))?;
            bytes = from_hex(&hex)
                .ok_or_else(|| Error::Crypto("the inflated answer is not hex text".into()))?;
        }
        serde_json::from_slice(&bytes)
            .map_err(|e| Error::Protocol(format!("the decrypted answer is not JSON: {e}")))
    }

    /// The order number as the URL and the `no` field carry it.
    fn order_hex(order: i64, key: &[u8; 16], iv: &[u8; 16]) -> String {
        hex_lower(&aes_encrypt(key, iv, order.to_string().as_bytes()))
    }

    /// Sends one function call and returns the whole answer with `dataSec`
    /// decoded. `cipher` overrides key and IV for the answer of
    /// `FonctionParametres`, which already uses the new IV.
    async fn exchange(
        &mut self,
        function: &str,
        data_sec: Value,
        cipher: Option<([u8; 16], [u8; 16])>,
    ) -> Result<Value> {
        let order = self.order;
        let no = Self::order_hex(order, &self.key, &self.iv);
        let path = format!(
            "appelfonction/{}/{}/{}",
            self.attributes.space, self.attributes.session_id, no
        );
        let url = self
            .root
            .join(&path)
            .map_err(|e| Error::Protocol(format!("bad request URL: {e}")))?;
        let body = json!({
            "session": self.attributes.session_id,
            "no": no,
            "id": function,
            "dataSec": data_sec,
        });
        let request = HttpRequest::post(
            url,
            serde_json::to_vec(&body)
                .map_err(|e| Error::Protocol(format!("cannot serialise the request: {e}")))?,
        )
        .with_header("Content-Type", "application/json");
        let response = self.transport.request(request).await?;
        // The number is spent whatever the server answered: a retry would
        // reuse it and end the session.
        self.order += 2;
        if response.status != 200 {
            return Err(Error::Http {
                status: response.status,
                body: response
                    .text()
                    .map(|t| t.chars().take(300).collect())
                    .unwrap_or_default(),
            });
        }
        let mut answer = response.json()?;
        if let Some(error) = answer.get("Erreur") {
            let text = |name: &str| {
                error
                    .get(name)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            return Err(Error::from_server_error(
                error.get("G").and_then(Value::as_i64).unwrap_or(-1),
                text("Titre"),
                text("Message"),
            ));
        }
        let session = answer.get("session").and_then(Value::as_i64).unwrap_or(0);
        if session != 0 && session != self.attributes.session_id {
            return Err(Error::SessionExpired);
        }
        // The server's number must be ours plus one, which proves key and IV.
        let (key, iv) = cipher.unwrap_or((self.key, self.iv));
        let echoed = answer
            .get("no")
            .and_then(Value::as_str)
            .and_then(|no| from_hex(no))
            .and_then(|no| aes_decrypt(&key, &iv, &no))
            .and_then(|no| String::from_utf8(no).ok())
            .and_then(|no| no.trim().parse::<i64>().ok());
        if echoed != Some(order + 1) {
            return Err(Error::Crypto(format!(
                "the answer's number is not the one expected (sent {order}, expected {} back)",
                order + 1
            )));
        }
        let data_sec = answer.get("dataSec").cloned().unwrap_or(Value::Null);
        let decoded = self.decode_data_sec(&data_sec, cipher)?;
        answer["dataSec"] = decoded;
        Ok(answer)
    }

    /// One call of the login phase: `data` without signature.
    async fn call_raw(&mut self, function: &str, data: Option<Value>) -> Result<Value> {
        let mut body = json!({});
        if let Some(data) = data {
            if !data.is_null() {
                body["data"] = data;
            }
        }
        let encoded = self.encode_data_sec(&body)?;
        let answer = self.exchange(function, encoded, None).await?;
        // A consultation the account has no right for fails inside the
        // signature block.
        if answer
            .pointer("/dataSec/Signature/Erreur")
            .and_then(Value::as_bool)
            == Some(true)
        {
            let message = answer
                .pointer("/dataSec/Signature/MessageErreur")
                .and_then(Value::as_str)
                .unwrap_or("insufficient rights");
            return Err(Error::Refused(message.to_owned()));
        }
        Ok(answer
            .pointer("/dataSec/data")
            .cloned()
            .unwrap_or(Value::Null))
    }

    /// The `Signature` object of a request: the tab, and the member on
    /// parent spaces.
    fn signature(&self, onglet: u32, member: Option<(i64, i64)>) -> Value {
        let mut signature = json!({ "onglet": onglet });
        match member {
            Some((numero, genre)) => signature["membre"] = json!({ "N": numero, "G": genre }),
            None => {
                if let Some(member) = &self.member {
                    signature["membre"] = member.clone();
                }
            }
        }
        signature
    }

    /// Sends a request and returns the `dataSec.data` object.
    ///
    /// Retries once with a fresh login when the server reports an expired
    /// session, when the credentials are stored in the session.
    pub async fn call(&mut self, request: Request) -> Result<Value> {
        self.call_detailed(request).await.map(|reply| reply.data)
    }

    /// Sends a request and returns everything the call returned. Retries
    /// once with a fresh login when the server reports an expired session.
    pub async fn call_detailed(&mut self, request: Request) -> Result<Reply> {
        if !self.logged_in {
            return Err(Error::AuthFailed("the session is not logged in".into()));
        }
        match self.call_request(&request).await {
            Err(error) if error.is_session_lost() && self.credentials.is_some() => {
                self.relogin().await?;
                self.call_request(&request).await
            }
            other => other,
        }
    }

    async fn call_request(&mut self, request: &Request) -> Result<Reply> {
        let mut body =
            json!({ "Signature": self.signature(request.onglet.unwrap_or(0), request.member) });
        if !request.data.is_null() {
            body["data"] = request.data.clone();
        }
        let encoded = self.encode_data_sec(&body)?;
        let answer = self.exchange(request.function, encoded, None).await?;
        // A refused consultation fails inside the signature block; a refused
        // saisie is reported at the top level.
        if answer
            .pointer("/dataSec/Signature/Erreur")
            .and_then(Value::as_bool)
            == Some(true)
        {
            let message = answer
                .pointer("/dataSec/Signature/MessageErreur")
                .and_then(Value::as_str)
                .unwrap_or("insufficient rights");
            return Err(Error::Refused(message.to_owned()));
        }
        if let Some(report) = answer.get("RapportSaisie") {
            let failed = report.get("_erreurSaisie_").map_or(false, |v| {
                v.as_bool() == Some(true) || v.as_i64() == Some(1)
            });
            if failed {
                let messages: Vec<&str> = report
                    .get("_messagesErreur_")
                    .and_then(Value::as_array)
                    .map(|items| items.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                return Err(Error::Refused(if messages.is_empty() {
                    "the server refused the change".to_owned()
                } else {
                    messages.join("\n")
                }));
            }
        }
        let signature = answer
            .pointer("/dataSec/Signature")
            .cloned()
            .unwrap_or(Value::Null);
        self.last_signature = signature.clone();
        Ok(Reply {
            data: answer
                .pointer("/dataSec/data")
                .cloned()
                .unwrap_or(Value::Null),
            signature,
            files: answer
                .pointer("/dataNonSec/fichiers")
                .and_then(Value::as_array)
                .map(|files| {
                    files
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
        })
    }

    /// Selects the child the next requests are for, on parent spaces. `member`
    /// is an element of [`Session::children`].
    pub fn select_member(&mut self, member: Value) {
        self.member = Some(member);
    }

    /// Starts over with the stored credentials: new espace page, new
    /// `FonctionParametres`, new authentication.
    async fn relogin(&mut self) -> Result<()> {
        let credentials = self.credentials.clone().ok_or(Error::SessionExpired)?;
        let options = self.login_options.clone();
        self.handshake().await?;
        self.authenticate(&credentials, &options).await?;
        self.logged_in = true;
        Ok(())
    }

    /// `Navigation` on tab 7, which the web client sends after two minutes
    /// of inactivity to keep the session alive. Logs in again once when the
    /// session was lost meanwhile.
    pub async fn keepalive(&mut self) -> Result<()> {
        if !self.logged_in {
            return Err(Error::AuthFailed("the session is not logged in".into()));
        }
        let request = Request::new("Navigation", 7, json!({ "onglet": 7, "ongletPrec": 7 }));
        match self.call_request(&request).await {
            Ok(_) => Ok(()),
            Err(error) if error.is_session_lost() && self.credentials.is_some() => {
                self.relogin().await?;
                self.call_request(&request).await.map(|_| ())
            }
            Err(error) => Err(error),
        }
    }

    /// `SaisieDeconnexion`, then drops the session. A session the server
    /// already forgot counts as logged out.
    pub async fn logout(mut self) -> Result<()> {
        if !self.logged_in {
            return Ok(());
        }
        let request = Request::new("SaisieDeconnexion", 7, Value::Null);
        match self.call_request(&request).await {
            Ok(_) | Err(Error::SessionExpired) => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// Downloads a file the instance handed out, such as the `url` of a
    /// `GenerationPDF` answer: absolute, or relative to the instance root.
    pub async fn download(&self, url: &str) -> Result<Vec<u8>> {
        let url = self
            .root
            .join(url)
            .map_err(|e| Error::Protocol(format!("bad file URL `{url}`: {e}")))?;
        let response = self.transport.request(HttpRequest::get(url)).await?;
        if response.status != 200 {
            return Err(Error::Http {
                status: response.status,
                body: response
                    .text()
                    .map(|t| t.chars().take(300).collect())
                    .unwrap_or_default(),
            });
        }
        Ok(response.body)
    }
}
