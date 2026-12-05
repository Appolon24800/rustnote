//! HTTP transport with a cookie jar.
//!
//! `Session` and the ENT flows share one `Transport` so that cookies set by an
//! ENT login are sent with the session's first request. Tests use a transport
//! that replays canned responses.
//!
//! * [`ReqwestTransport`] talks to real instances over rustls. It checks
//!   each redirect before making the next request.
//! * [`MockTransport`] answers from a queue of canned replies or from closures
//!   matched on the request, stores cookies, and can replay redirect chains.

use std::collections::VecDeque;
use std::fmt;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use reqwest::cookie::CookieStore;
use url::Url;

use crate::error::{Error, Result};

/// User agent the transports send unless another one is configured. Instances
/// answer "browser not supported" pages to old or missing user agents.
pub const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 \
(KHTML, like Gecko) Chrome/126.0.0.0 Mobile Safari/537.36";

/// HTTP method, limited to what the protocol uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Method::Get => "GET",
            Method::Post => "POST",
        })
    }
}

const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;
const FILE_LIMIT: usize = 64 * 1024 * 1024;

/// One outgoing request.
#[derive(Clone)]
pub struct Request {
    pub method: Method,
    pub url: Url,
    /// Extra headers, sent in addition to the transport's defaults.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Follow 3xx redirects automatically. Disable to observe a redirect
    /// target, which the CAS flows need.
    pub follow_redirects: bool,
    allow_http: bool,
    same_origin_only: bool,
    response_limit: usize,
    cookies: Cookies,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cookies {
    SendAndStore,
    StoreOnly,
    Omit,
}

impl Request {
    pub fn get(url: Url) -> Self {
        Self {
            method: Method::Get,
            url,
            headers: Vec::new(),
            body: Vec::new(),
            follow_redirects: true,
            allow_http: false,
            same_origin_only: false,
            response_limit: RESPONSE_LIMIT,
            cookies: Cookies::SendAndStore,
        }
    }

    pub fn post(url: Url, body: impl Into<Vec<u8>>) -> Self {
        Self {
            method: Method::Post,
            url,
            headers: Vec::new(),
            body: body.into(),
            follow_redirects: true,
            allow_http: false,
            same_origin_only: false,
            response_limit: RESPONSE_LIMIT,
            cookies: Cookies::SendAndStore,
        }
    }

    /// Adds a header and returns the request.
    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// Chooses whether redirects are followed and returns the request.
    pub fn following_redirects(mut self, follow: bool) -> Self {
        self.follow_redirects = follow;
        self
    }

    pub(crate) fn for_instance(mut self, allow_http: bool) -> Self {
        self.allow_http = allow_http;
        self.same_origin_only = true;
        self
    }

    pub(crate) fn for_file(mut self) -> Self {
        self.response_limit = FILE_LIMIT;
        self
    }

    /// Excludes account cookies and discards any cookies in the response.
    pub fn without_cookies(mut self) -> Self {
        self.cookies = Cookies::Omit;
        self.headers
            .retain(|(name, _)| !name.eq_ignore_ascii_case("Cookie"));
        self
    }

    /// Whether this hop may send cookies from the transport's account jar.
    pub fn sends_cookies(&self) -> bool {
        self.cookies == Cookies::SendAndStore
    }

    fn redirect(&mut self, status: u16, location: &str) -> Result<()> {
        let target = self
            .url
            .join(location)
            .map_err(|_| Error::UnsafeDestination)?;
        validate_http_url(&target, self.allow_http && self.url.scheme() == "http")?;
        let same_origin = self.url.origin() == target.origin();
        if !same_origin && (self.same_origin_only || matches!(status, 307 | 308)) {
            return Err(Error::UnsafeDestination);
        }
        let drop_body = !same_origin
            || status == 303
            || (matches!(status, 301 | 302) && self.method == Method::Post);
        if drop_body {
            self.method = Method::Get;
            self.body.clear();
            self.headers.retain(|(name, _)| {
                !name.to_ascii_lowercase().starts_with("content-")
                    && !name.eq_ignore_ascii_case("transfer-encoding")
            });
        }
        if !same_origin {
            // Caller-provided headers may carry application credentials.
            self.headers.clear();
            if self.sends_cookies() {
                self.cookies = Cookies::StoreOnly;
            }
        }
        self.url = target;
        Ok(())
    }

    /// Value of the first header with that name, if any.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

pub(crate) fn validate_http_url(url: &Url, allow_http: bool) -> Result<()> {
    if (url.scheme() == "https" || (allow_http && url.scheme() == "http"))
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
    {
        Ok(())
    } else {
        Err(Error::UnsafeDestination)
    }
}

/// One response, after any redirects were followed.
#[derive(Clone)]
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

