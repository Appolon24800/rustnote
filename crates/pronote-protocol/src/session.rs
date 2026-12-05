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
use std::sync::atomic::{AtomicU64, Ordering};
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
    /// Choose the `mobile.` espace page.
    pub mobile: bool,
    /// Legacy configuration field. Set the network user agent on the
    /// transport builder.
    pub user_agent: String,
    /// Language used for the `ielang` cookie sent to the instance. Configure
    /// the HTTP `Accept-Language` header on the transport builder.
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
    /// Genre (`G`) of the period in the period lists the tabs carry
    /// (`listeOngletsPourPeriodes` of `ParametresUtilisateur`). Grades,
    /// evaluations, attendance and reports are sent with this genre, which
    /// differs from the one `FonctionParametres` gives on recent instances.
    /// Filled after [`Session::login`]; `None` when no tab lists the period.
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
#[derive(Clone, Default)]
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
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AuthInfo {
    /// Display name, for example "PARENT Fanny".
    pub label: String,
    pub last_connection: Option<String>,
    /// `jetonConnexionAppliMobile`: reusable password token for QR and
    /// mobile-token logins.
    #[serde(skip_serializing, default)]
    pub mobile_token: Option<String>,
    /// The account requires PIN verification before data can be read.
    pub needs_pin: bool,
}

/// How to authenticate.
#[derive(Clone)]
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
#[derive(Clone, Default, PartialEq, Eq)]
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
    /// Allow cleartext requests to this instance. This is unsafe: a network
    /// observer can read or change credentials and session data. Defaults to false.
    pub allow_insecure_http: bool,
}

/// Options of [`Session::login_with`].
#[derive(Clone, Default, PartialEq, Eq)]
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
    /// Authorizes the device-registration write if the server asks for it.
    /// Automatic re-login never uses this permission.
    pub register_device: bool,
}

/// Successful write metadata from the decoded `RapportSaisie` block.
#[derive(Clone, PartialEq)]
pub struct WriteReport {
    /// Function-specific fields, such as a created object or a notice.
    pub raw: Value,
    /// Optional warning text for the caller to handle.
    pub warning: Option<WriteWarning>,
}

/// A non-fatal notice accompanying a write response.
#[derive(Clone, PartialEq, Eq)]
pub struct WriteWarning {
    pub title: Option<String>,
    pub message: String,
}

/// Everything a call returned: `dataSec.data`, the `Signature` block (unread
/// counts, notifications) and the files the server sent beside the data.
#[derive(Clone, Default, PartialEq)]
pub struct Reply {
    pub data: Value,
    pub signature: Value,
    pub files: Vec<String>,
    pub rapport_saisie: Option<WriteReport>,
}

/// A request to a PRONOTE function.
#[derive(Clone)]
pub struct Request {
    /// Function name, for example `PageEmploiDuTemps`.
    pub function: &'static str,
    /// Tab (`onglet`) number sent as the signature.
    pub onglet: Option<u32>,
    /// Payload placed under `data`.
    pub data: Value,
    /// For parent accounts: `(N, G)` of the child the request is for, sent
    /// as written: a number on instances that use numbers, otherwise the
    /// opaque `"<table>#<key>"` string. Wins over the session's selected
    /// member ([`Session::select_member`]).
    pub member: Option<(Value, i64)>,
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

    /// Whether this function and payload are known to be read-only.
    pub fn is_consultation(&self) -> bool {
        match self.function {
            "PageAccueil"
            | "PageEmploiDuTemps"
            | "PageEmploiDuTemps_DomainePresence"
            | "RessourceEDT"
            | "PageCahierDeTexte"
            | "DernieresNotes"
            | "PageReleve"
            | "ListePeriodes"
            | "ListeServices"
            | "MethodeCalculMoyenne"
            | "ListeAppreciations"
            | "PageBulletins"
            | "BulletinCompetences"
            | "DernieresEvaluations"
            | "DetailEvaluationsCompetences"
            | "ListePaliers"
            | "ListeTousPiliersDeCompetence"
            | "ListeTousLesThemes"
            | "PagePresence"
            | "ListeConvocationsEleve"
            | "ListeMessagerie"
            | "ListeRessourcesPourCommunication"
            | "PreferenceMessagerie"
            | "PageActualites"
            | "PageMenus"
            | "PageEquipePedagogique"
            | "PageInfosPerso"
            | "FicheEleve"
            | "PageAgenda" => true,
            "ListeMessages" => {
                self.data.get("marquerCommeLu").and_then(Value::as_bool) == Some(false)
            }
            "CentraleNotifications" => {
                self.data.is_null() || self.data.as_object().is_some_and(|data| data.is_empty())
            }
            _ => false,
        }
    }

    /// Sets the child for parent accounts and returns the request.
    pub fn with_member(mut self, numero: impl Into<Value>, genre: i64) -> Self {
        self.member = Some((numero.into(), genre));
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

fn comparison_flag(value: &Value) -> bool {
    value.as_i64().is_some_and(|number| number != 0) || value.as_bool() == Some(true)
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

static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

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
    // Set before an await that can consume an order. Only a verified reply
    // permits another numbered request on this session.
    wire_usable: bool,
    generation: u64,
    recovered: bool,
    credentials: Option<Credentials>,
    re_enrollment_needed: bool,
    login_options: LoginOptions,
    member: Option<Value>,
    logged_in: bool,
    server_clock: Option<(NaiveDateTime, Instant)>,
    last_signature: Value,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("space", &self.config.space)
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
        crate::transport::validate_http_url(&config.url, options.allow_insecure_http)?;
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
            wire_usable: true,
            generation: NEXT_GENERATION.fetch_add(1, Ordering::Relaxed),
            recovered: false,
            credentials: None,
            re_enrollment_needed: false,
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
        let expected_space = self.config.space.genre(self.config.mobile);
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
            .request(HttpRequest::get(url.clone()).for_instance(self.options.allow_insecure_http))
            .await?;
        if response.final_url.origin() != url.origin() || response.final_url.path() != url.path() {
            return Err(Error::UnsafeDestination);
        }
        if std::str::from_utf8(&response.body).is_ok_and(html::is_ip_suspended) {
            return Err(Error::IpSuspended);
        }
        if response.status != 200 {
            return Err(Error::Http {
                status: response.status,
                body: String::new(),
            });
        }
        let html = response.text()?;
        self.attributes = html::parse_start_attributes(&html)?;
        if self.attributes.space != expected_space || self.attributes.session_id <= 0 {
            return Err(Error::Protocol(
                "the espace page carries an invalid session or space".into(),
            ));
        }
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
        self.logged_in && self.wire_usable
    }

    /// Identifies the current session when using references from its replies.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Returns the current mobile token and stable device UUID for per-account
    /// credential storage. The token can change after a successful re-login.
    pub fn mobile_token(&self) -> Option<(&str, &str)> {
        match self.credentials.as_ref()? {
            Credentials::MobileToken {
                token, app_uuid, ..
            } => Some((token, app_uuid)),
            _ => None,
        }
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
        if self.order != 3 || !self.wire_usable {
            self.wire_usable = false;
            let mut replacement = Self::open_with(self.config.clone(), &self.options).await?;
            let info = replacement.finish_login(credentials, options).await?;
            if self.logged_in {
                replacement.require_fresh_references();
            }
            *self = replacement;
            return Ok(info);
        }
        self.finish_login(credentials, options).await
    }

    async fn finish_login(
        &mut self,
        credentials: &Credentials,
        options: &LoginOptions,
    ) -> Result<AuthInfo> {
        let info = self.authenticate(credentials, options).await?;
        self.re_enrollment_needed =
            matches!(credentials, Credentials::QrCode { .. }) && info.mobile_token.is_none();
        self.credentials = if self.re_enrollment_needed {
            None
        } else if matches!(credentials, Credentials::Password { pour_ent: true, .. }) {
            // Ent credentials are for the issuer. Re-login uses the instance
            // cookie and a new pair of delegated credentials.
            Some(Credentials::Password {
                identifiant: String::new(),
                password: String::new(),
                pour_ent: true,
            })
        } else {
            let mut retained = credentials.with_mobile_token(info.mobile_token.as_deref());
            match &mut retained {
                Credentials::QrCode { account_pin, .. }
                | Credentials::MobileToken { account_pin, .. } => *account_pin = None,
                Credentials::Password { .. } => {}
            }
            Some(retained)
        };
        self.login_options = LoginOptions {
            register_device: false,
            account_pin: None,
            ..options.clone()
        };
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
        let pour_ent = matches!(credentials, Credentials::Password { pour_ent: true, .. });
        let delegated = if pour_ent {
            if self.attributes.delegated_credentials().is_none() {
                return Err(Error::AuthFailed(
                    "the espace page carries no complete delegated credentials".into(),
                ));
            }
            self.attributes
                .ent_identifiant
                .take()
                .zip(self.attributes.ent_password.take())
        } else {
            None
        };
        let (mut identifiant, password) = delegated
            .as_ref()
            .map(|(login, password)| (login.as_str(), password.as_str()))
            .unwrap_or_else(|| (credentials.login(), credentials.secret()));
        let app_uuid = credentials.app_uuid().unwrap_or_default();
        let qr_mode = matches!(credentials, Credentials::QrCode { .. });
        let token_mode = matches!(credentials, Credentials::MobileToken { .. });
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
        // Mobile enrollment can supply the account's canonical login.
        if qr_mode || token_mode {
            if let Some(login) = identified
                .get("login")
                .and_then(Value::as_str)
                .filter(|login| !login.is_empty())
            {
                identifiant = login;
            }
        }
        let challenge = identified
            .get("challenge")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::Protocol("Identification returned no challenge".into()))?
            .to_owned();
        let flag = |name: &str| identified.get(name).is_some_and(comparison_flag);
        let alea = identified
            .get("alea")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let challenge_key = if pour_ent {
            auth::ent_challenge_key(&alea, password)
        } else {
            auth::password_challenge_key(
                identifiant,
                password,
                &alea,
                flag("modeCompLog"),
                flag("modeCompMdp"),
            )
        };
        drop(delegated);
        let solved = hex_upper(&aes_encrypt(&challenge_key, &self.iv, challenge.as_bytes()));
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

        let actions = auth::checked_double_auth_actions(&answer)?;
        if !actions.is_empty() {
            if let Some(token) = self.double_auth(credentials, &actions, options).await? {
                info.mobile_token = Some(token);
            }
        }
        // The client sends neither a signature nor data with this call.
        self.user_params = self.call_raw("ParametresUtilisateur", None).await?;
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
            match answer.get("result").and_then(Value::as_bool) {
                Some(true) => {}
                Some(false) => return Err(Error::InvalidPin),
                None => {
                    return Err(Error::MalformedReply {
                        function: "SecurisationCompteDoubleAuth",
                        status: 200,
                    })
                }
            }
            code_pin = Some(code);
        }
        if !options.register_device {
            return Err(Error::DeviceRegistrationRequired);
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
        let function = "SecurisationCompteDoubleAuth";
        let unknown = || Error::WriteOutcomeUnknown { function };
        let answer = self
            .call_raw(function, Some(registration))
            .await
            .map_err(|error| {
                if error.is_delivery_uncertain() {
                    unknown()
                } else {
                    error
                }
            })?;
        let token = match answer.get("jetonConnexionAppliMobile") {
            Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
            None | Some(Value::Null) => None,
            Some(_) => return Err(unknown()),
        };
        match answer.get("result") {
            Some(Value::Bool(true)) => Ok(token),
            Some(Value::Bool(false)) => Err(Error::Refused("device registration refused".into())),
            None if token.is_some() => Ok(token),
            _ => Err(unknown()),
        }
    }

    /// Records in each period the genre the tab period lists use, which the
    /// grades, attendance and report requests need. The lists hang on the
    /// account or, on the parent space, on the selected child.
    fn enrich_period_genres(&mut self) {
        let lists = self
            .member
            .as_ref()
            .and_then(|member| member.get("listeOngletsPourPeriodes"))
            .or_else(|| {
                self.user_params
                    .pointer("/ressource/listeOngletsPourPeriodes")
            })
            .filter(|lists| !lists.is_null())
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
        if self.attributes.skip_encrypt {
            return Ok(body.clone());
        }
        let text = serde_json::to_vec(body)
            .map_err(|_| Error::Protocol("cannot serialise the request payload".into()))?;
        let bytes = if self.attributes.skip_compress {
            text
        } else {
            // The sender compresses the hex encoding of the JSON bytes.
            deflate_raw(hex_lower(&text).as_bytes())
        };
        Ok(Value::String(hex_upper(&aes_encrypt(
            &self.key, &self.iv, &bytes,
        ))))
    }

