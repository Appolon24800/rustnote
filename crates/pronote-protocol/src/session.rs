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
//! `no` field.

use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::Value;
use url::Url;

use crate::error::Result;
use crate::html::SessionAttributes;
use crate::space::Space;
use crate::transport::Transport;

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
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PeriodRef {
    /// Opaque server reference (`N`), for example `105#La4q…`.
    pub id: String,
    pub name: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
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
}

impl InstanceParams {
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

/// A request to a PRONOTE function.
#[derive(Debug, Clone)]
pub struct Request {
    /// Function name, for example `PageEmploiDuTemps`.
    pub function: &'static str,
    /// Tab (`onglet`) number sent as the signature.
    pub onglet: Option<u32>,
    /// Payload placed under `data`.
    pub data: Value,
    /// For parent accounts: `(N, G)` of the child the request is for. `N` is an
    /// opaque server reference.
    pub member: Option<(String, i64)>,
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
}

/// An authenticated session with a PRONOTE instance.
pub struct Session {
    attributes: SessionAttributes,
    params: InstanceParams,
    user_params: Value,
    transport: Arc<dyn Transport>,
    config: SessionConfig,
}

impl Session {
    /// Performs steps 1 and 2 of the sequence: fetches the espace page and
    /// calls `FonctionParametres` with a fresh IV.
    pub async fn open(config: SessionConfig) -> Result<Session> {
        let _ = config;
        todo!("GET espace page, parse attributes, POST FonctionParametres")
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

    /// Logs in and loads `ParametresUtilisateur`. On success the session key
    /// is the one derived during authentication.
    pub async fn login(&mut self, credentials: &Credentials) -> Result<AuthInfo> {
        let _ = credentials;
        todo!("Identification, Authentification, ParametresUtilisateur")
    }

    /// Sends a request and returns the `dataSec.data` object.
    ///
    /// Retries once with a fresh login when the server reports an expired
    /// session, when the credentials are stored in the session.
    pub async fn call(&mut self, request: Request) -> Result<Value> {
        let _ = request;
        todo!("build body, compress, encrypt, POST, decrypt, inflate")
    }

    /// `Navigation` on tab 7, which the web client sends after two minutes
    /// of inactivity to keep the session alive.
    pub async fn keepalive(&mut self) -> Result<()> {
        todo!("Navigation")
    }

    /// `SaisieDeconnexion`, then drops the session.
    pub async fn logout(self) -> Result<()> {
        todo!("SaisieDeconnexion")
    }
}
