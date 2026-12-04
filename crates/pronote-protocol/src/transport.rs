//! HTTP transport with a cookie jar.
//!
//! `Session` and the ENT flows share one `Transport` so that cookies set by an
//! ENT login are sent with the session's first request. Tests use a transport
//! that replays canned responses.

use async_trait::async_trait;
use url::Url;

use crate::error::Result;

/// HTTP method, limited to what the protocol uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// One outgoing request.
#[derive(Debug, Clone)]
pub struct Request {
    pub method: Method,
    pub url: Url,
    /// Extra headers, sent in addition to the transport's defaults.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Follow 3xx redirects automatically. Disable to observe a redirect
    /// target, which the CAS flows need.
    pub follow_redirects: bool,
}

impl Request {
    pub fn get(url: Url) -> Self {
        Self {
            method: Method::Get,
            url,
            headers: Vec::new(),
            body: Vec::new(),
            follow_redirects: true,
        }
    }

    pub fn post(url: Url, body: impl Into<Vec<u8>>) -> Self {
        Self {
            method: Method::Post,
            url,
            headers: Vec::new(),
            body: body.into(),
            follow_redirects: true,
        }
    }
}

/// One response, after any redirects were followed.
#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The final URL when redirects were followed, otherwise `request.url`.
    pub final_url: Url,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn text(&self) -> Result<String> {
        String::from_utf8(self.body.clone())
            .map_err(|e| crate::error::Error::Protocol(format!("non utf-8 body: {e}")))
    }
}

/// Object-safe HTTP client with a persistent cookie jar.
#[async_trait]
pub trait Transport: Send + Sync {
    async fn request(&self, request: Request) -> Result<Response>;

    /// Cookies for `url` as a `Cookie` header value.
    fn cookie_header(&self, url: &Url) -> Option<String>;

    /// Adds or replaces a cookie for `url`.
    fn set_cookie(&self, url: &Url, name: &str, value: &str);

    /// Removes every cookie.
    fn clear_cookies(&self);
}