    /// Every value of the header with that name.
    pub fn headers_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.headers
            .iter()
            .filter(move |(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn text(&self) -> Result<String> {
        String::from_utf8(self.body.clone())
            .map_err(|_| Error::Protocol("response is not UTF-8".into()))
    }

    /// Parses the body as JSON.
    pub fn json(&self) -> Result<serde_json::Value> {
        serde_json::from_slice(&self.body)
            .map_err(|_| Error::Protocol("response is not JSON".into()))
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

#[derive(Clone, PartialEq, Eq)]
struct StoredCookie {
    name: String,
    value: String,
    origin: url::Origin,
    path: String,
    http_only: bool,
    /// Unix time in seconds after which the cookie is dropped.
    expires: Option<u64>,
}

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Path a cookie gets when `Set-Cookie` names none: the directory of the
/// request path.
fn default_path(path: &str) -> String {
    if !path.starts_with('/') {
        return "/".into();
    }
    match path.rfind('/') {
        Some(0) | None => "/".into(),
        Some(i) => path[..i].to_owned(),
    }
}

fn path_matches(request_path: &str, cookie_path: &str) -> bool {
    if request_path == cookie_path {
        return true;
    }
    request_path.starts_with(cookie_path)
        && (cookie_path.ends_with('/') || request_path[cookie_path.len()..].starts_with('/'))
}

const MAX_COOKIE_BYTES: usize = 4096;
const MAX_COOKIES: usize = 64;

/// An origin-scoped cookie jar with bounded storage and path matching.
/// Domain cookies are rejected, including cookies for public suffixes.
#[derive(Default)]
pub struct CookieJar {
    cookies: Mutex<Vec<StoredCookie>>,
}

impl CookieJar {
    pub fn new() -> Self {
        Self::default()
    }

    /// Stores one `Set-Cookie` header value received from `url`.
    pub fn store(&self, url: &Url, set_cookie: &str) {
        self.store_at(url, set_cookie, now_seconds());
    }

    fn store_at(&self, url: &Url, set_cookie: &str, now: u64) {
        if set_cookie.len() > MAX_COOKIE_BYTES || validate_http_url(url, true).is_err() {
            return;
        }
        let mut parts = set_cookie.split(';');
        let Some((name, value)) = parts.next().and_then(|pair| pair.trim().split_once('=')) else {
            return;
        };
        let name = name.trim();
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(value);
        if name.is_empty()
            || reqwest::header::HeaderName::from_bytes(name.as_bytes()).is_err()
            || !value.bytes().all(
                |byte| matches!(byte, 0x21 | 0x23..=0x2b | 0x2d..=0x3a | 0x3c..=0x5b | 0x5d..=0x7e),
            )
        {
            return;
        }
        let mut path = default_path(url.path());
        let mut root_path = false;
        let mut secure = false;
        let mut http_only = false;
        let mut same_site_none = false;
        let mut max_age = None;
        let mut expires = None;
        for attr in parts {
            let attr = attr.trim();
            let (key, value) = attr
                .split_once('=')
                .map_or((attr, ""), |(key, value)| (key.trim(), value.trim()));
            match key.to_ascii_lowercase().as_str() {
                "domain" => return,
                "path" if value.starts_with('/') => {
                    path = value.to_owned();
                    root_path = value == "/";
                }
                "secure" => secure = true,
                "httponly" => http_only = true,
                "samesite" => same_site_none = value.eq_ignore_ascii_case("None"),
                "max-age" => max_age = value.parse::<i64>().ok(),
                "expires" => expires = cookie_expiry(value),
                _ => {}
            }
        }
        let lower_name = name.to_ascii_lowercase();
        if (secure && url.scheme() != "https")
            || (lower_name.starts_with("__secure-") && !secure)
            || (lower_name.starts_with("__host-") && !(secure && root_path))
            || (same_site_none && !secure)
        {
            return;
        }

        let expires = max_age
            .map(|seconds| {
                if seconds <= 0 {
                    now
                } else {
                    now.saturating_add(seconds as u64)
                }
            })
            .or(expires);
        let origin = url.origin();
        let mut cookies = self.cookies.lock().unwrap_or_else(|e| e.into_inner());
        cookies.retain(|cookie| {
            cookie.expires.is_none_or(|expires| expires > now)
                && !(cookie.name == name && cookie.origin == origin && cookie.path == path)
        });
        if expires.is_some_and(|expires| expires <= now) || cookies.len() >= MAX_COOKIES {
            return;
        }
        cookies.push(StoredCookie {
            name: name.into(),
            value: value.into(),
            origin,
            path,
            http_only,
            expires,
        });
    }

    /// Adds or replaces a host-only cookie for `url`, valid for every path.
    pub fn set(&self, url: &Url, name: &str, value: &str) {
        if name.contains(['=', ';'])
            || value.contains(';')
            || name.len().saturating_add(value.len()) > MAX_COOKIE_BYTES
        {
            return;
        }
        let secure = if url.scheme() == "https" {
            "; Secure"
        } else {
            ""
        };
        self.store(url, &format!("{name}={value}; Path=/{secure}"));
    }

    /// Non-HttpOnly cookies for this origin and path.
    pub fn header_for(&self, url: &Url) -> Option<String> {
        self.header_at(url, now_seconds(), false)
    }

    fn header_at(&self, url: &Url, now: u64, include_http_only: bool) -> Option<String> {
        let origin = url.origin();
        let mut cookies = self.cookies.lock().unwrap_or_else(|e| e.into_inner());
        cookies.retain(|c| c.expires.is_none_or(|e| e > now));
        let mut matching: Vec<&StoredCookie> = cookies
            .iter()
            .filter(|c| {
                (include_http_only || !c.http_only)
                    && c.origin == origin
                    && path_matches(url.path(), &c.path)
            })
            .collect();
        // Longer paths first, as browsers send them.
        matching.sort_by_key(|c| std::cmp::Reverse(c.path.len()));
        let joined = matching
            .iter()
            .map(|c| format!("{}={}", c.name, c.value))
            .collect::<Vec<_>>()
            .join("; ");
        (!joined.is_empty()).then_some(joined)
    }

    /// Drops every cookie.
    pub fn clear(&self) {
        self.cookies
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    /// Number of stored cookies.
    pub fn len(&self) -> usize {
        self.cookies.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// True when the jar holds no cookie.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn cookie_expiry(value: &str) -> Option<u64> {
    let timestamp = chrono::DateTime::parse_from_rfc2822(value)
        .map(|date| date.timestamp())
        .or_else(|_| {
            chrono::NaiveDateTime::parse_from_str(value, "%a, %d-%b-%Y %H:%M:%S GMT")
                .map(|date| date.and_utc().timestamp())
        })
        .ok()?;
    Some(timestamp.max(0) as u64)
}

impl reqwest::cookie::CookieStore for CookieJar {
    fn set_cookies(
        &self,
        cookie_headers: &mut dyn Iterator<Item = &reqwest::header::HeaderValue>,
        url: &Url,
    ) {
        for header in cookie_headers {
            if let Ok(text) = header.to_str() {
                self.store(url, text);
            }
        }
    }

    fn cookies(&self, url: &Url) -> Option<reqwest::header::HeaderValue> {
        self.header_at(url, now_seconds(), true)
            .and_then(|value| reqwest::header::HeaderValue::from_str(&value).ok())
    }
}

/// Transport over rustls for real instances.
///
/// The client sends the configured user agent and `Accept-Language` on every
/// request, stores cookies in its jar and applies the timeout given to the
/// builder (60 seconds by default).
pub struct ReqwestTransport {
    client: reqwest::Client,
    timeout: Duration,
    max_redirects: usize,
    jar: CookieJar,
    user_agent: String,
    accept_language: Option<String>,
}

/// Builder of [`ReqwestTransport`].
#[derive(Clone)]
pub struct ReqwestTransportBuilder {
    user_agent: String,
    accept_language: Option<String>,
    timeout: Option<Duration>,
    connect_timeout: Option<Duration>,
    max_redirects: usize,
}

impl Default for ReqwestTransportBuilder {
    fn default() -> Self {
        Self {
            user_agent: DEFAULT_USER_AGENT.to_owned(),
            accept_language: None,
            timeout: Some(Duration::from_secs(60)),
            connect_timeout: Some(Duration::from_secs(20)),
            max_redirects: 10,
        }
    }
}

impl ReqwestTransportBuilder {
    /// Starts from [`DEFAULT_USER_AGENT`], 60 second and 20 second timeouts,
    /// and at most 10 redirects.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sends this `User-Agent` instead of the default one.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = user_agent.into();
        self
    }

    /// Sends this `Accept-Language` on every request.
    pub fn accept_language(mut self, accept_language: impl Into<String>) -> Self {
        self.accept_language = Some(accept_language.into());
        self
    }

    /// Limits the whole request, redirects included. `None` restores the default.
    pub fn timeout(mut self, timeout: Option<Duration>) -> Self {
        self.timeout = timeout;
        self
    }

    /// Limits connection establishment. `None` restores the default.
    pub fn connect_timeout(mut self, timeout: Option<Duration>) -> Self {
        self.connect_timeout = timeout;
        self
    }

    /// Limits how many redirects a request with `follow_redirects` follows.
    pub fn max_redirects(mut self, max: usize) -> Self {
        self.max_redirects = max;
        self
    }

    /// Builds the transport. Fails when the TLS backend cannot start.
    pub fn build(self) -> Result<ReqwestTransport> {
        let jar = CookieJar::new();
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .referer(false)
            .retry(reqwest::retry::never())
            .connect_timeout(self.connect_timeout.unwrap_or(Duration::from_secs(20)))
            .build()
            .map_err(|_| Error::Transport("cannot build the HTTP client".into()))?;
        Ok(ReqwestTransport {
            client,
            timeout: self.timeout.unwrap_or(Duration::from_secs(60)),
            max_redirects: self.max_redirects,
            jar,
            user_agent: self.user_agent,
            accept_language: self.accept_language,
        })
    }
}

impl ReqwestTransport {
    /// Transport with the default builder settings and this user agent.
    pub fn new(user_agent: impl Into<String>) -> Result<Self> {
        ReqwestTransportBuilder::new()
            .user_agent(user_agent)
            .build()
    }

    /// Transport with the default builder settings.
    pub fn default_client() -> Result<Self> {
        ReqwestTransportBuilder::new().build()
    }

    /// The user agent sent on every request.
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// The cookie jar the transport uses.
    pub fn jar(&self) -> &CookieJar {
        &self.jar
    }
}

#[async_trait]
impl Transport for ReqwestTransport {
    async fn request(&self, mut request: Request) -> Result<Response> {
        validate_http_url(&request.url, request.allow_http)?;
        let start = Instant::now();
        let mut redirects = 0;
        let mut response = loop {
            let time_left = self
                .timeout
                .checked_sub(start.elapsed())
                .filter(|time| !time.is_zero())
                .ok_or_else(|| Error::Transport("request timed out".into()))?;
            let method = match request.method {
                Method::Get => reqwest::Method::GET,
                Method::Post => reqwest::Method::POST,
            };
            let mut builder = self
                .client
                .request(method, request.url.clone())
                .timeout(time_left)
                .header(reqwest::header::USER_AGENT, &self.user_agent);
            if let Some(language) = &self.accept_language {
                builder = builder.header(reqwest::header::ACCEPT_LANGUAGE, language);
            }
            for (name, value) in &request.headers {
                if request.sends_cookies() || !name.eq_ignore_ascii_case("Cookie") {
                    builder = builder.header(name.as_str(), value.as_str());
                }
            }
            if request.sends_cookies() && request.header("Cookie").is_none() {
                if let Some(cookies) = self.jar.cookies(&request.url) {
                    builder = builder.header(reqwest::header::COOKIE, cookies);
                }
            }
            if !request.body.is_empty() {
                builder = builder.body(request.body.clone());
            }
            let response = builder.send().await.map_err(network_error)?;
            if request.cookies != Cookies::Omit {
                self.jar.set_cookies(
                    &mut response
                        .headers()
                        .get_all(reqwest::header::SET_COOKIE)
                        .iter(),
                    &request.url,
                );
            }
            let status = response.status().as_u16();
            if !request.follow_redirects || !is_redirect(status) {
                break response;
            }
            let mut locations = response.headers().get_all(reqwest::header::LOCATION).iter();
            let location = locations
                .next()
                .and_then(|value| value.to_str().ok())
                .filter(|value| !value.trim().is_empty())
                .ok_or(Error::UnsafeDestination)?;
            if locations.next().is_some() {
                return Err(Error::UnsafeDestination);
            }
            if redirects >= self.max_redirects {
                return Err(Error::RedirectLimit);
            }
            request.redirect(status, location)?;
            redirects += 1;
        };
        let status = response.status().as_u16();
        let final_url = response.url().clone();
        let headers = response
            .headers()
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str().to_owned(),
                    String::from_utf8_lossy(value.as_bytes()).into_owned(),
                )
            })
            .collect();
        let limit = request.response_limit;
        if response
            .content_length()
            .is_some_and(|len| len > limit as u64)
        {
            return Err(Error::ResponseTooLarge { limit });
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network_error)? {
            append_chunk(&mut body, &chunk, limit)?;
        }
        Ok(Response {
            status,
            headers,
            body,
            final_url,
        })
    }

    fn cookie_header(&self, url: &Url) -> Option<String> {
        self.jar.header_for(url)
    }

    fn set_cookie(&self, url: &Url, name: &str, value: &str) {
        self.jar.set(url, name, value);
    }

    fn clear_cookies(&self) {
        self.jar.clear();
    }
}

fn append_chunk(body: &mut Vec<u8>, chunk: &[u8], limit: usize) -> Result<()> {
    if chunk.len() > limit.saturating_sub(body.len()) {
        return Err(Error::ResponseTooLarge { limit });
    }
    body.extend_from_slice(chunk);
    Ok(())
}

fn network_error(error: reqwest::Error) -> Error {
    let reason = if error.is_timeout() {
        "request timed out"
    } else if error.is_connect() {
        "connection failed"
    } else if error.is_body() || error.is_decode() {
        "response body could not be read"
    } else {
        "request failed"
    };
    Error::Transport(reason.into())
}

/// One canned answer of a [`MockTransport`].
#[derive(Clone)]
pub struct MockReply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// URL the reply pretends to come from once the redirect chain is over.
    pub final_url: Option<Url>,
}

impl MockReply {
    /// Empty reply with that status.
    pub fn status(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
            final_url: None,
        }
    }

