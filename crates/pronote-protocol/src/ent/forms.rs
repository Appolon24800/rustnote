//! HTML forms of ENT login pages.
//!
//! ENT logins are chains of redirects and auto-posted forms. Each step looks
//! for one form on the page (by class, id or input name), fills it and posts
//! it. [`forms`] reads every form of a page the way a browser would submit
//! it: the action resolved against the page URL, and the inputs that carry a
//! name and a value.

use scraper::{Html, Selector};
use url::Url;

use crate::transport::Method;

/// One `<form>` of a page, with its named inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlForm {
    /// Absolute URL the form submits to.
    pub action: Url,
    pub method: Method,
    pub id: Option<String>,
    pub classes: Vec<String>,
    /// Name and value of every input that has a name and a `value` attribute.
    pub inputs: Vec<(String, String)>,
    /// Names of every input, valued or not: the credential fields among them.
    all_names: Vec<String>,
}

impl HtmlForm {
    /// True when the form's `class` attribute lists `class`.
    pub fn has_class(&self, class: &str) -> bool {
        self.classes.iter().any(|c| c == class)
    }

    /// True when the form has an input with that name, value or not.
    pub fn has_input(&self, name: &str) -> bool {
        self.input_names().iter().any(|n| n == name)
    }

    /// Names of every input of the form, with or without a value.
    pub fn input_names(&self) -> &[String] {
        &self.all_names
    }

    /// Value of the input `name`, when it has one.
    pub fn input(&self, name: &str) -> Option<&str> {
        self.inputs
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// Body of a submission of the form: every valued input, with `extra`
    /// replacing or adding fields.
    pub fn body(&self, extra: &[(&str, &str)]) -> Vec<u8> {
        let mut pairs: Vec<(String, String)> = self.inputs.clone();
        for (name, value) in extra {
            match pairs.iter_mut().find(|(n, _)| n == name) {
                Some(pair) => pair.1 = (*value).to_owned(),
                None => pairs.push(((*name).to_owned(), (*value).to_owned())),
            }
        }
        form_body(&pairs)
    }
}

/// Encodes fields as an `application/x-www-form-urlencoded` body.
pub fn form_body(pairs: &[(String, String)]) -> Vec<u8> {
    fn encode(text: &str) -> String {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let mut out = String::with_capacity(text.len());
        for byte in text.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                    out.push(byte as char)
                }
                b' ' => out.push('+'),
                other => {
                    out.push('%');
                    out.push(HEX[(other >> 4) as usize] as char);
                    out.push(HEX[(other & 0xf) as usize] as char);
                }
            }
        }
        out
    }
    pairs
        .iter()
        .map(|(name, value)| format!("{}={}", encode(name), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
        .into_bytes()
}

/// Reads every form of the page at `page_url`.
pub fn forms(page_url: &Url, html: &str) -> Vec<HtmlForm> {
    let document = Html::parse_document(html);
    let form_selector = Selector::parse("form").expect("valid selector");
    let input_selector = Selector::parse("input[name]").expect("valid selector");
    document
        .select(&form_selector)
        .map(|form| {
            let element = form.value();
            let action = element
                .attr("action")
                .map(str::trim)
                .filter(|action| !action.is_empty())
                .and_then(|action| page_url.join(action).ok())
                .unwrap_or_else(|| page_url.clone());
            let method = match element.attr("method").map(str::trim) {
                Some(method) if method.eq_ignore_ascii_case("post") => Method::Post,
                _ => Method::Get,
            };
            let mut inputs = Vec::new();
            let mut all_names = Vec::new();
            for input in form.select(&input_selector) {
                let Some(name) = input.value().attr("name") else {
                    continue;
                };
                all_names.push(name.to_owned());
                if let Some(value) = input.value().attr("value") {
                    inputs.push((name.to_owned(), value.to_owned()));
                }
            }
            HtmlForm {
                action,
                method,
                id: element.attr("id").map(str::to_owned),
                classes: element
                    .attr("class")
                    .map(|classes| classes.split_whitespace().map(str::to_owned).collect())
                    .unwrap_or_default(),
                inputs,
                all_names,
            }
        })
        .collect()
}

/// First form whose `class` lists `class`, with an input named `input` when
/// given.
pub fn by_class<'a>(
    forms: &'a [HtmlForm],
    class: &str,
    input: Option<&str>,
) -> Option<&'a HtmlForm> {
    forms
        .iter()
        .find(|form| form.has_class(class) && input.map_or(true, |input| form.has_input(input)))
}

