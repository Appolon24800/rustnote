//! Object-safe access to one authenticated PRONOTE session.

use std::sync::Arc;

use async_trait::async_trait;
use pronote_protocol::{Error, InstanceParams, Request, Session, Space, Transport};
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
}

/// Serializes access to a protocol session while preserving its request order.
pub struct SessionApi {
    session: Mutex<Session>,
    space: Space,
    params: InstanceParams,
    user_params: Value,
    transport: Option<Arc<dyn Transport>>,
}

impl SessionApi {
    /// Wraps an authenticated session for data requests.
    pub fn new(session: Session, space: Space) -> Self {
        let params = session.params().clone();
        let user_params = session.user_params().clone();
        Self {
            session: Mutex::new(session),
            space,
            params,
            user_params,
            transport: None,
        }
    }

    /// Shares the session's authenticated transport for document downloads.
    pub fn with_transport(mut self, transport: Arc<dyn Transport>) -> Self {
        self.transport = Some(transport);
        self
    }
}

#[async_trait]
impl PronoteApi for SessionApi {
    async fn call(&self, mut request: Request, member: Option<&Reference>) -> Result<Value, Error> {
        if let Some(member) = member {
            let kind = member
                .kind
                .ok_or_else(|| Error::Protocol("parent member lacks kind".into()))?;
            request.member = Some((Value::String(member.id.clone()), kind));
        }
        self.session.lock().await.call(request).await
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
        let transport = self
            .transport
            .as_ref()
            .ok_or_else(|| Error::Unsupported("authenticated file transport".into()))?;
        let response = transport
            .request(pronote_protocol::transport::Request::get(url))
            .await?;
        if (200..300).contains(&response.status) {
            Ok(response.body)
        } else {
            Err(Error::Http {
                status: response.status,
                body: "document download failed".into(),
            })
        }
    }
}
