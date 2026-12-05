//! Headless form submission for a configured identity provider.

use url::Url;

use crate::error::{Error, Result};
use crate::transport::{validate_http_url, Method, Request, Response, Transport};

use super::forms;

const FORM_CONTENT_TYPE: &str = "application/x-www-form-urlencoded";
const MAX_HOPS: usize = 10;

/// Credential form at an explicitly chosen provider.
pub(super) enum Form<'a> {
    Cas,
    Local { user: &'a str, password: &'a str },
    Keycloak,
}

impl Form<'_> {
    fn fields(&self) -> (&str, &str) {
        match self {
            Self::Cas | Self::Keycloak => ("username", "password"),
            Self::Local { user, password } => (user, password),
        }
    }

    fn matches(&self, form: &forms::HtmlForm) -> bool {
        let (user, password) = self.fields();
        form.has_input(user)
            && form.has_input(password)
            && (!matches!(self, Self::Keycloak) || form.id.as_deref() == Some("kc-form-login"))
    }
}

/// Resolves one redirect after checking its status and that it names one target.
pub(super) fn location(response: &Response) -> Result<Option<Url>> {
    if !matches!(response.status, 301 | 302 | 303 | 307 | 308) {
        return Ok(None);
    }
    let mut locations = response.headers_named("Location");
    let value = locations
        .next()
        .filter(|value| !value.trim().is_empty())
        .ok_or(Error::UnsafeDestination)?;
    if locations.next().is_some() {
        return Err(Error::UnsafeDestination);
    }
    let target = response
        .final_url
        .join(value)
        .map_err(|_| Error::UnsafeDestination)?;
    validate_http_url(&target, false)?;
    Ok(Some(target))
}

pub(super) fn is_callback(url: &Url, expected: &Url) -> bool {
    url.origin() == expected.origin() && url.path() == expected.path()
}

async fn navigate(
    transport: &dyn Transport,
    mut request: Request,
    provider: &Url,
    callback: Option<&Url>,
) -> Result<Response> {
    for hop in 0..=MAX_HOPS {
        validate_http_url(&request.url, false)?;
        let url = request.url.clone();
        let method = request.method;
        let response = transport
            .request(request.following_redirects(false))
            .await?;
        if response.final_url != url {
            return Err(Error::UnsafeDestination);
        }
        let Some(next) = location(&response)? else {
            if response.status != 200 {
                return Err(Error::Http {
                    status: response.status,
                    body: String::new(),
                });
            }
            return Ok(response);
        };
        if hop == MAX_HOPS {
            return Err(Error::RedirectLimit);
        }
        let callback_allowed = callback.is_some_and(|expected| is_callback(&next, expected));
        if (next.origin() != provider.origin() && !callback_allowed)
            || (method == Method::Post && matches!(response.status, 307 | 308))
            || (url.origin() != provider.origin() && !callback_allowed)
        {
            return Err(Error::UnsafeDestination);
        }
        request = Request::get(next);
    }
    Err(Error::RedirectLimit)
}

pub(super) async fn local_login(
    transport: &dyn Transport,
    provider: &Url,
    start: &Url,
    callback: &Url,
    adapter: Form<'_>,
    identifiant: &str,
    password: &str,
) -> Result<bool> {
    if validate_http_url(provider, false).is_err()
        || validate_http_url(start, false).is_err()
        || !is_callback(start, provider)
        || !super::catalogue::matches_query(provider, start)
    {
        return Ok(false);
    }
    let page = match navigate(transport, Request::get(start.clone()), provider, None).await {
        Err(Error::UnsafeDestination) => return Ok(false),
        result => result?,
    };
    if !is_callback(&page.final_url, provider) {
        return Ok(false);
    }
    let forms = forms::forms(&page.final_url, &page.text()?);
    let mut candidates = forms.iter().filter(|form| adapter.matches(form));
    let Some(form) = candidates.next() else {
        return Ok(false);
    };
    let (user_field, password_field) = adapter.fields();
    if candidates.next().is_some()
        || !form.can_autofill(user_field, password_field)
        || form.method != Method::Post
        || validate_http_url(&form.action, false).is_err()
        || form.action.origin() != provider.origin()
        || form.has_input("SAMLRequest")
        || form.has_input("SAMLResponse")
    {
        return Ok(false);
    }
    let body = form.body(&[(user_field, identifiant), (password_field, password)]);
    let request =
        Request::post(form.action.clone(), body).with_header("Content-Type", FORM_CONTENT_TYPE);
    let answer = match navigate(transport, request, provider, Some(callback)).await {
        Err(Error::UnsafeDestination) => return Ok(false),
        result => result?,
    };
    if is_callback(&answer.final_url, callback) {
        return super::delegated_page(&answer, callback);
    }
    if is_callback(&answer.final_url, provider)
        && forms::forms(&answer.final_url, &answer.text()?)
            .iter()
            .any(|form| adapter.matches(form))
    {
        return Err(Error::AuthFailed(
            "the identity provider returned its login form".into(),
        ));
    }
    Ok(false)
}