    /// `200` with `Content-Type: application/json` and the serialised value.
    pub fn json(value: &serde_json::Value) -> Self {
        Self::status(200)
            .with_header("Content-Type", "application/json")
            .with_body(serde_json::to_vec(value).expect("serialising a Value cannot fail"))
    }

    /// `200` with `Content-Type: text/html` and that body.
    pub fn text(body: impl Into<String>) -> Self {
        Self::status(200)
            .with_header("Content-Type", "text/html; charset=utf-8")
            .with_body(body.into().into_bytes())
    }

    /// Adds a header and returns the reply.
    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// Value of the first header with that name, if any.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Replaces the body and returns the reply.
    pub fn with_body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self
    }

    /// Makes the reply a redirect to `location` with that status (302, 303,
    /// 307 or 308).
    pub fn redirect(mut self, status: u16, location: &str) -> Self {
        self.headers
            .push(("Location".to_owned(), location.to_owned()));
        self.status = status;
        self
    }

    /// Sets the URL the reply pretends to come from.
    pub fn at(mut self, url: Url) -> Self {
        self.final_url = Some(url);
        self
    }
}

type Matcher = Box<dyn Fn(&Request) -> bool + Send + Sync>;
type Responder = Box<dyn Fn(&Request) -> MockReply + Send + Sync>;

