//! Object-safe access to one authenticated PRONOTE session.

use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use pronote_protocol::{Error, InstanceParams, Request, Session, Space};
use serde_json::Value;
use tokio::sync::Mutex;
use url::Url;

use crate::model::Reference;

/// Requests and metadata from an authenticated API or an offline replay.
#[async_trait]
pub trait PronoteApi: Send + Sync {
    /// Sends a data request for the given parent member and returns its payload.
    async fn call(&self, request: Request, member: Option<&Reference>) -> Result<Value, Error>;

    /// Returns an epoch that changes before new login-scoped references become visible.
    /// APIs representing exactly one session may use the default.
    fn generation(&self) -> u64 {
        0
    }

    /// Sends a request only on the generation that supplied its references.
    /// Reconnecting implementations must check this under their send lock,
    /// then return `SessionExpired` without replaying the old request.
    async fn call_at_generation(
        &self,
        generation: u64,
        request: Request,
        member: Option<&Reference>,
    ) -> Result<Value, Error> {
        if self.generation() != generation {
            return Err(Error::SessionExpired);
        }
        self.call(request, member).await
    }

    /// Sends a live selection or mutation without replaying it on another login.
    async fn call_once_at_generation(
        &self,
        _generation: u64,
        _request: Request,
        _member: Option<&Reference>,
    ) -> Result<Value, Error> {
        Err(Error::Unsupported(
            "session-bound actions require Session::call_once and Session::call_detailed_once"
                .into(),
        ))
    }

    /// Copies the current instance settings.
    async fn params(&self) -> InstanceParams;

    /// Copies user parameters, including references from the current login.
    async fn user_params(&self) -> Value;

    /// Returns the authenticated space.
    fn space(&self) -> Space;

    /// Retrieves a file using the authenticated client, if available.
    async fn download(&self, _url: Url) -> Result<Vec<u8>, Error> {
        Err(Error::Unsupported("file download".into()))
    }

    /// Downloads a current file by the opaque reference supplied on its
    /// source page. Refused unless the API holds an authenticated session.
    async fn download_attachment(
        &self,
        _generation: u64,
        _file: &Reference,
    ) -> Result<Vec<u8>, Error> {
        Err(Error::Unsupported(
            "this API cannot download attachments".into(),
        ))
    }
}

/// Serializes access to a protocol session while preserving its request order.
pub struct SessionApi {
    session: Mutex<Session>,
    space: Space,
    params: InstanceParams,
    user_params: Value,
    session_number: i64,
    retired: AtomicBool,
    reconnect: bool,
}

impl SessionApi {
    /// Wraps an authenticated session for data requests.
    pub fn new(session: Session, space: Space) -> Self {
        let params = session.params().clone();
        let user_params = session.user_params().clone();
        let session_number = session.attributes().session_id;
        Self {
            session: Mutex::new(session),
            space,
            params,
            user_params,
            session_number,
            retired: AtomicBool::new(false),
            reconnect: true,
        }
    }

    /// Leaves reauthentication to the caller, which can load and save the
    /// current mobile credential before using any new session references.
    pub fn without_reconnect(mut self) -> Self {
        self.reconnect = false;
        self
    }
}

fn with_member(mut request: Request, member: Option<&Reference>) -> Result<Request, Error> {
    if let Some(member) = member {
        let kind = member
            .kind
            .ok_or_else(|| Error::Protocol("parent member lacks kind".into()))?;
        let id = if member.numeric {
            member
                .id
                .parse::<i64>()
                .map(Value::from)
                .map_err(|_| Error::Protocol("invalid numeric parent member".into()))?
        } else {
            Value::String(member.id.clone())
        };
        request.member = Some((id, kind));
    }
    Ok(request)
}

#[async_trait]
impl PronoteApi for SessionApi {
    async fn call(&self, request: Request, member: Option<&Reference>) -> Result<Value, Error> {
        let mut session = self.session.lock().await;
        if self.retired.load(Ordering::Acquire) {
            return Err(Error::SessionExpired);
        }
        let request = with_member(request, member)?;
        let result = if self.reconnect {
            session.call(request).await
        } else {
            session.call_once(request).await
        };
        // The current protocol may have replayed a read after logging in. Its
        // response must never be shown or cached under a former member.
        if session.attributes().session_id != self.session_number {
            self.retired.store(true, Ordering::Release);
            return Err(Error::SessionExpired);
        }
        if !self.reconnect
            && (!session.is_logged_in() || result.as_ref().is_err_and(Error::is_session_lost))
        {
            self.retired.store(true, Ordering::Release);
        }
        result
    }

    fn generation(&self) -> u64 {
        u64::from(self.retired.load(Ordering::Acquire))
    }

    async fn call_at_generation(
        &self,
        generation: u64,
        request: Request,
        member: Option<&Reference>,
    ) -> Result<Value, Error> {
        self.call_once_at_generation(generation, request, member)
            .await
    }

    async fn call_once_at_generation(
        &self,
        generation: u64,
        request: Request,
        member: Option<&Reference>,
    ) -> Result<Value, Error> {
        let mut session = self.session.lock().await;
        if self.retired.load(Ordering::Acquire) || self.generation() != generation {
            return Err(Error::SessionExpired);
        }
        let result = session
            .call_detailed_once(with_member(request, member)?)
            .await;
        if !session.is_logged_in() || result.as_ref().is_err_and(Error::is_session_lost) {
            self.retired.store(true, Ordering::Release);
        }
        result.map(|reply| {
            let Some(report) = reply.rapport_saisie else {
                return reply.data;
            };
            let mut fields = match reply.data {
                Value::Object(fields) => fields,
                Value::Null => Default::default(),
                data => return serde_json::json!({"data": data, "RapportSaisie": report.raw}),
            };
            fields.insert("RapportSaisie".into(), report.raw);
            Value::Object(fields)
        })
    }

    async fn download_attachment(
        &self,
        generation: u64,
        file: &Reference,
    ) -> Result<Vec<u8>, Error> {
        let session = self.session.lock().await;
        if self.retired.load(Ordering::Acquire) || self.generation() != generation {
            return Err(Error::SessionExpired);
        }
        // The reference is valid for this session only: the instance
        // encrypts it into the download URL with the session key.
        let piece = serde_json::json!({
            "N": file.id,
            "G": file.kind.unwrap_or(1),
            "L": file.label,
        });
        let url = session.attachment_url(&piece)?;
        session.download(url.as_str()).await
    }

    async fn params(&self) -> InstanceParams {
        self.params.clone()
    }

    async fn user_params(&self) -> Value {
        self.user_params.clone()
    }

    fn space(&self) -> Space {
        self.space
    }

    async fn download(&self, url: Url) -> Result<Vec<u8>, Error> {
        let session = self.session.lock().await;
        if self.retired.load(Ordering::Acquire) {
            return Err(Error::SessionExpired);
        }
        if url.origin() != session.root().origin()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(Error::Protocol(
                "invalid document origin or credentials".into(),
            ));
        }
        session.download(url.as_str()).await
    }
}
