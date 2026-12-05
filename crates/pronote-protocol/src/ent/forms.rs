//! HTML forms of ENT login pages.
//!
//! ENT logins are chains of redirects and auto-posted forms. Each step looks
//! for one form on the page (by class, id or input name), fills it and posts
//! it. [`forms`] extracts supported controls and resolves actions against the
//! document or base URL. Unsupported submissions stay in the browser.

use scraper::{ElementRef, Html, Selector};
use url::Url;

use crate::transport::Method;

/// One `<form>` of a page, with its named inputs.
#[derive(Clone, PartialEq, Eq)]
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
    password_names: Vec<String>,
    supported: bool,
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

    pub(super) fn can_autofill(&self, user: &str, password: &str) -> bool {
        self.supported
            && self.has_input(user)
            && self.password_names.iter().any(|name| name == password)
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
            let mut found = false;
            for (field, entry) in &mut pairs {
                if field == name {
                    *entry = (*value).to_owned();
                    found = true;
                }
            }
            if !found {
                pairs.push(((*name).to_owned(), (*value).to_owned()));
            }
        }
        for name in &self.all_names {
            if !pairs.iter().any(|(field, _)| field == name) {
                pairs.push((name.clone(), String::new()));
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
    let select = |text| Selector::parse(text).expect("valid selector");
    let form_selector = select("form");
    let input_selector = select("input, button, select, textarea");
    let associated_selector = select("[form]");
    let base = document.select(&select("base[href]")).next().map_or_else(
        || Some(page_url.clone()),
        |base| page_url.join(base.attr("href").unwrap_or_default()).ok(),
    );
    document
        .select(&form_selector)
        .map(|form| {
            let element = form.value();
            let action = match element
                .attr("action")
                .map(str::trim)
                .filter(|action| !action.is_empty())
            {
                Some(action) => base.as_ref().and_then(|base| base.join(action).ok()),
                None => Some(page_url.clone()),
            };
            let mut supported = action.is_some()
                && element.attr("enctype").is_none_or(|value| {
                    value
                        .trim()
                        .eq_ignore_ascii_case("application/x-www-form-urlencoded")
                });
            if let Some(id) = element.attr("id") {
                supported &= !document
                    .select(&associated_selector)
                    .any(|control| control.attr("form") == Some(id));
            }
            let method = match element.attr("method").map(str::trim) {
                Some(method) if method.eq_ignore_ascii_case("post") => Method::Post,
                _ => Method::Get,
            };
            let mut inputs = Vec::new();
            let mut all_names = Vec::new();
            let mut password_names = Vec::new();
            let mut submit_count = 0;
            for control in form.select(&input_selector) {
                let input = control.value();
                if input.attr("disabled").is_some()
                    || control
                        .ancestors()
                        .filter_map(ElementRef::wrap)
                        .any(|parent| {
                            parent.value().name() == "fieldset" && parent.attr("disabled").is_some()
                        })
                {
                    continue;
                }
                let name = input.attr("name").filter(|name| !name.is_empty());
                let default_type = if input.name() == "button" {
                    "submit"
                } else {
                    "text"
                };
                let kind = input
                    .attr("type")
                    .unwrap_or(default_type)
                    .to_ascii_lowercase();
                if input.attr("form").is_some()
                    || ["formaction", "formmethod", "formenctype", "formtarget"]
                        .iter()
                        .any(|attribute| input.attr(attribute).is_some())
                    || matches!(kind.as_str(), "file" | "image")
                    || matches!(input.name(), "select" | "textarea")
                {
                    supported = false;
                    continue;
                }
                if kind == "submit" {
                    submit_count += 1;
                }
                if matches!(kind.as_str(), "reset" | "button") {
                    continue;
                }
                let checked_control = matches!(kind.as_str(), "checkbox" | "radio");
                if checked_control && input.attr("checked").is_none() {
                    continue;
                }
                let Some(name) = name else { continue };
                if all_names.iter().any(|existing| existing == name) {
                    supported = false;
                }
                all_names.push(name.to_owned());
                if kind == "password" {
                    password_names.push(name.to_owned());
                }
                if let Some(value) = input.attr("value").or(checked_control.then_some("on")) {
                    inputs.push((name.to_owned(), value.to_owned()));
                }
            }
            HtmlForm {
                action: action.unwrap_or_else(|| page_url.clone()),
                method,
                id: element.attr("id").map(str::to_owned),
                classes: element
                    .attr("class")
                    .map(|classes| classes.split_whitespace().map(str::to_owned).collect())
                    .unwrap_or_default(),
                inputs,
                all_names,
                password_names,
                supported: supported && submit_count <= 1,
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
        .find(|form| form.has_class(class) && input.is_none_or(|input| form.has_input(input)))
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

redacted_debug!(HtmlForm);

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
        assert!(!login.has_input("rememberMe"));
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
        assert_eq!(by_id(&forms, "auto").unwrap().method, Method::Post);
        assert_eq!(by_class(&forms, "cas__login-form", None).unwrap().id, None);
        assert_eq!(forms[2].method, Method::Get);
        assert!(by_class(&forms, "missing", None).is_none());
    }

    #[test]
    fn only_successful_unambiguous_controls_are_sent() {
        let page = url("https://school.example/login");
        let body = r#"<base href="/account/">
          <form method="post" action="submit">
            <input name="user"><input name="password" type="password">
            <input name="ignore" value="x" disabled>
            <input name="ignore2" type="radio" value="x">
            <input name="checked" type="checkbox" checked>
            <fieldset disabled><input name="ignore3" value="x"></fieldset>
          </form>
          <form method="post" action="http://["><input name="user"><input name="password" type="password"></form>
          <form method="post" action="/other"><input name="user"><input name="user"><input name="password" type="password"></form>
          <form method="post"><input name="user"><input name="password" type="password">
            <button type="submit" formaction="https://other.example/">Go</button></form>
        "#;
        let found = forms(&page, body);
        assert_eq!(
            found[0].action.as_str(),
            "https://school.example/account/submit"
        );
        assert!(found[0].can_autofill("user", "password"));
        assert_eq!(
            found[0].body(&[("user", "u"), ("password", "p")]),
            b"checked=on&user=u&password=p"
        );
        assert!(found[1..]
            .iter()
            .all(|form| !form.can_autofill("user", "password")));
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