#[derive(Default)]
struct MockState {
    queue: VecDeque<MockReply>,
    routes: Vec<(Matcher, Responder)>,
    cookies: CookieJar,
    requests: Vec<Request>,
}

/// Transport for tests. Requests are answered by the first route whose matcher
/// accepts them; without a route, the next reply of the queue is used, and
/// without either the answer is an empty `404`.
///
/// Redirects are followed for requests that ask for it, up to 10 hops. A hop
/// is answered by routes only, so that a queued reply always belongs to the
/// request the caller made. `Set-Cookie` headers are honoured and cookies are
/// sent back, so cookie hand-overs between an ENT flow and a session can be
/// replayed.
pub struct MockTransport {
    state: Mutex<MockState>,
}

impl Default for MockTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for MockTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MockTransport")
            .field("requests", &self.request_count())
            .finish()
    }
}

impl MockTransport {
    /// Empty transport.
    pub fn new() -> Self {
        Self {
            state: Mutex::new(MockState::default()),
        }
    }

    /// Queues a reply for the next unanswered request.
    pub fn push(&self, reply: MockReply) -> &Self {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .queue
            .push_back(reply);
        self
    }

    /// Queues a JSON reply.
    pub fn push_json(&self, value: &serde_json::Value) -> &Self {
        self.push(MockReply::json(value))
    }