/// First form with that `id`.
pub fn by_id<'a>(forms: &'a [HtmlForm], id: &str) -> Option<&'a HtmlForm> {
    forms.iter().find(|form| form.id.as_deref() == Some(id))
}

/// First form that has an input named `name`.
pub fn by_input<'a>(forms: &'a [HtmlForm], name: &str) -> Option<&'a HtmlForm> {
    forms.iter().find(|form| form.has_input(name))
}

/// First form that has every input named in `names`.
pub fn by_inputs<'a>(forms: &'a [HtmlForm], names: &[&str]) -> Option<&'a HtmlForm> {
    forms
        .iter()
        .find(|form| names.iter().all(|name| form.has_input(name)))
}

/// First form matching an attribute pair such as `id="fm1"`.
pub fn by_attribute<'a>(forms: &'a [HtmlForm], name: &str, value: &str) -> Option<&'a HtmlForm> {
    match name {
        "id" => by_id(forms, value),
        "class" => by_class(forms, value, None),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    const PAGE: &str = r#"<html><body>
<form class="cas__login-form" method="post" action="/cas/login?service=x">
  <input type="hidden" name="execution" value="e1s1">
  <input type="hidden" name="_eventId" value="submit">
  <input type="text" name="username" id="username">
  <input type="password" name="password" id="password">
  <input type="checkbox" name="rememberMe" id="rememberMe">
  <input type="submit" name="submitBtn" value="SE CONNECTER">
</form>
<form id="auto" method="post" action="https://idp.example.fr/idp/profile/SAML2/POST/SSO">
  <input type="hidden" name="SAMLResponse" value="PHNhbWw+"/>
  <input type="hidden" name="RelayState" value="RS 1"/>
</form>
<form method="get" action="/search"><input name="q"></form>
</body></html>"#;

    #[test]
    fn reads_forms_like_a_browser_would_submit_them() {
        let forms = forms(&url("https://cas.example.fr/cas/login?service=svc"), PAGE);
        assert_eq!(forms.len(), 3);
        let login = by_class(&forms, "cas__login-form", Some("username")).unwrap();
        assert_eq!(login.method, Method::Post);
        assert_eq!(
            login.action.as_str(),
            "https://cas.example.fr/cas/login?service=x"
        );
        // Inputs without a value attribute (the credentials) are left out of
        // the body but are known to the form.
        assert_eq!(
            login.inputs,
            [
                ("execution".to_owned(), "e1s1".to_owned()),
                ("_eventId".to_owned(), "submit".to_owned()),
                ("submitBtn".to_owned(), "SE CONNECTER".to_owned())
            ]
        );
        assert!(login.has_input("password"));
        assert!(login.has_input("rememberMe"));
        assert_eq!(login.input("execution"), Some("e1s1"));
        assert_eq!(login.input("password"), None);
        assert_eq!(
            String::from_utf8(login.body(&[("username", "élève+1"), ("password", "a b&c")])).unwrap(),
            "execution=e1s1&_eventId=submit&submitBtn=SE+CONNECTER&username=%C3%A9l%C3%A8ve%2B1&password=a+b%26c"
        );
        let auto = by_id(&forms, "auto").unwrap();
        assert_eq!(auto.action.host_str(), Some("idp.example.fr"));
        assert_eq!(auto.inputs.len(), 2);
        assert_eq!(auto.input("RelayState"), Some("RS 1"));
        assert_eq!(
            by_input(&forms, "SAMLResponse").unwrap().id.as_deref(),
            Some("auto")
        );
        assert!(by_inputs(&forms, &["username", "password"]).is_some());
        assert!(by_inputs(&forms, &["username", "SAMLResponse"]).is_none());
        assert_eq!(
            by_attribute(&forms, "id", "auto").unwrap().method,
            Method::Post
        );
        assert_eq!(
            by_attribute(&forms, "class", "cas__login-form").unwrap().id,
            None
        );
        assert_eq!(forms[2].method, Method::Get);
        assert!(by_class(&forms, "missing", None).is_none());
    }

    #[test]
    fn forms_without_action_post_to_their_own_url() {
        let found = forms(
            &url("https://ent.example.fr/login?service=a"),
            r#"<form method="post"><input name="email"><input name="password"></form>"#,
        );
        assert_eq!(
            found[0].action.as_str(),
            "https://ent.example.fr/login?service=a"
        );
        assert!(forms(&url("https://x.test/"), "<p>no form</p>").is_empty());
        assert_eq!(
            form_body(&[("a".into(), "1".into()), ("b".into(), "/é".into())]),
            b"a=1&b=%2F%C3%A9"
        );
    }
}