    /// Decodes an inbound payload. Compressed replies inflate to JSON bytes.
    /// `cipher` overrides the key and IV for `FonctionParametres`.
    fn decode_data_sec(
        &self,
        data_sec: &Value,
        cipher: Option<([u8; 16], [u8; 16])>,
    ) -> Result<Value> {
        let (key, iv) = cipher.unwrap_or((self.key, self.iv));
        if self.attributes.skip_encrypt && self.attributes.skip_compress {
            return data_sec
                .as_object()
                .map(|object| Value::Object(object.clone()))
                .ok_or_else(|| Error::Protocol("expected a clear dataSec object".into()));
        }
        let Value::String(hex) = data_sec else {
            return Err(Error::Protocol("expected an encoded dataSec string".into()));
        };
        if !self.attributes.skip_compress && hex.len() > (crypto::MAX_DEFLATE_INPUT + 16) * 2 {
            return Err(Error::ResponseTooLarge {
                limit: crypto::MAX_DEFLATE_INPUT,
            });
        }
        let mut bytes =
            from_hex(hex).ok_or_else(|| Error::Crypto("invalid encoded reply".into()))?;
        if !self.attributes.skip_encrypt {
            bytes = aes_decrypt(&key, &iv, &bytes)
                .ok_or_else(|| Error::Crypto("invalid encoded reply".into()))?;
        }
        if !self.attributes.skip_compress {
            bytes =
                inflate_raw(&bytes).map_err(|_| Error::Crypto("invalid encoded reply".into()))?;
        }
        serde_json::from_slice::<serde_json::Map<String, Value>>(&bytes)
            .map(Value::Object)
            .map_err(|_| Error::Crypto("invalid encoded reply".into()))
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
        function: &'static str,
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
            url.clone(),
            serde_json::to_vec(&body)
                .map_err(|e| Error::Protocol(format!("cannot serialise the request: {e}")))?,
        )
        .with_header("Content-Type", "application/json")
        .for_instance(self.options.allow_insecure_http)
        .following_redirects(false);
        self.order = order
            .checked_add(2)
            .ok_or_else(|| Error::Protocol("request order exhausted".into()))?;
        self.wire_usable = false;
        let response = self.transport.request(request).await?;
        if response.final_url != url {
            return Err(Error::UnsafeDestination);
        }
        let suspended = || std::str::from_utf8(&response.body).is_ok_and(html::is_ip_suspended);
        if response.status != 200 {
            if suspended() {
                return Err(Error::IpSuspended);
            }
            return Err(Error::Http {
                status: response.status,
                body: String::new(),
            });
        }
        let malformed = || Error::MalformedReply {
            function,
            status: response.status,
        };
        let mut answer = response.json().map_err(|_| {
            if suspended() {
                Error::IpSuspended
            } else {
                malformed()
            }
        })?;
        let unnumbered_error = answer
            .as_object()
            .is_some_and(|fields| fields.len() == 1 && fields.contains_key("Erreur"));
        if !unnumbered_error {
            if answer.get("session").and_then(Value::as_i64) != Some(self.attributes.session_id)
                || answer.get("id").and_then(Value::as_str) != Some(function)
            {
                return Err(malformed());
            }
            // The server's number must be ours plus one, which proves key and IV.
            let (key, iv) = cipher.unwrap_or((self.key, self.iv));
            let echoed = answer
                .get("no")
                .and_then(Value::as_str)
                .filter(|text| text.len() <= 64)
                .and_then(from_hex)
                .and_then(|no| aes_decrypt(&key, &iv, &no))
                .and_then(|no| String::from_utf8(no).ok())
                .and_then(|no| no.trim().parse::<i64>().ok());
            if echoed != Some(order + 1) {
                return Err(Error::Crypto(format!(
                    "{function} returned an invalid order (HTTP {})",
                    response.status
                )));
            }
        }
        if let Some(error) = answer.get("Erreur") {
            let code = error
                .get("G")
                .and_then(Value::as_i64)
                .ok_or_else(malformed)?;
            let error = Error::from_server_error(code, "", "");
            self.wire_usable = !unnumbered_error && !error.is_session_lost();
            return Err(error);
        }
        let data_sec = answer.get("dataSec").cloned().unwrap_or(Value::Null);
        let decoded = self.decode_data_sec(&data_sec, cipher)?;
        answer["dataSec"] = decoded;
        self.wire_usable = true;
        Ok(answer)
    }

    /// One call of the login phase: `data` without signature.
    async fn call_raw(&mut self, function: &'static str, data: Option<Value>) -> Result<Value> {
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
            return Err(Error::Refused(format!("{function} refused (HTTP 200)")));
        }
        Ok(answer
            .pointer("/dataSec/data")
            .cloned()
            .unwrap_or(Value::Null))
    }

    /// The `Signature` object of a request: the tab, and on parent spaces
    /// the child as a reference made of its `N` and `G`, the way the
    /// official client writes it.
    fn signature(&self, onglet: u32, member: Option<(Value, i64)>) -> Value {
        let mut signature = json!({ "onglet": onglet });
        match member {
            Some((numero, genre)) => signature["membre"] = json!({ "N": numero, "G": genre }),
            None => {
                if let Some(member) = &self.member {
                    let mut reference = json!({ "N": member["N"] });
                    if let Some(genre) = member.get("G") {
                        reference["G"] = genre.clone();
                    }
                    signature["membre"] = reference;
                }
            }
        }
        signature
    }

    /// Sends a request and returns the `dataSec.data` object.
    ///
    /// Only known consultations can be retried after a fresh login.
    pub async fn call(&mut self, request: Request) -> Result<Value> {
        self.call_detailed(request).await.map(|reply| reply.data)
    }

    /// Sends a request and returns the detailed reply. Only known
    /// consultations can be retried after a fresh login.
    pub async fn call_detailed(&mut self, request: Request) -> Result<Reply> {
        if !self.logged_in {
            return Err(Error::AuthFailed("the session is not logged in".into()));
        }
        let can_replay = self.can_replay(&request);
        if !self.wire_usable {
            if self.re_enrollment_needed {
                return Err(Error::ReEnrollmentRequired);
            }
            if !request.is_consultation() || self.credentials.is_none() {
                return Err(Error::SessionExpired);
            }
            return self.recover_consultation(&request, can_replay).await;
        }
        if self.recovered && !can_replay {
            return Err(Error::StaleReference);
        }
        match self.call_request(&request).await {
            Err(error) if error.is_session_lost() && self.re_enrollment_needed => {
                Err(Error::ReEnrollmentRequired)
            }
            Err(error)
                if request.is_consultation()
                    && error.is_session_lost()
                    && !matches!(error, Error::StaleReferenceOnServer { .. })
                    && self.credentials.is_some() =>
            {
                self.recover_consultation(&request, can_replay).await
            }
            other => other,
        }
    }

    fn can_replay(&self, request: &Request) -> bool {
        request.is_consultation()
            && self.space() != Space::Parent
            && request.member.is_none()
            && (request.data.is_null()
                || request.data.as_object().is_some_and(|data| {
                    data.is_empty()
                        || (request.function == "PageMenus"
                            && data.len() == 1
                            && data.get("date").is_some_and(Value::is_string))
                }))
    }

    async fn recover_consultation(&mut self, request: &Request, can_replay: bool) -> Result<Reply> {
        self.relogin().await?;
        if !can_replay {
            return Err(Error::StaleReference);
        }
        self.call_request(request).await
    }

    /// Sends a request exactly once and returns the `dataSec.data` object.
    ///
    /// Never signs in again and never replays. Writes use it: once a request
    /// has left, its outcome is unknown, and sending it twice could post a
    /// message twice.
    pub async fn call_once(&mut self, request: Request) -> Result<Value> {
        self.call_detailed_once(request)
            .await
            .map(|reply| reply.data)
    }

    /// Sends a request exactly once and returns everything the call
    /// returned. Never signs in again and never replays.
    pub async fn call_detailed_once(&mut self, request: Request) -> Result<Reply> {
        if !self.logged_in {
            return Err(Error::AuthFailed("the session is not logged in".into()));
        }
        if !self.wire_usable {
            return Err(Error::SessionExpired);
        }
        if self.recovered && !self.can_replay(&request) {
            return Err(Error::StaleReference);
        }
        self.call_request(&request).await
    }

    /// Sends a request built from this session's replies, checking its
    /// generation before sending. This call does not sign in again.
    pub async fn call_detailed_in_generation(
        &mut self,
        request: Request,
        generation: u64,
    ) -> Result<Reply> {
        if generation != self.generation || !self.is_logged_in() {
            return Err(Error::StaleReference);
        }
        self.call_request(&request).await
    }

    async fn call_request(&mut self, request: &Request) -> Result<Reply> {
        if self.space() == Space::Parent {
            let children = self.children();
            if let Some((id, kind)) = &request.member {
                if !children
                    .iter()
                    .any(|child| child.get("N") == Some(id) && child["G"].as_i64() == Some(*kind))
                {
                    return Err(Error::StaleReference);
                }
            } else if self.member.is_none() && (self.recovered || !children.is_empty()) {
                return Err(Error::StaleReference);
            }
        }
        let mut body = json!({ "Signature": self.signature(request.onglet.unwrap_or(0), request.member.clone()) });
        if !request.data.is_null() {
            body["data"] = request.data.clone();
        }
        let encoded = self.encode_data_sec(&body)?;
        let answer = self
            .exchange(request.function, encoded, None)
            .await
            .map_err(|error| {
                if !request.is_consultation() && error.is_delivery_uncertain() {
                    Error::WriteOutcomeUnknown {
                        function: request.function,
                    }
                } else {
                    error
                }
            })?;
        let report = answer
            .pointer("/dataSec/RapportSaisie")
            .filter(|value| !value.is_null());
        let flag = |value: Option<&Value>| -> Result<bool> {
            match value {
                None | Some(Value::Null) => Ok(false),
                Some(Value::Bool(value)) => Ok(*value),
                Some(Value::Number(value)) if value.as_u64() == Some(0) => Ok(false),
                Some(Value::Number(value)) if value.as_u64() == Some(1) => Ok(true),
                _ if request.is_consultation() => Err(Error::MalformedReply {
                    function: request.function,
                    status: 200,
                }),
                _ => Err(Error::WriteOutcomeUnknown {
                    function: request.function,
                }),
            }
        };
        if flag(answer.pointer("/dataSec/Signature/Erreur"))?
            || flag(report.and_then(|report| report.get("_erreurSaisie_")))?
            || (request.function == "SaisieParametresiCal"
                && report
                    .and_then(|report| report.get("message"))
                    .and_then(Value::as_str)
                    .is_some_and(|text| !text.is_empty()))
        {
            return Err(Error::Refused(format!(
                "{} refused (HTTP 200)",
                request.function
            )));
        }
        let rapport_saisie = if let Some(report) = report {
            if !report.is_object() {
                return Err(Error::WriteOutcomeUnknown {
                    function: request.function,
                });
            }
            if let Some(messages) = report
                .get("_messagesErreur_")
                .filter(|value| !value.is_null())
            {
                return if messages
                    .as_array()
                    .is_some_and(|items| items.iter().all(Value::is_string))
                {
                    Err(Error::WriteCancelled {
                        function: request.function,
                    })
                } else {
                    Err(Error::WriteOutcomeUnknown {
                        function: request.function,
                    })
                };
            }
            let warning = report
                .get("messageCorps")
                .or_else(|| report.get("messageToast"))
                .and_then(Value::as_str)
                .filter(|message| !message.is_empty())
                .map(|message| WriteWarning {
                    title: report
                        .get("messageTitre")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    message: message.to_owned(),
                });
            Some(WriteReport {
                raw: report.clone(),
                warning,
            })
        } else {
            None
        };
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
            rapport_saisie,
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
    /// is an element of [`Session::children`]. The genre the periods take in
    /// requests is read again from that child's period lists.
    pub fn select_member(&mut self, member: Value) {
        self.member = self.children().into_iter().find(|child| {
            child.get("N").is_some() && child["N"] == member["N"] && child["G"] == member["G"]
        });
        self.enrich_period_genres();
    }

    /// Starts over with the stored credentials: new espace page, new
    /// `FonctionParametres`, new authentication.
    async fn relogin(&mut self) -> Result<()> {
        self.wire_usable = false;
        let credentials = self.credentials.as_ref().ok_or(Error::SessionExpired)?;
        let mut replacement = Self::open_with(self.config.clone(), &self.options).await?;
        replacement
            .finish_login(credentials, &self.login_options)
            .await?;
        replacement.require_fresh_references();
        *self = replacement;
        Ok(())
    }

    fn require_fresh_references(&mut self) {
        self.recovered = true;
        self.member = None;
        self.enrich_period_genres();
    }

    /// Sends `Navigation` on tab 7 to keep the current session alive.
    pub async fn keepalive(&mut self) -> Result<()> {
        if !self.logged_in {
            return Err(Error::AuthFailed("the session is not logged in".into()));
        }
        if !self.wire_usable {
            return Err(Error::SessionExpired);
        }
        self.call_detailed_in_generation(
            Request::new("Navigation", 7, json!({ "onglet": 7, "ongletPrec": 7 })),
            self.generation,
        )
        .await
        .map(|_| ())
    }

    /// `SaisieDeconnexion`, then drops the session. A session the server
    /// already forgot counts as logged out.
    /// `SaisieDeconnexion`, then drops the session. The call goes out with
    /// neither a signature nor data, as both mobile clients send it. A
    /// session the server already forgot counts as logged out.
    pub async fn logout(mut self) -> Result<()> {
        if !self.is_logged_in() {
            return Ok(());
        }
        match self.call_raw("SaisieDeconnexion", None).await {
            Ok(_) => Ok(()),
            Err(error) if error.is_session_expired() => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// Downloads a file from the exact instance origin, such as a
    /// `GenerationPDF` result. The request and all redirects stay on that origin.
    pub async fn download(&self, url: &str) -> Result<Vec<u8>> {
        let url = self
            .root
            .join(url)
            .map_err(|_| Error::Protocol("invalid file URL".into()))?;
        self.validate_file_url(&url)?;
        let response = self
            .transport
            .request(
                HttpRequest::get(url)
                    .for_instance(self.options.allow_insecure_http)
                    .for_file(),
            )
            .await?;
        self.validate_file_url(&response.final_url)?;
        if response.status != 200 {
            return Err(Error::Http {
                status: response.status,
                body: String::new(),
            });
        }
        Ok(response.body)
    }

    fn validate_file_url(&self, url: &Url) -> Result<()> {
        crate::transport::validate_http_url(url, self.options.allow_insecure_http)?;
        if url.origin() != self.root.origin() {
            return Err(Error::UnsafeDestination);
        }
        if url
            .path()
            .strip_prefix(self.root.path())
            .is_some_and(|path| path.starts_with("FichiersExternes/"))
        {
            let mut session = url
                .query_pairs()
                .filter(|(key, _)| key.eq_ignore_ascii_case("session"));
            if !self.is_logged_in()
                || session.next().and_then(|(_, id)| id.parse::<i64>().ok())
                    != Some(self.attributes.session_id)
                || session.next().is_some()
            {
                return Err(Error::StaleReference);
            }
        }
        Ok(())
    }

    /// URL that downloads a file published in this session: an attachment
    /// (`ListePieceJointe` item, `{"N", "G", "L"}`) of a lesson, a homework
    /// item or a message. `G` is `1` for a file and `0` for a stored link,
    /// which the instance answers with its target. The reference travels
    /// encrypted with the session key, so the URL is valid until the session
    /// ends. Fetch it with [`Session::download`]. Cloud, kiosk and video
    /// attachments (`G` 2 to 4) open through their own services and have no
    /// download URL.
    pub fn attachment_url(&self, attachment: &Value) -> Result<Url> {
        if self.recovered {
            return Err(Error::StaleReference);
        }
        self.attachment_url_in_generation(attachment, self.generation)
    }

    /// Builds an attachment URL from a reference read in the supplied session
    /// generation.
    pub fn attachment_url_in_generation(&self, attachment: &Value, generation: u64) -> Result<Url> {
        if generation != self.generation || !self.is_logged_in() {
            return Err(Error::StaleReference);
        }
        /// A stored link: the path segment is the literal `link`.
        const LINK: i64 = 0;
        /// A file of the instance.
        const FILE: i64 = 1;
        let piece = typed::untyped(attachment);
        let reference = piece
            .get("N")
            .and_then(Value::as_str)
            .filter(|n| !n.is_empty())
            .ok_or_else(|| Error::Protocol("the attachment has no reference".into()))?;
        let name = match piece.get("G").and_then(Value::as_i64) {
            Some(LINK) => "link".to_owned(),
            Some(FILE) => {
                decode_entities(piece.get("L").and_then(Value::as_str).unwrap_or_default())
            }
            Some(kind) => {
                return Err(Error::Unsupported(format!(
                    "attachments of kind {kind} have no download URL"
                )))
            }
            None => return Err(Error::Protocol("the attachment has no kind".into())),
        };
        if name.is_empty() {
            return Err(Error::Protocol("the attachment has no file name".into()));
        }
        // The compact JSON the official client encrypts, in its key order.
        let json = format!(
            "{{\"N\":{},\"Actif\":true}}",
            serde_json::to_string(reference)
                .map_err(|e| Error::Protocol(format!("cannot serialise the reference: {e}")))?
        );
        let token = hex_lower(&aes_encrypt(&self.key, &self.iv, json.as_bytes()));
        let path = format!(
            "FichiersExternes/{token}/{}?Session={}",
            encode_segment(&name),
            self.attributes.session_id
        );
        self.root
            .join(&path)
            .map_err(|e| Error::Protocol(format!("bad attachment URL: {e}")))
    }
}

/// Removes the five HTML entities the official client removes from a file
/// label before it builds the file URL.
fn decode_entities(label: &str) -> String {
    label
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&amp;", "&")
}

/// Percent-encodes `text` as one URL path segment: letters, digits and
/// `-._~` stay, every other byte of its UTF-8 form travels as `%XX`.
fn encode_segment(text: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            other => {
                out.push('%');
                out.push(HEX[(other >> 4) as usize] as char);
                out.push(HEX[(other & 0xf) as usize] as char);
            }
        }
    }
    out
}