    /// Answers every request accepted by `matcher` with the reply `responder`
    /// builds. Routes are consulted in registration order.
    pub fn route(
        &self,
        matcher: impl Fn(&Request) -> bool + Send + Sync + 'static,
        responder: impl Fn(&Request) -> MockReply + Send + Sync + 'static,
    ) -> &Self {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .routes
            .push((Box::new(matcher), Box::new(responder)));
        self
    }

    /// Answers every request whose URL contains `fragment` with a fixed reply.
    pub fn route_url(&self, fragment: &str, reply: MockReply) -> &Self {
        let fragment = fragment.to_owned();
        self.route(
            move |request| request.url.as_str().contains(&fragment),
            move |_| reply.clone(),
        )
    }

    /// Answers every request whose URL contains `fragment` with a fixed JSON
    /// value.
    pub fn route_json(&self, fragment: &str, value: serde_json::Value) -> &Self {
        let fragment = fragment.to_owned();
        self.route(
            move |request| request.url.as_str().contains(&fragment),
            move |_| MockReply::json(&value),
        )
    }

    /// Copies of every request made so far, each with the `Cookie` header the
    /// transport added.
    pub fn requests(&self) -> Vec<Request> {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .requests
            .clone()
    }

    /// Number of requests made so far, redirect hops included.
    pub fn request_count(&self) -> usize {
        self.requests().len()
    }

    fn answer(&self, request: &Request, top_level: bool) -> MockReply {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        for (matcher, responder) in &state.routes {
            if matcher(request) {
                return responder(request);
            }
        }
        if top_level {
            if let Some(reply) = state.queue.pop_front() {
                return reply;
            }
        }
        MockReply::status(404).with_body("no mock answer")
    }

    fn record(&self, request: Request) {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .requests
            .push(request);
    }

    fn store_cookies(&self, url: &Url, reply: &MockReply) {
        for value in reply.headers_named("Set-Cookie") {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .cookies
                .store(url, value);
        }
    }

    fn cookie_header(&self, url: &Url) -> Option<String> {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cookies
            .header_for(url)
    }
}

