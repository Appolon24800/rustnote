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
    transport: Option<Arc<dyn Transport>>,
}

impl SessionApi {
    /// Wraps an authenticated session for data requests.
    pub fn new(session: Session, space: Space) -> Self {
        Self {
            session: Mutex::new(session),
            space,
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
            // The skeleton accepts numeric IDs. Inferring the field type also
            // supports an opaque string once the protocol can send one.
            let id = member.id.parse().map_err(|_| {
                Error::Unsupported(
                    "this protocol build cannot send opaque parent member IDs".into(),
                )
            })?;
            request.member = Some((id, member.kind.unwrap_or(4)));
        }
        self.session.lock().await.call(request).await
    }

    async fn params(&self) -> InstanceParams {
        self.session.lock().await.params().clone()
    }

    async fn user_params(&self) -> Value {
        self.session.lock().await.user_params().clone()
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
