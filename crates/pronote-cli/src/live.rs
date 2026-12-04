use std::{
    sync::{Arc, RwLock},
    time::Duration,
};

use anyhow::{bail, Result};
use async_trait::async_trait;
use pronote_core::{
    accounts::{Account, Credential},
    api::SessionApi,
};
use pronote_protocol::{transport, Error, Method, Response, Session, SessionConfig, Transport};
use reqwest::{
    cookie::{CookieStore, Jar},
    header::HeaderValue,
    redirect::Policy,
    Client,
};
use url::Url;

const USER_AGENT: &str = concat!("Rustnote/", env!("CARGO_PKG_VERSION"));

pub async fn connect(account: &Account, credential: &Credential) -> Result<(SessionApi, String)> {
    let transport: Arc<dyn Transport> = Arc::new(Http::new()?);
    let mut session = Session::open(SessionConfig {
        url: account.mobile_url()?,
        space: account.space,
        mobile: true,
        user_agent: USER_AGENT.into(),
        accept_language: "fr-FR,fr;q=0.9".into(),
        transport: transport.clone(),
    })
    .await?;
    let auth = session
        .login(&account.protocol_credentials(credential))
        .await?;
    if auth.needs_pin {
        bail!("this account requires PIN verification");
    }
    Ok((
        SessionApi::new(session, account.space).with_transport(transport),
        auth.label,
    ))
}

#[derive(Default)]
struct Cookies(RwLock<Jar>);

impl CookieStore for Cookies {
    fn set_cookies(&self, headers: &mut dyn Iterator<Item = &HeaderValue>, url: &Url) {
        if let Ok(jar) = self.0.read() {
            jar.set_cookies(headers, url);
        }
    }

    fn cookies(&self, url: &Url) -> Option<HeaderValue> {
        self.0.read().ok()?.cookies(url)
    }
}

struct Http {
    following: Client,
    direct: Client,
    cookies: Arc<Cookies>,
}

impl Http {
    fn new() -> Result<Self> {
        let cookies = Arc::new(Cookies::default());
        let client = |policy| {
            Client::builder()
                .user_agent(USER_AGENT)
                .timeout(Duration::from_secs(30))
                .redirect(policy)
                .cookie_provider(cookies.clone())
                .build()
        };
        Ok(Self {
            following: client(Policy::limited(10))?,
            direct: client(Policy::none())?,
            cookies,
        })
    }
}

#[async_trait]
impl Transport for Http {
    async fn request(&self, request: transport::Request) -> pronote_protocol::Result<Response> {
        let client = if request.follow_redirects {
            &self.following
        } else {
            &self.direct
        };
        let mut builder = match request.method {
            Method::Get => client.get(request.url),
            Method::Post => client.post(request.url).body(request.body),
        };
        for (name, value) in request.headers {
            builder = builder.header(name, value);
        }
        let response = builder.send().await.map_err(network_error)?;
        let status = response.status().as_u16();
        let final_url = response.url().clone();
        let headers = response
            .headers()
            .iter()
            .filter_map(|(name, value)| {
                Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
            })
            .collect();
        let body = response.bytes().await.map_err(network_error)?.to_vec();
        Ok(Response {
            status,
            headers,
            body,
            final_url,
        })
    }

    fn cookie_header(&self, url: &Url) -> Option<String> {
        self.cookies.cookies(url)?.to_str().ok().map(str::to_owned)
    }

    fn set_cookie(&self, url: &Url, name: &str, value: &str) {
        if let Ok(jar) = self.cookies.0.read() {
            jar.add_cookie_str(&format!("{name}={value}"), url);
        }
    }

    fn clear_cookies(&self) {
        if let Ok(mut jar) = self.cookies.0.write() {
            *jar = Jar::default();
        }
    }
}

fn network_error(error: reqwest::Error) -> Error {
    Error::Transport(error.without_url().to_string())
}