impl MockReply {
    fn headers_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.headers
            .iter()
            .filter(move |(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

#[async_trait]
impl Transport for MockTransport {
    async fn request(&self, request: Request) -> Result<Response> {
        const MAX_HOPS: usize = 10;
        validate_http_url(&request.url, request.allow_http)?;
        let mut current = request;
        let mut redirects = 0;
        let reply = loop {
            let mut sent = current.clone();
            if !sent.sends_cookies() {
                sent.headers
                    .retain(|(name, _)| !name.eq_ignore_ascii_case("Cookie"));
            } else if sent.header("Cookie").is_none() {
                let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(cookies) = state.cookies.header_at(&sent.url, now_seconds(), true) {
                    sent.headers.push(("Cookie".to_owned(), cookies));
                }
            }
            self.record(sent.clone());
            let reply = self.answer(&sent, redirects == 0);
            if sent.cookies != Cookies::Omit {
                self.store_cookies(&sent.url, &reply);
            }
            if !current.follow_redirects || !is_redirect(reply.status) {
                break reply;
            }
            let mut locations = reply.headers_named("Location");
            let location = locations
                .next()
                .filter(|value| !value.trim().is_empty())
                .ok_or(Error::UnsafeDestination)?;
            if locations.next().is_some() {
                return Err(Error::UnsafeDestination);
            }
            if redirects >= MAX_HOPS {
                return Err(Error::RedirectLimit);
            }
            current.redirect(reply.status, location)?;
            redirects += 1;
        };
        if reply.body.len() > current.response_limit {
            return Err(Error::ResponseTooLarge {
                limit: current.response_limit,
            });
        }
        let final_url = reply
            .final_url
            .clone()
            .unwrap_or_else(|| current.url.clone());
        Ok(Response {
            status: reply.status,
            headers: reply.headers,
            body: reply.body,
            final_url,
        })
    }

    fn cookie_header(&self, url: &Url) -> Option<String> {
        MockTransport::cookie_header(self, url)
    }

    fn set_cookie(&self, url: &Url, name: &str, value: &str) {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cookies
            .set(url, name, value);
    }

    fn clear_cookies(&self) {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cookies
            .clear();
    }
}

redacted_debug!(
    Request,
    Response,
    StoredCookie,
    CookieJar,
    MockReply,
    ReqwestTransportBuilder
);

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[tokio::test]
    async fn reqwest_counts_http_gzip_output_before_buffering_it() {
        use flate2::write::GzEncoder;
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;

        let mut compressor = GzEncoder::new(Vec::new(), flate2::Compression::default());
        compressor.write_all(&[b'x'; 2048]).unwrap();
        let compressed = compressor.finish().unwrap();
        let limit = 1024;
        assert!(compressed.len() < limit);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = url(&format!("http://{}/", listener.local_addr().unwrap()));
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            loop {
                let mut line = Vec::new();
                if reader.read_until(b'\n', &mut line).unwrap() == 0 || line == b"\r\n" {
                    break;
                }
            }
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", compressed.len()).unwrap();
            stream.write_all(&compressed).unwrap();
        });
        let transport = ReqwestTransportBuilder::new()
            .timeout(Some(Duration::from_secs(3)))
            .build()
            .unwrap();
        let mut request = Request::get(address).for_instance(true);
        request.response_limit = limit;
        assert_eq!(
            transport.request(request).await.unwrap_err(),
            Error::ResponseTooLarge { limit }
        );
        server.join().unwrap();
    }

    #[test]
    fn response_budget_counts_decoded_chunks_before_copying_them() {
        let mut body = Vec::new();
        append_chunk(&mut body, b"abc", 5).unwrap();
        append_chunk(&mut body, b"de", 5).unwrap();
        assert_eq!(
            append_chunk(&mut body, b"f", 5),
            Err(Error::ResponseTooLarge { limit: 5 })
        );
        assert_eq!(body, b"abcde");
        let download = Request::get(url("https://school.example/file")).for_file();
        assert!(download.response_limit > RESPONSE_LIMIT);
    }

    #[test]
    fn redirect_checks_destination_before_reusing_a_request() {
        let start = url("https://school.example/pronote/");
        for status in [307, 308] {
            for target in ["https://other.example/", "http://school.example/"] {
                let mut request = Request::post(start.clone(), b"payload");
                assert_eq!(
                    request.redirect(status, target),
                    Err(Error::UnsafeDestination)
                );
                assert_eq!(request.url, start);
            }
        }
        let mut request = Request::post(start, b"payload")
            .with_header("Authorization", "private")
            .with_header("Cookie", "private=1");
        request.redirect(303, "https://other.example/").unwrap();
        assert_eq!(request.method, Method::Get);
        assert!(request.body.is_empty());
        assert!(request.headers.is_empty());
    }

    #[tokio::test]
    async fn http_requires_explicit_instance_opt_in() {
        let transport = MockTransport::new();
        let http = url("http://school.example/pronote/");
        assert!(matches!(
            transport
                .request(Request::post(http.clone(), b"payload"))
                .await,
            Err(Error::UnsafeDestination)
        ));
        assert_eq!(transport.request_count(), 0);
        transport.push(MockReply::status(200));
        transport
            .request(Request::post(http, b"payload").for_instance(true))
            .await
            .unwrap();
        assert_eq!(transport.request_count(), 1);
    }