redacted_debug!(
    InstanceParams,
    AuthInfo,
    Credentials,
    SessionOptions,
    LoginOptions,
    Reply,
    Request,
    WriteReport,
    WriteWarning
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::base64_decode;
    use crate::transport::{Method, MockReply, MockTransport};
    use std::sync::Mutex;

    const ROOT: &str = "https://inst.test/pronote";
    const CHALLENGE: &str = "3363DD1D56CC32C85ABBF9A40D353BC6";
    const PIN: &str = "1234";

    /// What the fake instance remembers between requests.
    #[derive(Default)]
    struct FakeState {
        session_id: i64,
        espace: i64,
        /// Extra attributes of the `Start` call, as JavaScript text.
        flags: String,
        /// RSA-protected IV asked by the page.
        rsa: bool,
        key: [u8; 16],
        iv: [u8; 16],
        order: i64,
        encrypt: bool,
        compress: bool,
        logged_in: bool,
        cle: Vec<u8>,
        password: String,
        mode_comp_log: bool,
        double_auth: Vec<i64>,
        mobile_token: Option<String>,
        /// Code of the `Erreur` the next data call answers.
        expire_next: Option<i64>,
        /// Every data call answers an expiry.
        always_expire: bool,
        /// Identification is refused (unknown identifiant).
        refuse_ident: bool,
        /// Authentification is refused with this `Acces` code.
        refuse_access: Option<i64>,
        refuse_next: bool,
        report_next: Option<Value>,
        user_params: Value,
        handshakes: usize,
        logins: usize,
        /// `(function, data, signature)` of every call.
        calls: Vec<(String, Value, Value)>,
        /// Whether the last `dataSec` came as a string (encoded).
        encoded: Vec<bool>,
        uuid_sizes: Vec<usize>,
        page_status: u16,
        page_html: Option<String>,
        dead: bool,
    }

    /// A fake instance: it applies the numbering and cipher rules itself and
    /// records what it received.
    struct Fake {
        state: Mutex<FakeState>,
    }

    impl Fake {
        fn new(flags: &str, encrypt: bool, compress: bool) -> Arc<Self> {
            Arc::new(Fake {
                state: Mutex::new(FakeState {
                    session_id: 1000,
                    espace: 6,
                    flags: flags.to_owned(),
                    encrypt,
                    compress,
                    password: "pronotevs".into(),
                    mode_comp_log: true,
                    page_status: 200,
                    cle: vec![12, 255, 0, 7, 128, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
                    user_params: json!({
                        "ressource": {"N": "46#s", "G": 4, "L": "ÉLÈVE Test"},
                        "listeOnglets": [{"G": 7}, {"G": 16}],
                        "parametresUtilisateur": {"EDT": {}}
                    }),
                    ..FakeState::default()
                }),
            })
        }

        fn cipher_hex(state: &FakeState, text: &[u8]) -> String {
            hex_lower(&aes_encrypt(&state.key, &state.iv, text))
        }

        fn encode(state: &FakeState, body: &Value) -> Value {
            if !state.encrypt && !state.compress {
                return body.clone();
            }
            let mut bytes = serde_json::to_vec(body).unwrap();
            if state.compress {
                bytes = deflate_raw(&bytes);
            }
            if state.encrypt {
                return Value::String(hex_upper(&aes_encrypt(&state.key, &state.iv, &bytes)));
            }
            Value::String(hex_upper(&bytes))
        }

        fn decode(state: &FakeState, data_sec: &Value) -> Option<Value> {
            let Value::String(text) = data_sec else {
                return data_sec.as_object().cloned().map(Value::Object);
            };
            let mut bytes = from_hex(text)?;
            if state.encrypt {
                bytes = aes_decrypt(&state.key, &state.iv, &bytes)?;
            }
            if state.encrypt && state.compress {
                bytes = inflate_raw(&bytes).ok()?;
                bytes = from_hex(&String::from_utf8(bytes).ok()?)?;
            }
            serde_json::from_slice(&bytes).ok()
        }

        fn answer(state: &mut FakeState, function: &str, data_sec: Value) -> Value {
            let no = Self::cipher_hex(state, (state.order + 1).to_string().as_bytes());
            state.order += 2;
            json!({ "id": function, "session": state.session_id, "no": no, "dataSec": data_sec })
        }

        /// Encodes `body` as `dataSec` and wraps it into an answer.
        fn data_answer(state: &mut FakeState, function: &str, body: Value) -> Value {
            let encoded = Self::encode(state, &body);
            Self::answer(state, function, encoded)
        }

        fn erreur(state: &mut FakeState, code: i64) -> Value {
            state.order += 2;
            state.dead = true;
            json!({ "Erreur": { "G": code, "Titre": "La page a expiré !", "Message": "" } })
        }

        fn handle_appelfonction(self: &Arc<Self>, request: &HttpRequest) -> MockReply {
            let body: Value = serde_json::from_slice(&request.body).unwrap();
            let function = body["id"].as_str().unwrap_or("").to_owned();
            let mut state = self.state.lock().unwrap();
            let sent_session = body["session"].as_i64().unwrap_or(0);
            let sent_no = body["no"]
                .as_str()
                .and_then(from_hex)
                .and_then(|no| aes_decrypt(&state.key, &state.iv, &no))
                .and_then(|no| String::from_utf8(no).ok())
                .and_then(|no| no.parse::<i64>().ok());
            let path_ok = request.url.path().starts_with(&format!(
                "/pronote/appelfonction/{}/{}/",
                state.espace, state.session_id
            ));
            if state.dead
                || sent_session != state.session_id
                || sent_no != Some(state.order)
                || !path_ok
            {
                return MockReply::json(&Self::erreur(&mut state, 13));
            }
            let data_sec = body["dataSec"].clone();
            state.encoded.push(data_sec.is_string());
            let Some(decoded) = Self::decode(&state, &data_sec) else {
                return MockReply::json(&Self::erreur(&mut state, 13));
            };
            let data = decoded.get("data").cloned().unwrap_or(Value::Null);
            let signature = decoded.get("Signature").cloned().unwrap_or(Value::Null);
            state
                .calls
                .push((function.clone(), data.clone(), signature.clone()));
            let key = state.key;
            let iv = state.iv;
            let reply = match function.as_str() {
                "FonctionParametres" => {
                    let uuid = data["Uuid"]
                        .as_str()
                        .and_then(|u| base64_decode(u).ok())
                        .unwrap_or_default();
                    state.uuid_sizes.push(uuid.len());
                    let iv_material: [u8; 16] = uuid.as_slice().try_into().unwrap_or([0u8; 16]);
                    if state.rsa && uuid.len() != 128 {
                        return MockReply::json(&Self::erreur(&mut state, 13));
                    }
                    if uuid.len() == 128 {
                        // The fake holds no private key: it cannot recover the IV.
                        state.order += 2;
                        state.dead = true;
                        return MockReply::json(
                            &json!({"Erreur": {"G": 12, "Titre": "IV", "Message": ""}}),
                        );
                    }
                    state.iv = md5(&iv_material);
                    let params = json!({
                        "identifiantNav": "IDNAV-42",
                        "DateServeurHttp": {"_T": 7, "V": "04/12/2026 22:27:20"},
                        "DateDemo": {"_T": 7, "V": "21/09/2026 18:00:00"},
                        "General": {
                            "PremierLundi": {"_T": 7, "V": "31/08/2026"},
                            "DerniereDate": {"_T": 7, "V": "29/08/2027"},
                            "versionPN": "2026.2.9",
                            "ListePeriodes": [
                                {"L": "Trimestre 1", "N": "105#t1", "G": 1, "dateDebut": {"_T": 7, "V": "31/08/2026"}, "dateFin": {"_T": 7, "V": "22/11/2026"}}
                            ]
                        }
                    });
                    state.handshakes += 1;
                    // The answer already uses the new IV.
                    let new_iv = state.iv;
                    state.order += 2;
                    let no = hex_lower(&aes_encrypt(
                        &key,
                        &new_iv,
                        (state.order - 1).to_string().as_bytes(),
                    ));
                    json!({ "id": function, "session": state.session_id, "no": no, "dataSec": Self::encode(&state, &json!({"data": params})) })
                }
                "Identification" => {
                    // Like real instances, no alea for an ENT hand-over.
                    let pour_ent = data["pourENT"].as_bool().unwrap_or(false);
                    let alea = if pour_ent {
                        ""
                    } else {
                        "{6AD5E32E-D36B-C1E1-EFF0-930984332A6E}"
                    };
                    let mode = state.mode_comp_log;
                    let mut data_sec = json!({"data": {"alea": alea, "modeCompMdp": 0, "modeCompLog": i32::from(mode), "challenge": CHALLENGE}});
                    if state.refuse_ident {
                        data_sec["Signature"] = json!({"Erreur": true, "MessageErreur": "Identifiant ou mot de passe incorrect"});
                    }
                    let encoded = Self::encode(&state, &data_sec);
                    Self::answer(&mut state, &function, encoded)
                }
                "Authentification" => {
                    state.logins += 1;
                    let identification = state
                        .calls
                        .iter()
                        .rev()
                        .find(|(f, _, _)| f == "Identification")
                        .map(|(_, d, _)| d.clone())
                        .unwrap_or_default();
                    let identifiant = identification["identifiant"]
                        .as_str()
                        .unwrap_or("")
                        .to_owned();
                    let key = if identification["pourENT"].as_bool().unwrap_or(false) {
                        auth::ent_challenge_key("", &state.password)
                    } else {
                        auth::password_challenge_key(
                            &identifiant,
                            &state.password,
                            "{6AD5E32E-D36B-C1E1-EFF0-930984332A6E}",
                            state.mode_comp_log,
                            false,
                        )
                    };
                    let expected = hex_upper(&aes_encrypt(&key, &iv, CHALLENGE.as_bytes()));
                    let mut answer_data = json!({"libelleUtil": "ÉLÈVE Test", "derniereConnexion": {"_T": 7, "V": "06/07/2023 09:23:59"}});
                    if let Some(code) = state.refuse_access {
                        answer_data = json!({"Acces": code, "AccesMessage": {"titre": "Refusé", "message": "Identifiant ou mot de passe incorrect"}});
                    } else if data["challenge"].as_str() == Some(expected.as_str()) {
                        let list = state
                            .cle
                            .iter()
                            .map(u8::to_string)
                            .collect::<Vec<_>>()
                            .join(",");
                        answer_data["cle"] =
                            Value::String(hex_upper(&aes_encrypt(&key, &iv, list.as_bytes())));
                        if let Some(token) = &state.mobile_token {
                            answer_data["jetonConnexionAppliMobile"] = json!(token);
                        }
                        if !state.double_auth.is_empty() {
                            answer_data["actionsDoubleAuth"] = typed::ensemble(&state.double_auth);
                        }
                    }
                    let accepted = answer_data.get("cle").is_some();
                    let reply =
                        Self::data_answer(&mut state, &function, json!({"data": answer_data}));
                    if accepted {
                        state.key = md5(&state.cle);
                        state.logged_in = true;
                    }
                    reply
                }
                "SecurisationCompteDoubleAuth" => {
                    let mut answer_data = json!({});
                    if data["action"].as_i64() == Some(0) {
                        let pin = data["codePin"]
                            .as_str()
                            .and_then(from_hex)
                            .and_then(|c| aes_decrypt(&key, &iv, &c))
                            .and_then(|p| String::from_utf8(p).ok());
                        answer_data["result"] = Value::Bool(pin.as_deref() == Some(PIN));
                    } else {
                        answer_data["jetonConnexionAppliMobile"] = Value::String("TOKEN-2".into());
                    }
                    Self::data_answer(&mut state, &function, json!({"data": answer_data}))
                }
                "ParametresUtilisateur" => {
                    let params = state.user_params.clone();
                    Self::data_answer(
                        &mut state,
                        &function,
                        json!({"data": params, "Signature": {"onglet": 0}}),
                    )
                }
                _ if !state.logged_in => Self::erreur(&mut state, 10),
                _ => {
                    if let Some(code) = state.expire_next.take().or(if state.always_expire {
                        Some(10)
                    } else {
                        None
                    }) {
                        Self::erreur(&mut state, code)
                    } else if std::mem::take(&mut state.refuse_next) {
                        Self::data_answer(
                            &mut state,
                            &function,
                            json!({"data": {}, "nom": function, "Signature": {"Erreur": true, "MessageErreur": "Vos droits sont insuffisants pour effectuer cette opération."}}),
                        )
                    } else {
                        let onglet = signature["onglet"].clone();
                        let mut sig = json!({ "onglet": onglet, "notifications": {"compteurCentraleNotif": 2} });
                        if let Some(member) = signature.get("membre") {
                            sig["membre"] = member.clone();
                        }
                        let mut data_sec = json!({"data": {"func": function, "request": data}, "nom": function, "Signature": sig});
                        if let Some(report) = state.report_next.take() {
                            data_sec["RapportSaisie"] = report;
                        }
                        let mut reply = Self::data_answer(&mut state, &function, data_sec);
                        reply["dataNonSec"] = json!({"fichiers": ["QUJD"]});
                        reply
                    }
                }
            };
            MockReply::json(&reply)
        }

        fn install(self: &Arc<Self>, transport: &MockTransport, page: &'static str) {
            let me = self.clone();
            transport.route(
                move |request| request.method == Method::Get && request.url.path().ends_with(page),
                move |request| {
                    let mut state = me.state.lock().unwrap();
                    if state.page_status != 200 {
                        return MockReply::status(state.page_status).with_body("maintenance");
                    }
                    if let Some(html) = &state.page_html {
                        return MockReply::text(html.clone());
                    }
                    state.session_id += 1;
                    state.order = 1;
                    state.key = md5(b"");
                    state.iv = [0u8; 16];
                    state.logged_in = false;
                    state.dead = false;
                    let _ = request;
                    MockReply::text(format!(
                        "<script>try {{ Start ({{h:'{}',a:{}{}}}) }} catch (e) {{}}</script>",
                        state.session_id, state.espace, state.flags
                    ))
                },
            );
            let me = self.clone();
            transport.route(
                move |request| request.url.path().contains("/appelfonction/"),
                move |request| me.handle_appelfonction(request),
            );
        }

        fn calls(&self) -> Vec<(String, Value, Value)> {
            self.state.lock().unwrap().calls.clone()
        }

        fn functions(&self) -> Vec<String> {
            self.calls().into_iter().map(|(f, _, _)| f).collect()
        }

        fn state<R>(&self, read: impl FnOnce(&FakeState) -> R) -> R {
            read(&self.state.lock().unwrap())
        }

        fn edit(&self, change: impl FnOnce(&mut FakeState)) {
            change(&mut self.state.lock().unwrap());
        }
    }

    fn new_transport() -> Arc<MockTransport> {
        Arc::new(MockTransport::new())
    }

    fn config(transport: Arc<MockTransport>, space: Space) -> SessionConfig {
        SessionConfig {
            url: Url::parse(&format!("{ROOT}/mobile.eleve.html?old=1#frag")).unwrap(),
            space,
            mobile: true,
            user_agent: "Rustnote test".into(),
            accept_language: "en-US,en;q=0.9".into(),
            transport,
        }
    }

    async fn opened(fake: &Arc<Fake>, transport: &Arc<MockTransport>) -> Session {
        fake.install(transport, "mobile.eleve.html");
        Session::open(config(transport.clone(), Space::Student))
            .await
            .unwrap()
    }

    async fn logged(fake: &Arc<Fake>, transport: &Arc<MockTransport>) -> Session {
        let mut session = opened(fake, transport).await;
        session
            .login(&Credentials::Password {
                identifiant: "Demonstration".into(),
                password: "pronotevs".into(),
                pour_ent: false,
            })
            .await
            .unwrap();
        session
    }

    #[tokio::test]
    async fn open_loads_the_page_and_sends_fonction_parametres() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let session = opened(&fake, &transport).await;
        let requests = transport.requests();
        assert_eq!(requests.len(), 2);
        // The page keeps the instance root and drops what the caller appended.
        assert_eq!(
            requests[0].url.as_str(),
            "https://inst.test/pronote/mobile.eleve.html?fd=1&bydlg=A6ABB224-12DD-4E31-AD3E-8A39A1C2C335"
        );
        assert_eq!(requests[0].header("Cookie"), Some("ielang=1033"));
        assert_eq!(session.root().as_str(), "https://inst.test/pronote/");
        assert_eq!(requests[1].method, Method::Post);
        assert_eq!(requests[1].header("Content-Type"), Some("application/json"));
        // The first number is the published constant.
        assert!(requests[1]
            .url
            .as_str()
            .ends_with("/appelfonction/6/1001/3fa959b13967e0ef176069e01e23c8d7"));
        let body: Value = serde_json::from_slice(&requests[1].body).unwrap();
        assert_eq!(body["session"], 1001);
        assert_eq!(body["id"], "FonctionParametres");
        assert_eq!(body["dataSec"]["data"]["identifiantNav"], Value::Null);
        let uuid = body["dataSec"]["data"]["Uuid"].as_str().unwrap();
        assert_eq!(base64_decode(uuid).unwrap().len(), 16);
        // Instance settings are read.
        assert_eq!(session.attributes().session_id, 1001);
        assert_eq!(session.attributes().space, 6);
        assert_eq!(session.params().version.as_deref(), Some("2026.2.9"));
        assert_eq!(
            session.params().identifiant_nav.as_deref(),
            Some("IDNAV-42")
        );
        assert_eq!(session.params().periods.len(), 1);
        assert_eq!(
            session
                .params()
                .week_of(NaiveDate::from_ymd_opt(2026, 9, 7).unwrap()),
            Some(2)
        );
        assert_eq!(session.client_identifier(), Some("IDNAV-42"));
        assert!(!session.is_logged_in());
        assert_eq!(fake.state(|s| s.uuid_sizes.clone()), [16]);
        assert!(session.user_params().is_null());
        // The demo date is the instance's "now".
        assert_eq!(
            session.server_now().map(|d| d.date()),
            NaiveDate::from_ymd_opt(2026, 9, 21)
        );
    }

    #[tokio::test]
    async fn open_with_options_sends_the_client_identifier_and_bypass() {
        let fake = Fake::new("", false, false);
        fake.edit(|state| state.espace = 7);
        let transport = new_transport();
        fake.install(&transport, "mobile.parent.html");
        let session = Session::open_with(
            config(transport.clone(), Space::Parent),
            &SessionOptions {
                client_identifier: Some("IDNAV-7".into()),
                bypass_cas: true,
                ..SessionOptions::default()
            },
        )
        .await
        .unwrap();
        let requests = transport.requests();
        assert!(requests[0].url.as_str().ends_with(
            "mobile.parent.html?fd=1&bydlg=A6ABB224-12DD-4E31-AD3E-8A39A1C2C335&login=true"
        ));
        let body: Value = serde_json::from_slice(&requests[1].body).unwrap();
        assert_eq!(body["dataSec"]["data"]["identifiantNav"], "IDNAV-7");
        assert_eq!(session.space(), Space::Parent);
    }

    #[tokio::test]
    async fn a_page_without_start_is_an_error() {
        let fake = Fake::new("", false, false);
        fake.edit(|s| {
            s.page_html = Some("<html><body>Votre adresse IP a été suspendue</body></html>".into())
        });
        let transport = new_transport();
        fake.install(&transport, "mobile.eleve.html");
        let error = Session::open(config(transport.clone(), Space::Student))
            .await
            .unwrap_err();
        assert_eq!(error, Error::IpSuspended);
        let transport = new_transport();
        fake.install(&transport, "mobile.eleve.html");
        fake.edit(|s| {
            s.page_html = None;
            s.page_status = 503;
        });
        let error = Session::open(config(transport, Space::Student))
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Http { status: 503, .. }));
    }

    #[tokio::test]
    async fn rsa_iv_sends_a_128_byte_uuid() {
        let fake = Fake::new(r#", "http":true"#, false, false);
        fake.edit(|s| s.rsa = true);
        let transport = new_transport();
        fake.install(&transport, "mobile.eleve.html");
        // The fake has no private key, so it cannot read the IV and refuses.
        let error = Session::open(config(transport.clone(), Space::Student))
            .await
            .unwrap_err();
        assert_eq!(error, Error::Desynchronized { code: 12 });
        let body: Value = serde_json::from_slice(&transport.requests()[1].body).unwrap();
        let uuid = base64_decode(body["dataSec"]["data"]["Uuid"].as_str().unwrap()).unwrap();
        assert_eq!(uuid.len(), 128);
        assert_eq!(fake.state(|s| s.uuid_sizes.clone()), [128]);
    }

    #[tokio::test]
    async fn login_runs_the_handshake_calls_in_order() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let mut session = opened(&fake, &transport).await;
        let info = session
            .login(&Credentials::Password {
                identifiant: "Demonstration".into(),
                password: "pronotevs".into(),
                pour_ent: false,
            })
            .await
            .unwrap();
        assert_eq!(
            fake.functions(),
            [
                "FonctionParametres",
                "Identification",
                "Authentification",
                "ParametresUtilisateur"
            ]
        );
        assert_eq!(fake.state(|s| s.logins), 1);
        let calls = fake.calls();
        assert_eq!(
            calls[1].1,
            json!({
                "genreConnexion": 0, "genreEspace": 6, "identifiant": "Demonstration", "pourENT": false,
                "enConnexionAuto": false, "demandeConnexionAuto": false, "enConnexionAppliMobile": false,
                "demandeConnexionAppliMobile": false, "demandeConnexionAppliMobileJeton": false,
                "uuidAppliMobile": "", "loginTokenSAV": "", "informationsAppareil": null
            })
        );
        // Login-phase calls carry no signature.
        assert_eq!(calls[1].2, Value::Null);
        assert_eq!(calls[2].1["espace"], 6);
        assert_eq!(calls[2].1["connexion"], 0);
        // ParametresUtilisateur carries neither a signature nor data.
        assert_eq!(calls[3].1, Value::Null);
        assert_eq!(calls[3].2, Value::Null);
        assert!(session.is_logged_in());
        assert_eq!(info.label, "ÉLÈVE Test");
        assert_eq!(info.last_connection.as_deref(), Some("06/07/2023 09:23:59"));
        assert!(info.mobile_token.is_none());
        assert_eq!(session.user_params()["ressource"]["N"], "46#s");
        // The tab genre of the period is known once the user is loaded.
        assert_eq!(session.params().periods[0].tab_genre, None);
        // Numbers went 1, 3, 5, 7: the next call is 9.
        let data = session
            .call(Request::new("PageEquipePedagogique", 37, json!({})))
            .await
            .unwrap();
        assert_eq!(data["func"], "PageEquipePedagogique");
        assert_eq!(fake.state(|s| s.order), 11);
        let last = fake.calls().pop().unwrap();
        assert_eq!(last.2, json!({"onglet": 37}));
        assert_eq!(last.1, json!({}));
        // A request without a tab names the root tab.
        session
            .call(Request::general("Navigation", json!({"onglet": 7})))
            .await
            .unwrap();
        assert_eq!(fake.calls().pop().unwrap().2["onglet"], 0);
        // Null data is left out.
        assert_eq!(fake.calls().pop().unwrap().1, json!({"onglet": 7}));
    }

    #[tokio::test]
    async fn refused_logins_are_typed() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let mut session = opened(&fake, &transport).await;
        let wrong = session
            .login(&Credentials::Password {
                identifiant: "Demonstration".into(),
                password: "nope".into(),
                pour_ent: false,
            })
            .await
            .unwrap_err();
        assert_eq!(
            wrong,
            Error::AuthFailed("the server did not open a session".into())
        );
        assert!(!session.is_logged_in());
        // A refused call before login.
        let refused = session
            .call(Request::general("X", Value::Null))
            .await
            .unwrap_err();
        assert!(matches!(refused, Error::AuthFailed(_)));
        // The instance refuses the identifiant at Identification.
        fake.edit(|s| s.refuse_ident = true);
        let mut session = opened(&fake, &transport).await;
        let unknown = session
            .login(&Credentials::Password {
                identifiant: "Demonstration".into(),
                password: "pronotevs".into(),
                pour_ent: false,
            })
            .await
            .unwrap_err();
        assert_eq!(
            unknown,
            Error::Refused("Identification refused (HTTP 200)".into())
        );
        // Or at Authentification, with an access code.
        fake.edit(|s| {
            s.refuse_ident = false;
            s.refuse_access = Some(5);
        });
        let mut session = opened(&fake, &transport).await;
        let denied = session
            .login(&Credentials::Password {
                identifiant: "Demonstration".into(),
                password: "pronotevs".into(),
                pour_ent: false,
            })
            .await
            .unwrap_err();
        assert_eq!(denied, Error::AuthFailed("access refused (code 5)".into()));
        assert!(!session.is_logged_in());
    }

    #[tokio::test]
    async fn qr_code_and_token_logins_set_the_mobile_flags() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let mut session = opened(&fake, &transport).await;
        let info = session
            .login(&Credentials::QrCode {
                login: "demonstration".into(),
                jeton: "pronotevs".into(),
                app_uuid: "UUID-1".into(),
                account_pin: None,
                device_name: Some("Pixel".into()),
            })
            .await
            .unwrap();
        let calls = fake.calls();
        assert_eq!(calls[1].1["demandeConnexionAppliMobile"], true);
        assert_eq!(calls[1].1["demandeConnexionAppliMobileJeton"], true);
        assert_eq!(calls[1].1["enConnexionAppliMobile"], false);
        assert_eq!(calls[1].1["uuidAppliMobile"], "UUID-1");
        assert!(info.mobile_token.is_none());
        // The next login is a token login with the same device identity; the
        // token replaces the password.
        fake.edit(|s| s.password = "TOKEN-1".into());
        let mut session = opened(&fake, &transport).await;
        let info = session
            .login_with(
                &Credentials::MobileToken {
                    login: "demonstration".into(),
                    token: "TOKEN-1".into(),
                    app_uuid: "UUID-1".into(),
                    account_pin: None,
                    device_name: Some("Pixel".into()),
                },
                &LoginOptions {
                    device_model: Some("Pixel 8".into()),
                    device_platform: Some("Android".into()),
                    ..LoginOptions::default()
                },
            )
            .await
            .unwrap();
        let _ = info;
        let calls = fake.calls();
        let identification = &calls[calls.len() - 3].1;
        assert_eq!(identification["enConnexionAppliMobile"], true);
        assert_eq!(identification["demandeConnexionAppliMobile"], false);
        assert_eq!(identification["uuidAppliMobile"], "UUID-1");
        assert_eq!(
            identification["informationsAppareil"],
            json!({"modele": "Pixel 8", "platforme": "Android"})
        );
    }

    #[tokio::test]
    async fn ent_login_uses_the_handed_over_credentials() {
        let fake = Fake::new(r#", "g":3, "e":"JETON-E", "f":"CLEF-F""#, false, false);
        fake.edit(|s| {
            s.password = "CLEF-F".into();
        });
        let transport = new_transport();
        let mut session = opened(&fake, &transport).await;
        session
            .login(&Credentials::Password {
                identifiant: "ent.user".into(),
                password: "ent.pass".into(),
                pour_ent: true,
            })
            .await
            .unwrap();
        let calls = fake.calls();
        assert_eq!(calls[1].1["identifiant"], "JETON-E");
        assert_eq!(calls[1].1["pourENT"], true);
        assert!(session.is_logged_in());
        assert!(session.attributes.ent_identifiant.is_none());
        assert!(session.attributes.ent_password.is_none());
        let retained = session.credentials.as_ref().unwrap();
        assert_eq!(retained.secret(), "");
        assert_eq!(retained.login(), "");
        // Without the hand-over the ENT login cannot start.
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let mut session = opened(&fake, &transport).await;
        let error = session
            .login(&Credentials::Password {
                identifiant: "ent.user".into(),
                password: "ent.pass".into(),
                pour_ent: true,
            })
            .await
            .unwrap_err();
        assert!(matches!(error, Error::AuthFailed(_)));
    }

    #[tokio::test]
    async fn recovery_rotates_mobile_tokens_without_registering_the_device() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        fake.edit(|state| state.double_auth = vec![5]);
        let mut session = opened(&fake, &transport).await;
        let credentials = Credentials::MobileToken {
            login: "demonstration".into(),
            token: "pronotevs".into(),
            app_uuid: "UUID".into(),
            account_pin: None,
            device_name: None,
        };
        assert!(matches!(
            session.login(&credentials).await,
            Err(Error::DeviceRegistrationRequired)
        ));
        assert!(!fake
            .functions()
            .iter()
            .any(|name| name == "SecurisationCompteDoubleAuth"));
        // Authorize registration once. The replacement token keeps the UUID.
        session
            .login_with(
                &credentials,
                &LoginOptions {
                    register_device: true,
                    ..LoginOptions::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(session.mobile_token(), Some(("TOKEN-2", "UUID")));
        fake.edit(|state| {
            state.expire_next = Some(10);
            state.password = "TOKEN-2".into();
            state.double_auth.clear();
            state.mobile_token = Some("TOKEN-3".into());
        });
        session
            .call(Request::general("PageMenus", Value::Null))
            .await
            .unwrap();
        assert_eq!(session.mobile_token(), Some(("TOKEN-3", "UUID")));
        assert_eq!(
            fake.functions()
                .iter()
                .filter(|name| *name == "SecurisationCompteDoubleAuth")
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn double_authentication_verifies_the_pin_and_registers_the_device() {
        for (actions, with_pin) in [("[3]", true), ("[5]", false)] {
            let fake = Fake::new("", false, false);
            fake.edit(|s| {
                s.double_auth = actions
                    .trim_matches(|c| c == '[' || c == ']')
                    .split(',')
                    .map(|a| a.parse().unwrap())
                    .collect()
            });
            let transport = new_transport();
            let mut session = opened(&fake, &transport).await;
            let credentials = Credentials::Password {
                identifiant: "Demonstration".into(),
                password: "pronotevs".into(),
                pour_ent: false,
            };
            if with_pin {
                let error = session.login(&credentials).await.unwrap_err();
                assert_eq!(error, Error::PinRequired);
                let error = session
                    .login_with(
                        &credentials,
                        &LoginOptions {
                            account_pin: Some("0000".into()),
                            ..LoginOptions::default()
                        },
                    )
                    .await
                    .unwrap_err();
                assert_eq!(error, Error::InvalidPin);
            }
            let mut session = opened(&fake, &transport).await;
            let info = session
                .login_with(
                    &credentials,
                    &LoginOptions {
                        account_pin: Some(PIN.into()),
                        device_name: Some("Mon téléphone".into()),
                        register_device: true,
                        ..LoginOptions::default()
                    },
                )
                .await
                .unwrap();
            assert_eq!(info.mobile_token.as_deref(), Some("TOKEN-2"));
            assert!(info.needs_pin == with_pin);
            let calls = fake.calls();
            let last_auth = calls
                .iter()
                .rposition(|(f, _, _)| f == "Authentification")
                .unwrap();
            let securisations: Vec<Value> = calls[last_auth + 1..]
                .iter()
                .filter(|(f, _, _)| f == "SecurisationCompteDoubleAuth")
                .map(|(_, d, _)| d.clone())
                .collect();
            let registration = securisations.last().unwrap();
            assert_eq!(registration["action"], 3);
            assert_eq!(registration["avecIdentification"], true);
            assert_eq!(registration["strIdentification"], "Mon téléphone");
            if with_pin {
                assert_eq!(securisations.len(), 2);
                assert_eq!(securisations[0]["action"], 0);
                // The PIN travels encrypted with the session key.
                let code = securisations[0]["codePin"].as_str().unwrap();
                let state = fake.state(|s| (s.key, s.iv));
                let pin = aes_decrypt(&state.0, &state.1, &from_hex(code).unwrap()).unwrap();
                assert_eq!(pin, PIN.as_bytes());
                assert_eq!(registration["mode"], 3);
                assert_eq!(registration["codePin"], securisations[0]["codePin"]);
            } else {
                assert_eq!(securisations.len(), 1);
                assert_eq!(registration["mode"], 2);
                assert!(registration.get("codePin").is_none());
            }
        }
        // Steps only the official client performs are reported, not guessed.
        let fake = Fake::new("", false, false);
        fake.edit(|s| s.double_auth = vec![1]);
        let transport = new_transport();
        let mut session = opened(&fake, &transport).await;
        let error = session
            .login(&Credentials::Password {
                identifiant: "Demonstration".into(),
                password: "pronotevs".into(),
                pour_ent: false,
            })
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Unsupported(_)));
    }

    #[tokio::test]
    async fn encryption_and_compression_follow_the_page_flags() {
        for (flags, encrypt, compress) in [
            ("", false, false),
            (r#", "CrA":true"#, true, false),
            (r#", "CoA":true"#, false, true),
            (r#", "CrA":true,"CoA":true"#, true, true),
            (r#", "sCrA":false, "sCoA":false"#, true, true),
        ] {
            let fake = Fake::new(flags, encrypt, compress);
            let transport = new_transport();
            let mut session = logged(&fake, &transport).await;
            let data = session
                .call(Request::new("PageMenus", 10, json!({"date": "21/09/2026"})))
                .await
                .unwrap();
            assert_eq!(data["request"], json!({"date": "21/09/2026"}), "{flags}");
            assert_eq!(
                session.last_signature()["notifications"]["compteurCentraleNotif"],
                2
            );
            // Every request after the page was encoded, or not, as asked.
            let encoded = fake.state(|s| s.encoded.clone());
            assert_eq!(encoded.len(), 5);
            assert!(
                encoded.iter().all(|e| *e == encrypt),
                "{flags}: {encoded:?}"
            );
            let body: Value =
                serde_json::from_slice(&transport.requests().last().unwrap().body).unwrap();
            assert_eq!(body["dataSec"].is_string(), encrypt);
            assert_eq!(session.attributes().skip_encrypt, !encrypt);
            assert_eq!(session.attributes().skip_compress, !compress);
        }
    }

    /// Session with chosen key and IV for the independent vectors.
    fn session_with(attributes: SessionAttributes, key: [u8; 16], iv: [u8; 16]) -> Session {
        Session {
            attributes,
            params: InstanceParams::default(),
            user_params: Value::Null,
            transport: new_transport(),
            config: config(new_transport(), Space::Student),
            options: SessionOptions::default(),
            root: Url::parse(ROOT).unwrap(),
            key,
            iv,
            order: 1,
            wire_usable: true,
            generation: NEXT_GENERATION.fetch_add(1, Ordering::Relaxed),
            recovered: false,
            credentials: None,
            re_enrollment_needed: false,
            login_options: LoginOptions::default(),
            member: None,
            logged_in: false,
            server_clock: None,
            last_signature: Value::Null,
        }
    }

    #[test]
    fn encoding_matches_independent_vectors() {
        // Vectors made with Python (cryptography, zlib) for this key and IV.
        let key: [u8; 16] = [
            0x1C, 0xEC, 0x03, 0x5C, 0xD3, 0x5A, 0x52, 0x48, 0xDA, 0x72, 0x06, 0xD7, 0xF0, 0x6C,
            0x7D, 0x36,
        ];
        let iv: [u8; 16] = [
            0x54, 0x50, 0xEF, 0x53, 0xEE, 0x72, 0x60, 0xB7, 0xFB, 0xC2, 0x48, 0x71, 0x55, 0xE9,
            0xCD, 0x82,
        ];
        let body = json!({"Signature": {"onglet": 16}, "data": {"listeTAF": [{"N": 12, "E": 2, "TAFFait": true}]}});
        let encoded = "0421BE75AE1E4B62375EFE010B9067E16397A37FF19A7B4236F2EFC505FAF2ECC218E041459207C0546FB8E7CC0D6637887E103DAC46F9C4835ED391A0AC4014D6ADB8F48EBFD63D8D9F822C5F305DAD";
        let compressed = "3D8DD90D033108446B02E6D09693B537FD971070A2882FDE5CBE3359BA643D0AC3748A99F5722B7A37B596680CAB2879E76A05E356FC9D4B97AB090904349CF728386D9593C2F36B39DFD709293A7BFA7B3FCD5EDBDCEEFB00";
        let both = "C0F45A9A6A7D3C15C721C10858CDF355AC39F8060047FA9C1192FF2B274479786A9FEA1194605C3F8F9BD38D5AFECDA984162B1DE9801F695074CB3994CDDBCE8146AF4391165D860185EC68874ACAF3D5544B2B224D05B7B481BF379B87748E";

        let plain = session_with(
            SessionAttributes {
                skip_encrypt: true,
                skip_compress: true,
                ..Default::default()
            },
            key,
            iv,
        );
        assert_eq!(plain.encode_data_sec(&body).unwrap(), body);

        let only_encrypt = session_with(
            SessionAttributes {
                skip_encrypt: false,
                skip_compress: true,
                ..Default::default()
            },
            key,
            iv,
        );
        assert_eq!(
            only_encrypt.encode_data_sec(&body).unwrap(),
            Value::String(encoded.into())
        );
        assert_eq!(
            only_encrypt
                .decode_data_sec(&Value::String(encoded.into()), None)
                .unwrap(),
            body
        );
        assert!(only_encrypt
            .decode_data_sec(&Value::String("00".into()), None)
            .is_err());
        assert!(only_encrypt
            .decode_data_sec(&Value::String("zz".into()), None)
            .is_err());

        let only_compress = session_with(
            SessionAttributes {
                skip_encrypt: true,
                skip_compress: false,
                ..Default::default()
            },
            key,
            iv,
        );
        assert_eq!(only_compress.encode_data_sec(&body).unwrap(), body);

        let both_session = session_with(
            SessionAttributes {
                skip_encrypt: false,
                skip_compress: false,
                ..Default::default()
            },
            key,
            iv,
        );
        let mine = both_session.encode_data_sec(&body).unwrap();
        let unpack_send = |cipher_hex: &str| {
            let buffer = aes_decrypt(&key, &iv, &from_hex(cipher_hex).unwrap()).unwrap();
            inflate_raw(&buffer).unwrap()
        };
        let expected = unpack_send(both);
        assert_eq!(
            expected,
            hex_lower(&serde_json::to_vec(&body).unwrap()).as_bytes()
        );
        assert_eq!(
            inflate_raw(&from_hex(compressed).unwrap()).unwrap(),
            expected
        );
        assert_eq!(unpack_send(mine.as_str().unwrap()), expected);
        assert!(both_session.decode_data_sec(&mine, None).is_err());
        assert!(only_encrypt.decode_data_sec(&body, None).is_err());

        // Non-ASCII text travels as UTF-8.
        let unicode = json!({"data": {"objet": "Élève à l'école", "contenu": "héllo wörld"}});
        assert_eq!(
            only_encrypt.encode_data_sec(&unicode).unwrap(),
            Value::String("A0841630927719D0131C4B093C7834643BB2EAE73F25405E9CBE1C4C9EF2ECDDDDEFEB05D854EEFA244449EFAF3DAFA2AE94ECCD2B2B12B37CC6819D1521317D7C4C19D7F35CAC90B6BFDB42CA846C49".into())
        );
        assert!(matches!(
            only_encrypt.decode_data_sec(&json!(5), None),
            Err(Error::Protocol(_))
        ));
    }

    #[test]
    fn replies_inflate_directly_to_json_text() {
        // Python zlib raw DEFLATE over {"data":{"x":"ok"}}, with OpenSSL
        // used separately for the encrypted variant.
        let compressed = "AB564A492C4954B2AA56AA50B252CACF56AAAD0500";
        let encrypted = "B586AE02CAEB67678CAAF8D183EEA882579005838CFB2BE800D10BBC660B20B7";
        let key = from_hex("00112233445566778899aabbccddeeff")
            .unwrap()
            .try_into()
            .unwrap();
        let iv = from_hex("0f0e0d0c0b0a09080706050403020100")
            .unwrap()
            .try_into()
            .unwrap();
        for (cipher, skip_encrypt) in [(compressed, true), (encrypted, false)] {
            let session = session_with(
                SessionAttributes {
                    skip_encrypt,
                    skip_compress: false,
                    ..Default::default()
                },
                key,
                iv,
            );
            assert_eq!(
                session.decode_data_sec(&json!(cipher), None).unwrap(),
                json!({"data":{"x":"ok"}})
            );
        }
    }

    struct DelayedWrite(Arc<MockTransport>);

    #[async_trait::async_trait]
    impl Transport for DelayedWrite {
        async fn request(&self, request: HttpRequest) -> Result<crate::transport::Response> {
            let write = serde_json::from_slice::<Value>(&request.body)
                .is_ok_and(|value| value["id"] == "SaisieMessage");
            let reply = self.0.request(request).await?;
            if write {
                std::future::pending::<()>().await;
            }
            Ok(reply)
        }

        fn cookie_header(&self, url: &Url) -> Option<String> {
            self.0.cookie_header(url)
        }
        fn set_cookie(&self, url: &Url, name: &str, value: &str) {
            self.0.set_cookie(url, name, value);
        }
        fn clear_cookies(&self) {
            self.0.clear_cookies();
        }
    }

    #[tokio::test]
    async fn cancellation_spends_the_order_and_failed_relogin_keeps_old_state_invalid() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let mut session = logged(&fake, &transport).await;
        session.transport = Arc::new(DelayedWrite(transport.clone()));
        let order = session.order;
        let old_id = session.attributes().session_id;
        {
            let pending = session.call_detailed_once(Request::general("SaisieMessage", json!({})));
            tokio::pin!(pending);
            tokio::select! {
                biased;
                _ = &mut pending => panic!("write should be waiting for its reply"),
                _ = std::future::ready(()) => {}
            }
        }
        assert_eq!(fake.functions().last().unwrap(), "SaisieMessage");
        assert_eq!(session.order, order + 2);
        assert!(!session.is_logged_in());
        let count = transport.request_count();
        assert_eq!(
            session
                .call_once(Request::general("SaisieMessage", json!({})))
                .await,
            Err(Error::SessionExpired)
        );
        assert_eq!(transport.request_count(), count);
        fake.edit(|state| state.refuse_access = Some(5));
        assert!(session
            .call(Request::general("PageMenus", json!({})))
            .await
            .is_err());
        assert_eq!(session.attributes().session_id, old_id);
        assert!(!session.is_logged_in());
    }

    #[test]
    fn every_nonzero_integer_enables_credential_case_comparison() {
        for value in [json!(-1), json!(1), json!(2), json!(true)] {
            assert!(comparison_flag(&value));
        }
        for value in [json!(0), json!(false), json!("1"), Value::Null] {
            assert!(!comparison_flag(&value));
        }
    }

    #[test]
    fn only_known_consultations_allow_replay() {
        assert!(Request::general("PageMenus", Value::Null).is_consultation());
        assert!(!Request::general("PageUnknown", Value::Null).is_consultation());
        assert!(
            Request::general("ListeMessages", json!({"marquerCommeLu": false})).is_consultation()
        );
        assert!(
            !Request::general("ListeMessages", json!({"marquerCommeLu": true})).is_consultation()
        );
        assert!(!Request::general("ListeMessages", json!({})).is_consultation());
        assert!(
            !Request::general("CentraleNotifications", json!({"estSaisie": true}))
                .is_consultation()
        );
    }

    #[tokio::test]
    async fn unreadable_write_replies_are_uncertain_and_never_replayed() {
        for function in ["SaisieMessage", "ListeMessages", "CustomWrite"] {
            let fake = Fake::new("", false, false);
            let transport = new_transport();
            let title = function;
            transport.route(
                move |request| {
                    request.method == Method::Post
                        && serde_json::from_slice::<Value>(&request.body)
                            .is_ok_and(|body| body["id"] == title)
                },
                |_| MockReply::json(&json!({"no": "00"})),
            );
            let mut session = logged(&fake, &transport).await;
            let before = transport.request_count();
            let request = Request::general(function, json!({"marquerCommeLu": true}));
            assert_eq!(
                session.call(request).await,
                Err(Error::WriteOutcomeUnknown { function })
            );
            assert_eq!(transport.request_count(), before + 1);
            assert_eq!(fake.state(|s| s.logins), 1);
        }
    }

    #[tokio::test]
    async fn an_expired_session_logs_in_again_once() {
        for code in [8, 10, 12, 13] {
            let fake = Fake::new("", false, false);
            let transport = new_transport();
            let mut session = logged(&fake, &transport).await;
            fake.edit(|s| s.expire_next = Some(code));
            let data = session
                .call(Request::new("PageMenus", 10, json!({"date": "x"})))
                .await
                .unwrap();
            assert_eq!(data["request"], json!({"date": "x"}));
            assert_eq!(fake.state(|s| s.logins), 2, "code {code}");
            assert_eq!(fake.state(|s| s.handshakes), 2);
            assert_eq!(
                fake.functions()[..6],
                [
                    "FonctionParametres",
                    "Identification",
                    "Authentification",
                    "ParametresUtilisateur",
                    "PageMenus",
                    "FonctionParametres"
                ]
            );
            // The retried call carries the same payload.
            assert_eq!(fake.calls().last().unwrap().1, json!({"date": "x"}));
            assert!(session.is_logged_in());
        }
    }

    #[tokio::test]
    async fn a_session_that_expires_again_gives_up_after_one_relogin() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let mut session = logged(&fake, &transport).await;
        fake.edit(|s| s.always_expire = true);
        let error = session
            .call(Request::general("PageMenus", Value::Null))
            .await
            .unwrap_err();
        assert!(error.is_session_expired());
        assert_eq!(fake.state(|s| s.logins), 2, "one fresh login, no more");
        assert!(matches!(
            session.keepalive().await,
            Err(Error::SessionExpired)
        ));
        assert_eq!(fake.state(|s| s.logins), 2, "keepalive never relogs");
    }

    #[tokio::test]
    async fn other_errors_are_mapped_without_relogin() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let mut session = logged(&fake, &transport).await;
        fake.edit(|s| s.expire_next = Some(25));
        let error = session
            .call(Request::general("X", Value::Null))
            .await
            .unwrap_err();
        assert_eq!(error, Error::RateLimited("server limit (code 25)".into()));
        // A rate limit is not an expiry: no re-login.
        assert_eq!(fake.state(|s| s.logins), 1);
        // The fake ends the session after any Erreur, so the next call meets
        // an expired session and does log in again.
        let data = session
            .call(Request::general("PageMenus", Value::Null))
            .await
            .unwrap();
        assert_eq!(data["func"], "PageMenus");
        assert_eq!(fake.state(|s| s.logins), 2);
    }

    #[tokio::test]
    async fn write_report_distinguishes_failure_cancellation_and_warning() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let mut session = logged(&fake, &transport).await;
        let request = || Request::general("SaisieAgenda", json!({}));
        fake.edit(|state| {
            state.report_next =
                Some(json!({"_erreurSaisie_": true, "_messagesErreur_": ["private"]}))
        });
        let failure = session.call_detailed_once(request()).await.unwrap_err();
        assert!(matches!(failure, Error::Refused(_)));
        assert!(!format!("{failure:?} {failure}").contains("private"));
        for messages in [json!([]), json!(["private"])] {
            fake.edit(|state| state.report_next = Some(json!({"_messagesErreur_": messages})));
            assert_eq!(
                session.call_detailed_once(request()).await,
                Err(Error::WriteCancelled {
                    function: "SaisieAgenda"
                })
            );
        }
        fake.edit(|state| {
            state.report_next =
                Some(json!({"messageTitre": "Notice", "messageCorps": "Warning", "record": true}))
        });
        let reply = session.call_detailed_once(request()).await.unwrap();
        let report = reply.rapport_saisie.unwrap();
        assert_eq!(report.warning.unwrap().message, "Warning");
        assert_eq!(report.raw["record"], true);
        fake.edit(|state| state.report_next = Some(json!({"_erreurSaisie_": "unknown verdict"})));
        assert_eq!(
            session.call_detailed_once(request()).await,
            Err(Error::WriteOutcomeUnknown {
                function: "SaisieAgenda"
            })
        );
    }

    #[tokio::test]
    async fn a_refused_call_names_the_function_and_omits_server_text() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let mut session = logged(&fake, &transport).await;
        fake.edit(|s| s.refuse_next = true);
        let error = session
            .call(Request::new("ListePeriodes", 198, json!({})))
            .await
            .unwrap_err();
        assert_eq!(
            error,
            Error::Refused("ListePeriodes refused (HTTP 200)".into())
        );
        // The session stays usable and no re-login happened.
        assert!(session
            .call(Request::new("ListePeriodes", 198, json!({})))
            .await
            .is_ok());
        assert_eq!(fake.state(|s| s.logins), 1);
    }

    #[tokio::test]
    async fn a_lost_session_without_credentials_is_not_retried() {
        // The session was logged in, then the server forgets it before the
        // call: with credentials stored a re-login happens, so remove them.
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let mut session = logged(&fake, &transport).await;
        session.credentials = None;
        fake.edit(|s| s.expire_next = Some(10));
        let error = session
            .call(Request::general("X", Value::Null))
            .await
            .unwrap_err();
        assert!(error.is_session_expired());
        assert_eq!(fake.state(|s| s.logins), 1);
    }

    #[tokio::test]
    async fn stale_objects_and_ip_suspension_do_not_trigger_replay() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let mut session = logged(&fake, &transport).await;
        fake.edit(|state| state.expire_next = Some(22));
        assert_eq!(
            session
                .call(Request::general("PageMenus", Value::Null))
                .await,
            Err(Error::StaleReferenceOnServer { code: 22 })
        );
        assert_eq!(fake.state(|state| state.logins), 1);

        let fake = Fake::new("", false, false);
        let transport = new_transport();
        transport.route(
            |request| {
                serde_json::from_slice::<Value>(&request.body)
                    .is_ok_and(|value| value["id"] == "PageMenus")
            },
            |_| MockReply::status(403).with_body("<html>Votre adresse IP a été suspendue</html>"),
        );
        let mut session = logged(&fake, &transport).await;
        assert_eq!(
            session
                .call(Request::general("PageMenus", Value::Null))
                .await,
            Err(Error::IpSuspended)
        );
        assert_eq!(fake.state(|state| state.logins), 1);
    }

    #[tokio::test]
    async fn handshake_and_exchange_check_response_identity() {
        for page in [
            MockReply::text("<body onload='Start({h:5,a:7})'>"),
            MockReply::text("<body onload='Start({h:0,a:6})'>"),
            MockReply::text("<body onload='Start({h:5,a:6})'>")
                .at(Url::parse("https://other.example/mobile.eleve.html").unwrap()),
        ] {
            let transport = new_transport();
            transport.push(page);
            assert!(Session::open(config(transport.clone(), Space::Student))
                .await
                .is_err());
            assert_eq!(transport.request_count(), 1);
        }

        for (field, value) in [
            ("session", Value::Null),
            ("session", json!(0)),
            ("session", json!("1001")),
            ("session", json!(2)),
            ("id", json!("OtherFunction")),
        ] {
            let fake = Fake::new("", false, false);
            let transport = new_transport();
            let responder = fake.clone();
            transport.route(
                |request| {
                    serde_json::from_slice::<Value>(&request.body)
                        .is_ok_and(|value| value["id"] == "PageMenus")
                },
                move |request| {
                    let reply = responder.handle_appelfonction(request);
                    let mut answer: Value = serde_json::from_slice(&reply.body).unwrap();
                    answer[field] = value.clone();
                    // A malformed numbered error cannot be mistaken for an expiry.
                    answer["Erreur"] = json!({"G": 10});
                    MockReply::json(&answer)
                },
            );
            let mut session = logged(&fake, &transport).await;
            assert_eq!(
                session
                    .call(Request::general("PageMenus", Value::Null))
                    .await,
                Err(Error::MalformedReply {
                    function: "PageMenus",
                    status: 200
                })
            );
            assert!(!session.is_logged_in());
            assert_eq!(fake.state(|state| state.logins), 1);
        }
    }

    #[tokio::test]
    async fn http_and_payload_failures_are_typed() {
        let transport = new_transport();
        transport.push(MockReply::text("<body onload=\"Start ({h:'5',a:6})\">"));
        transport.push_json(&json!({"id": "FonctionParametres", "session": 5, "no": "3fa959b13967e0ef176069e01e23c8d7", "dataSec": {"data": {"General": {}}}}));
        let error = Session::open(config(transport.clone(), Space::Student))
            .await
            .unwrap_err();
        assert!(
            matches!(error, Error::Crypto(_)),
            "the answer's number must be 2, not 1"
        );
        let transport = new_transport();
        transport.push(MockReply::text("<body onload=\"Start ({h:'5',a:6})\">"));
        transport.push(MockReply::status(500).with_body("boom <b>server</b>"));
        let error = Session::open(config(transport.clone(), Space::Student))
            .await
            .unwrap_err();
        assert_eq!(
            error,
            Error::Http {
                status: 500,
                body: String::new()
            }
        );
        let transport = new_transport();
        transport.push(MockReply::text("<body onload=\"Start ({h:'5',a:6})\">"));
        transport.push(MockReply::text("<html>not json</html>"));
        let error = Session::open(config(transport.clone(), Space::Student))
            .await
            .unwrap_err();
        assert_eq!(
            error,
            Error::MalformedReply {
                function: "FonctionParametres",
                status: 200
            }
        );
        // A server error on the handshake is mapped, not retried.
        let transport = new_transport();
        transport.push(MockReply::text("<body onload=\"Start ({h:'5',a:6})\">"));
        transport
            .push_json(&json!({"Erreur": {"G": 25, "Titre": "Trop de requêtes", "Message": ""}}));
        let error = Session::open(config(transport, Space::Student))
            .await
            .unwrap_err();
        assert_eq!(error, Error::RateLimited("server limit (code 25)".into()));
    }

    #[tokio::test]
    async fn parent_spaces_sign_with_the_selected_member() {
        let fake = Fake::new("", false, false);
        fake.edit(|s| {
            s.espace = 7;
            s.user_params = json!({
                "ressource": {"N": "p", "G": 4, "L": "Parent", "listeRessources": {"_T": 24, "V": [
                    {"N": "46#a", "G": 4, "L": "Enfant A"}, {"N": "46#b", "G": 4, "L": "Enfant B"}
                ]}},
                "listeOnglets": [{"G": 7}]
            });
        });
        let transport = new_transport();
        fake.install(&transport, "mobile.parent.html");
        let mut session = Session::open(config(transport.clone(), Space::Parent))
            .await
            .unwrap();
        session
            .login(&Credentials::Password {
                identifiant: "demonstration".into(),
                password: "pronotevs".into(),
                pour_ent: false,
            })
            .await
            .unwrap();
        assert_eq!(session.children().len(), 2);
        assert_eq!(session.member().unwrap()["L"], "Enfant A");
        session
            .call(Request::new("DernieresNotes", 198, json!({})))
            .await
            .unwrap();
        // The selected child travels as a reference of its N and G only.
        assert_eq!(
            fake.calls().pop().unwrap().2["membre"],
            json!({"N": "46#a", "G": 4})
        );
        session.select_member(session.children().remove(1));
        session
            .call(Request::new("DernieresNotes", 198, json!({})))
            .await
            .unwrap();
        assert_eq!(
            fake.calls().pop().unwrap().2["membre"],
            json!({"N": "46#b", "G": 4})
        );
        // A current explicit reference wins over the selected child.
        session
            .call(Request::new("DernieresNotes", 198, json!({})).with_member("46#a", 4))
            .await
            .unwrap();
        assert_eq!(
            fake.calls().pop().unwrap().2["membre"],
            json!({"N": "46#a", "G": 4})
        );

        let generation = session.generation();
        let old_child = session.member().unwrap().clone();
        fake.edit(|s| {
            s.expire_next = Some(10);
            s.user_params["ressource"]["listeRessources"]["V"][1]["N"] = json!("46#new");
        });
        let request = Request::new("DernieresNotes", 198, json!({}));
        assert_eq!(
            session.call(request.clone()).await,
            Err(Error::StaleReference)
        );
        assert_ne!(session.generation(), generation);
        assert!(session.member().is_none());
        session.select_member(old_child);
        let before = fake.calls().len();
        assert_eq!(
            session
                .call_detailed_in_generation(request.clone(), generation)
                .await,
            Err(Error::StaleReference)
        );
        assert_eq!(
            session
                .call_detailed_in_generation(
                    request.clone().with_member("46#b", 4),
                    session.generation()
                )
                .await,
            Err(Error::StaleReference)
        );
        assert_eq!(fake.calls().len(), before);
        session.select_member(session.children().remove(1));
        session
            .call_detailed_in_generation(request, session.generation())
            .await
            .unwrap();
        assert_eq!(
            fake.calls().pop().unwrap().2["membre"],
            json!({"N": "46#new", "G": 4})
        );
    }

    #[tokio::test]
    async fn period_genres_come_from_the_tab_lists_of_the_account_or_of_the_child() {
        // The fake lists one period, "105#t1", with the genre 1 of
        // FonctionParametres.
        let fake = Fake::new("", false, false);
        fake.edit(|s| {
            s.user_params = json!({
                "ressource": {"N": "46#s", "G": 4, "L": "Élève", "listeOngletsPourPeriodes": {"_T": 24, "V": [
                    {"G": 198, "listePeriodes": {"_T": 24, "V": [{"N": "105#t1", "G": 2, "L": "Trimestre 1"}]}}
                ]}},
                "listeOnglets": [{"G": 198}]
            });
        });
        let transport = new_transport();
        fake.install(&transport, "mobile.eleve.html");
        let mut session = Session::open(config(transport.clone(), Space::Student))
            .await
            .unwrap();
        session
            .login(&Credentials::Password {
                identifiant: "demonstration".into(),
                password: "pronotevs".into(),
                pour_ent: false,
            })
            .await
            .unwrap();
        assert_eq!(session.params().periods[0].genre, Some(1));
        assert_eq!(session.params().periods[0].tab_genre, Some(2));

        // A parent account has no period lists of its own: they hang on the
        // children, and follow the selected one.
        fake.edit(|s| {
            s.espace = 7;
            s.user_params = json!({
                "ressource": {"N": "p", "G": 5, "L": "Parent", "listeRessources": {"_T": 24, "V": [
                    {"N": "46#a", "G": 4, "L": "Enfant A", "listeOngletsPourPeriodes": {"_T": 24, "V": [
                        {"G": 198, "listePeriodes": {"_T": 24, "V": [{"N": "105#t1", "G": 2, "L": "Trimestre 1"}]}}
                    ]}},
                    {"N": "46#b", "G": 4, "L": "Enfant B", "listeOngletsPourPeriodes": {"_T": 24, "V": [
                        // A plain list is read too.
                        {"G": 198, "listePeriodes": [{"N": "105#t1", "G": 9, "L": "Trimestre 1"}]}
                    ]}}
                ]}},
                "listeOnglets": [{"G": 198}]
            });
        });
        fake.install(&transport, "mobile.parent.html");
        let mut session = Session::open(config(transport, Space::Parent))
            .await
            .unwrap();
        session
            .login(&Credentials::Password {
                identifiant: "demonstration".into(),
                password: "pronotevs".into(),
                pour_ent: false,
            })
            .await
            .unwrap();
        // The login selected the first child.
        let period = session.params().periods[0].clone();
        assert_eq!(period.tab_genre, Some(2));
        assert_eq!(
            period.tab_element(),
            json!({"N": "105#t1", "L": "Trimestre 1", "G": 2})
        );
        session.select_member(session.children().remove(1));
        assert_eq!(session.params().periods[0].tab_genre, Some(9));
        // FonctionParametres keeps its own genre.
        assert_eq!(session.params().periods[0].element()["G"], 1);
    }

    #[tokio::test]
    async fn replies_carry_the_signature_and_files() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let mut session = logged(&fake, &transport).await;
        let reply = session
            .call_detailed(Request::new("PageMenus", 10, Value::Null))
            .await
            .unwrap();
        assert_eq!(reply.data["func"], "PageMenus");
        assert_eq!(
            reply.signature["notifications"],
            json!({"compteurCentraleNotif": 2})
        );
        assert_eq!(reply.files, ["QUJD"]);
        assert_eq!(session.last_signature()["onglet"], 10);
        assert_eq!(fake.calls().pop().unwrap().1, Value::Null);
    }

    #[tokio::test]
    async fn keepalive_and_logout_use_the_navigation_calls() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let mut session = logged(&fake, &transport).await;
        session.keepalive().await.unwrap();
        let call = fake.calls().pop().unwrap();
        assert_eq!(
            (call.0.as_str(), call.1.clone(), call.2["onglet"].clone()),
            (
                "Navigation",
                json!({"onglet": 7, "ongletPrec": 7}),
                json!(7)
            )
        );
        // The logout carries neither a tab nor data.
        session.logout().await.unwrap();
        let call = fake.calls().pop().unwrap();
        assert_eq!(
            (call.0.as_str(), call.1.clone(), call.2.clone()),
            ("SaisieDeconnexion", Value::Null, Value::Null)
        );
        // A logout the server answers with an expiry is still a logout.
        let session = logged(&fake, &transport).await;
        fake.edit(|s| s.expire_next = Some(10));
        session.logout().await.unwrap();
    }

    #[tokio::test]
    async fn not_logged_in_calls_are_refused() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let mut session = opened(&fake, &transport).await;
        assert!(matches!(
            session.call(Request::general("X", Value::Null)).await,
            Err(Error::AuthFailed(_))
        ));
        assert!(matches!(
            session.keepalive().await,
            Err(Error::AuthFailed(_))
        ));
        session.logout().await.unwrap();
    }

    #[tokio::test]
    async fn download_resolves_urls_against_the_instance_root() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let session = logged(&fake, &transport).await;
        transport.route_url(
            "/UrlUnique/doc.pdf",
            MockReply::status(200).with_body("%PDF-1.4"),
        );
        transport.route_url(
            "https://cdn.test/x.pdf",
            MockReply::status(404).with_body("gone"),
        );
        let pdf = session.download("UrlUnique/doc.pdf?S=1").await.unwrap();
        assert_eq!(pdf, b"%PDF-1.4");
        // The language cookie goes along; session requests carry no other.
        assert_eq!(
            transport.requests().last().unwrap().header("Cookie"),
            Some("ielang=1033")
        );
        let before = transport.request_count();
        for foreign in [
            "https://cdn.test/x.pdf",
            "//cdn.test/x.pdf",
            "https://inst.test:444/x.pdf",
            "http://inst.test/x.pdf",
        ] {
            assert_eq!(
                session.download(foreign).await,
                Err(Error::UnsafeDestination)
            );
        }
        assert_eq!(transport.request_count(), before);
        transport.route_url(
            "/bounce",
            MockReply::status(302).redirect(302, "https://cdn.test/x.pdf"),
        );
        assert_eq!(
            session.download("/bounce").await,
            Err(Error::UnsafeDestination)
        );
        assert_eq!(transport.request_count(), before + 1);
        assert!(session.download("http://[::1").await.is_err());
        assert_eq!(
            session
                .download("FichiersExternes/opaque/a?Session=1")
                .await,
            Err(Error::StaleReference)
        );
    }

    #[tokio::test]
    async fn attachment_urls_encrypt_the_reference_with_the_session_key() {
        let fake = Fake::new("", false, false);
        let transport = new_transport();
        let session = logged(&fake, &transport).await;
        let (key, iv) = fake.state(|s| (s.key, s.iv));
        let token = |json: &str| hex_lower(&aes_encrypt(&key, &iv, json.as_bytes()));
        // A typed element, as the lesson log lists its attachments.
        let file = json!({"_T": 24, "V": {
            "N": "37#pj", "G": 1, "L": "Devoir &amp; cours &#039;1&#039;.pdf", "estUnLienInterne": false
        }});
        let url = session.attachment_url(&file).unwrap();
        assert_eq!(
            url.as_str(),
            format!(
                "https://inst.test/pronote/FichiersExternes/{}/Devoir%20%26%20cours%20%271%27.pdf?Session=1001",
                token(r#"{"N":"37#pj","Actif":true}"#)
            )
        );
        // Non-ASCII names travel as UTF-8.
        let file = json!({"N": "37#pj", "G": 1, "L": "Éléve_2.pdf"});
        assert!(session
            .attachment_url(&file)
            .unwrap()
            .path()
            .ends_with("/%C3%89l%C3%A9ve_2.pdf"));
        // A stored link asks for the literal `link` segment.
        let link = json!({"N": "37#lnk", "G": 0, "L": "https://x.test/a"});
        assert_eq!(
            session.attachment_url(&link).unwrap().as_str(),
            format!(
                "https://inst.test/pronote/FichiersExternes/{}/link?Session=1001",
                token(r#"{"N":"37#lnk","Actif":true}"#)
            )
        );
        // What cannot be downloaded is reported, not guessed.
        let cloud = json!({"N": "37#c", "G": 2, "L": "x"});
        assert!(matches!(
            session.attachment_url(&cloud),
            Err(Error::Unsupported(_))
        ));
        assert_eq!(
            session.attachment_url(&json!({"G": 1, "L": "x"})),
            Err(Error::Protocol("the attachment has no reference".into()))
        );
        assert_eq!(
            session.attachment_url(&json!({"N": "37#x", "L": "x"})),
            Err(Error::Protocol("the attachment has no kind".into()))
        );
        assert_eq!(
            session.attachment_url(&json!({"N": "37#x", "G": 1})),
            Err(Error::Protocol("the attachment has no file name".into()))
        );
        // The file is an ordinary GET of the transport: no request number
        // is spent on it.
        transport.route_url(
            "FichiersExternes/",
            MockReply::status(200)
                .with_header("Content-Type", "application/pdf")
                .with_body("%PDF-1.4"),
        );
        let file = json!({"N": "37#pj", "G": 1, "L": "Devoir &amp; cours &#039;1&#039;.pdf"});
        let url = session.attachment_url(&file).unwrap();
        assert_eq!(session.download(url.as_str()).await.unwrap(), b"%PDF-1.4");
        assert_eq!(transport.requests().last().unwrap().url, url);
        assert_eq!(fake.state(|s| s.order), 9);
    }

    #[test]
    fn instance_root_keeps_the_directory_of_the_page() {
        let root = |text: &str| {
            instance_root(&Url::parse(text).unwrap())
                .unwrap()
                .as_str()
                .to_owned()
        };
        assert_eq!(
            root("https://host/pronote/mobile.eleve.html?x=1#y"),
            "https://host/pronote/"
        );
        assert_eq!(root("https://host/pronote/"), "https://host/pronote/");
        assert_eq!(root("https://host/pronote"), "https://host/pronote/");
        assert_eq!(root("https://host/"), "https://host/");
        assert_eq!(
            root("http://10.0.0.5/PRONOTE/Parent.html"),
            "http://10.0.0.5/PRONOTE/"
        );
        assert_eq!(
            root("https://user:pw@host/a/b/eleve.html"),
            "https://host/a/b/"
        );
    }

    #[test]
    fn language_cookie_follows_the_first_language_tag() {
        assert_eq!(language_cookie("fr-FR,fr;q=0.9"), Some("1036".into()));
        assert_eq!(language_cookie("en-US,en;q=0.9"), Some("1033".into()));
        assert_eq!(language_cookie("it"), Some("1040".into()));
        assert_eq!(language_cookie("es-ES"), Some("3082".into()));
        assert_eq!(language_cookie("de-DE,de;q=0.9"), None);
        assert_eq!(language_cookie(""), None);
    }

    #[test]
    fn credentials_refresh_their_token() {
        let qr = Credentials::QrCode {
            login: "l".into(),
            jeton: "j".into(),
            app_uuid: "u".into(),
            account_pin: Some("1".into()),
            device_name: Some("d".into()),
        };
        let token = qr.with_mobile_token(Some("T"));
        assert!(matches!(token, Credentials::MobileToken { ref token, .. } if token == "T"));
        assert!(matches!(
            qr.with_mobile_token(None),
            Credentials::QrCode { .. }
        ));
        assert_eq!(token.app_uuid(), Some("u"));
        assert_eq!(token.account_pin(), Some("1"));
        assert_eq!(token.device_name(), Some("d"));
        let password = Credentials::Password {
            identifiant: "i".into(),
            password: "p".into(),
            pour_ent: false,
        };
        assert_eq!(password.app_uuid(), None);
        assert_eq!(password.login(), "i");
        assert_eq!(qr.secret(), "j");
    }
}