    #[test]
    fn jar_limits_cookies_to_the_origin_and_path() {
        use reqwest::cookie::CookieStore;
        let jar = CookieJar::new();
        let login = url("https://cas.example.fr/login");
        jar.store(&login, "TGC=abc; Path=/; Secure; HttpOnly");
        jar.store(&login, "broad=1; Domain=example.fr; Path=/");
        jar.store(&login, "suffix=1; Domain=fr; Path=/");
        jar.store(&login, "local=1; Path=/login");
        assert_eq!(jar.len(), 2);
        assert_eq!(jar.header_for(&login).as_deref(), Some("local=1"));
        assert_eq!(
            jar.cookies(&login).unwrap().to_str().unwrap(),
            "local=1; TGC=abc"
        );
        for other in [
            "http://cas.example.fr/login",
            "https://cas.example.fr:444/login",
            "https://sibling.example.fr/login",
            "https://deep.cas.example.fr/login",
            "https://cas.example.fr/logins",
        ] {
            assert_eq!(jar.header_for(&url(other)), None);
        }
        jar.store(&url("http://cas.example.fr/login"), "a=1; Secure");
        jar.store(&login, "__Host-a=1; Secure");
        jar.store(&login, "__Secure-a=1; Path=/");
        assert_eq!(jar.len(), 2);
        jar.store(&login, "TGC=deleted; Max-Age=0; Path=/");
        assert_eq!(jar.cookies(&login).unwrap().to_str().unwrap(), "local=1");
    }

    #[test]
    fn jar_honours_expiry_and_limits_storage() {
        let jar = CookieJar::new();
        let u = url("https://example.fr/");
        jar.store_at(&u, "a=1; Max-Age=10", 100);
        assert!(jar.header_at(&u, 105, true).is_some());
        assert!(jar.header_at(&u, 110, true).is_none());
        jar.store_at(&u, "stale=1; Expires=Thu, 01 Jan 1970 00:01:00 GMT", 100);
        assert!(jar.is_empty());
        jar.store_at(
            &u,
            "b=2; Max-Age=10; Expires=Thu, 01 Jan 1970 00:01:00 GMT",
            100,
        );
        assert_eq!(jar.header_at(&u, 109, true).as_deref(), Some("b=2"));
        assert!(jar.header_at(&u, 110, true).is_none());
        jar.store(&u, &format!("oversized={}", "x".repeat(MAX_COOKIE_BYTES)));
        for i in 0..MAX_COOKIES + 2 {
            jar.store(&u, &format!("cookie{i}=value"));
        }
        assert_eq!(jar.len(), MAX_COOKIES);
        let header = jar.header_for(&u).unwrap();
        assert!(!header.contains("oversized"));
        assert!(!header.contains(&format!("cookie{MAX_COOKIES}=")));
    }

    #[tokio::test]
    async fn mock_answers_from_the_queue_in_order() {
        let mock = MockTransport::new();
        mock.push_json(&json!({"a": 1}))
            .push(MockReply::status(500).with_body("boom"));
        let first = mock
            .request(Request::get(url("https://x.test/one")))
            .await
            .unwrap();
        assert_eq!(first.json().unwrap(), json!({"a": 1}));
        assert_eq!(first.final_url, url("https://x.test/one"));
        let second = mock
            .request(Request::get(url("https://x.test/two")))
            .await
            .unwrap();
        assert_eq!(
            (second.status, second.body.clone()),
            (500, b"boom".to_vec())
        );
        let third = mock
            .request(Request::get(url("https://x.test/three")))
            .await
            .unwrap();
        assert_eq!(third.status, 404);
        assert_eq!(mock.requests().len(), 3);
    }

    #[tokio::test]
    async fn mock_routes_match_urls_and_bodies() {
        let mock = MockTransport::new();
        mock.route(
            |request| request.method == Method::Get && request.url.as_str().contains("/cas/login"),
            |_| MockReply::text("login page"),
        )
        .route(
            |request| {
                request.method == Method::Post
                    && String::from_utf8_lossy(&request.body).contains("username=alice")
            },
            |_| MockReply::text("welcome").at(url("https://ent.test/welcome")),
        );
        let page = mock
            .request(Request::get(url("https://ent.test/cas/login?service=1")))
            .await
            .unwrap();
        assert_eq!(page.text().unwrap(), "login page");
        let post = mock
            .request(Request::post(
                url("https://ent.test/cas/login"),
                "username=alice&password=x",
            ))
            .await
            .unwrap();
        assert_eq!(post.final_url, url("https://ent.test/welcome"));
        assert_eq!(
            mock.request(Request::post(
                url("https://ent.test/cas/login"),
                "username=bob"
            ))
            .await
            .unwrap()
            .status,
            404
        );
    }

    #[tokio::test]
    async fn mock_follows_redirects_only_when_asked() {
        let mock = MockTransport::new();
        mock.route_url(
            "/start",
            MockReply::status(302).redirect(302, "https://ent.test/login"),
        )
        .route_url("/login", MockReply::status(303).redirect(303, "/final"))
        .route_url(
            "/final",
            MockReply::text("done").at(url("https://ent.test/final")),
        );
        let observed = mock
            .request(Request::get(url("https://x.test/start")).following_redirects(false))
            .await
            .unwrap();
        assert_eq!(observed.status, 302);
        assert_eq!(observed.header("Location"), Some("https://ent.test/login"));
        assert_eq!(observed.final_url, url("https://x.test/start"));
        assert_eq!(mock.request_count(), 1);
        let followed = mock
            .request(Request::post(url("https://x.test/start"), b"payload"))
            .await
            .unwrap();
        assert_eq!(followed.status, 200);
        assert_eq!(followed.text().unwrap(), "done");
        assert_eq!(followed.final_url, url("https://ent.test/final"));
        let requests = mock.requests();
        // The observed request, then the followed one and its two hops.
        assert_eq!(requests.len(), 4);
        assert_eq!(requests[0].url, url("https://x.test/start"));
        assert_eq!(requests[1].url, url("https://x.test/start"));
        assert_eq!(requests[1].method, Method::Post);
        assert_eq!(requests[1].body, b"payload");
        // A 302 to a POST becomes a GET on the next hop.
        assert_eq!(requests[2].method, Method::Get);
        assert!(requests[2].body.is_empty());
        assert_eq!(requests[2].url, url("https://ent.test/login"));
        assert_eq!(requests[3].url, url("https://ent.test/final"));
    }

    #[tokio::test]
    async fn mock_carries_cookies_across_requests() {
        let mock = MockTransport::new();
        mock.route_url(
            "/cas/login",
            MockReply::status(302)
                .redirect(302, "https://inst.test/pronote/mobile.eleve.html")
                .with_header("Set-Cookie", "CASTGC=ticket; Path=/; Secure"),
        )
        .route_url(
            "/pronote/",
            MockReply::text("<body onload='Start ({h:12,a:6})'>")
                .with_header("Set-Cookie", "session=abc; Path=/pronote"),
        );
        mock.request(Request::get(url("https://cas.example.net/cas/login")))
            .await
            .unwrap();
        assert_eq!(
            mock.cookie_header(&url("https://cas.example.net/anything"))
                .as_deref(),
            Some("CASTGC=ticket")
        );
        mock.request(Request::get(url(
            "https://inst.test/pronote/mobile.eleve.html",
        )))
        .await
        .unwrap();
        let requests = mock.requests();
        assert_eq!(requests[0].header("Cookie"), None);
        // The CAS cookie is not sent to the instance (other host); the cookie
        // set by the instance is sent on the next request to it.
        assert_eq!(requests[1].header("Cookie"), None);
        assert_eq!(requests[2].header("Cookie"), Some("session=abc"));
        mock.set_cookie(&url("https://inst.test/pronote/x"), "ielang", "1033");
        assert_eq!(
            mock.cookie_header(&url("https://inst.test/pronote/y"))
                .as_deref(),
            Some("session=abc; ielang=1033")
        );
        mock.clear_cookies();
        assert!(mock
            .cookie_header(&url("https://inst.test/pronote/y"))
            .is_none());
    }

    #[tokio::test]
    async fn reqwest_transport_builds_and_sends_its_user_agent() {
        // Only the construction and the cookie jar are exercised here; the
        // network is left to the opt-in integration tests.
        let transport = ReqwestTransportBuilder::new()
            .user_agent("Rustnote/0.1 test")
            .accept_language("en-US,en;q=0.9")
            .build()
            .unwrap();
        assert_eq!(transport.user_agent(), "Rustnote/0.1 test");
        let u = url("https://demo.index-education.net/pronote/mobile.eleve.html");
        transport.set_cookie(&u, "ielang", "1033");
        assert_eq!(transport.cookie_header(&u).as_deref(), Some("ielang=1033"));
        transport.clear_cookies();
        assert!(transport.jar().is_empty());
        let failed = ReqwestTransport::new("ua")
            .unwrap()
            .request(Request::get(url("https://127.0.0.1:9/nothing")))
            .await
            .expect_err("nothing listens on port 9");
        assert!(matches!(failed, Error::Transport(_)));
    }

    #[test]
    fn response_helpers() {
        let response = Response {
            status: 200,
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("Set-Cookie".into(), "a=1".into()),
                ("set-cookie".into(), "b=2".into()),
            ],
            body: b" {\"ok\": true} ".to_vec(),
            final_url: url("https://x.test/"),
        };
        assert_eq!(response.header("content-type"), Some("application/json"));
        assert_eq!(
            response.headers_named("Set-Cookie").collect::<Vec<_>>(),
            ["a=1", "b=2"]
        );
        assert_eq!(response.json().unwrap(), json!({"ok": true}));
        let bad = Response {
            body: b"<html>".to_vec(),
            ..response.clone()
        };
        assert!(matches!(bad.json(), Err(Error::Protocol(_))));
        let non_utf8 = Response {
            body: vec![0xff],
            ..response.clone()
        };
        assert!(non_utf8.text().is_err());
    }
}
