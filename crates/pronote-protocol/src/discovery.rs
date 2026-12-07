//! Finds instances: the mobile information file and the geolocation search.
//!
//! The official app reads `<instance>/InfoMobileApp.json` before it opens an
//! espace page, to list the spaces, the version and whether logins go
//! through an ENT. It searches schools around the phone's position through
//! Index Éducation's `geoloc.php`.

use scraper::{Html, Selector};
use serde_json::Value;
use url::Url;

use crate::error::{Error, Result};
use crate::session::instance_root;
use crate::space::Space;
use crate::transport::{validate_http_url, Request, Transport};

/// Value of the `id` query parameter the official app sends with the
/// information file.
pub const MOBILE_APP_ID: &str = "0D264427-EEFC-4810-A9E9-346942A862A4";

/// Endpoint that lists the schools around a position.
pub const GEOLOC_URL: &str = "https://www.index-education.com/swie/geoloc.php";

/// One user space an instance serves.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct InstanceSpace {
    /// Display name, for example "Espace Parents".
    #[serde(rename = "nom")]
    pub name: String,
    /// Page to open, relative to the instance root, for example
    /// `mobile.parent.html`.
    #[serde(rename = "URL")]
    pub page: String,
    /// Espace number the page announces.
    #[serde(rename = "genreEspace")]
    pub genre: i64,
    /// The space delegates its logins to an ENT. Absent on older versions.
    #[serde(rename = "avecDelegation", default)]
    pub delegated: bool,
}

impl InstanceSpace {
    /// The space among the seven standard ones, when the page names one.
    pub fn space(&self) -> Option<Space> {
        self.page.rsplit('/').next().and_then(Space::from_page)
    }
}

/// What `InfoMobileApp.json` says about an instance.
#[derive(Clone, PartialEq, Eq)]
pub struct InstanceInfo {
    pub spaces: Vec<InstanceSpace>,
    /// Version numbers, for example `[2026, 2, 9]`.
    pub version: Vec<i64>,
    pub establishment: Option<String>,
    /// Untrusted CAS address advertised by the instance. Use the ENT
    /// catalogue or an explicitly configured origin before sending credentials.
    pub cas_url: Option<String>,
    /// `CAS.jetonCAS` of the information file: what a delegated espace
    /// expects in the `validationAppliMobile` cookie of a mobile enrollment.
    /// Read whenever the instance publishes one, as the official shell reads
    /// it, whatever `CAS.actif` says. `None` when there is none.
    pub cas_token: Option<String>,
    /// The complete document, for anything not modelled above.
    pub raw: Value,
}

impl InstanceInfo {
    /// Version as text, for example "2026.2.9".
    pub fn version_text(&self) -> String {
        self.version
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(".")
    }

    /// The entry of one of the standard spaces.
    pub fn space(&self, space: Space) -> Option<&InstanceSpace> {
        self.spaces
            .iter()
            .find(|entry| entry.space() == Some(space))
    }

    /// The entry whose espace number is `genre`.
    pub fn space_with_genre(&self, genre: i64) -> Option<&InstanceSpace> {
        self.spaces.iter().find(|entry| entry.genre == genre)
    }
}

/// URL of the mobile information file of the instance at `url`, which may be
/// an espace page or the instance root.
pub fn info_url(instance: &Url) -> Result<Url> {
    validate_http_url(instance, false)?;
    instance_root(instance)?
        .join(&format!("InfoMobileApp.json?id={MOBILE_APP_ID}"))
        .map_err(|e| Error::Protocol(format!("bad instance URL: {e}")))
}

/// Reads `InfoMobileApp.json` of the instance at `url`.
pub async fn instance_info(transport: &dyn Transport, url: &Url) -> Result<InstanceInfo> {
    let endpoint = info_url(url)?;
    let response = transport
        .request(Request::get(endpoint.clone()).for_instance(false))
        .await?;
    if response.final_url.origin() != endpoint.origin()
        || response.final_url.path() != endpoint.path()
    {
        return Err(Error::UnsafeDestination);
    }
    if std::str::from_utf8(&response.body).is_ok_and(crate::html::is_ip_suspended) {
        return Err(Error::IpSuspended);
    }
    if response.status != 200 {
        return Err(Error::Http {
            status: response.status,
            body: String::new(),
        });
    }
    let text = response.text()?;
    parse_instance_info(&decode_document(&text)?)
}

/// Parses the document, or the text of the page when a browser wrapped it.
fn decode_document(text: &str) -> Result<Value> {
    let trimmed = text.trim().trim_start_matches('\u{feff}').trim_start();
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        return Ok(value);
    }
    let invalid = || Error::Protocol("the discovery response is not JSON".into());
    let document = Html::parse_document(trimmed);
    let pre = Selector::parse("pre").expect("valid selector");
    let mut blocks = document.select(&pre);
    let text = blocks
        .next()
        .ok_or_else(invalid)?
        .text()
        .collect::<String>();
    if blocks.next().is_some() {
        return Err(invalid());
    }
    serde_json::from_str(text.trim()).map_err(|_| invalid())
}

/// Reads the content of `InfoMobileApp.json`.
pub fn parse_instance_info(document: &Value) -> Result<InstanceInfo> {
    let spaces: Vec<InstanceSpace> = match document.get("espaces") {
        Some(Value::Array(entries)) => entries
            .iter()
            .map(|entry| serde_json::from_value(entry.clone()))
            .collect::<std::result::Result<_, _>>()
            .map_err(|_| Error::Protocol("invalid espace entry".into()))?,
        Some(_) => return Err(Error::Protocol("`espaces` is not a list".into())),
        None => Vec::new(),
    };
    if spaces.is_empty() {
        return Err(Error::Protocol("InfoMobileApp.json lists no espace".into()));
    }
    for entry in &spaces {
        let path_valid = entry.page.split('/').all(|segment| {
            !matches!(segment, "" | "." | "..")
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        });
        let mobile = entry
            .page
            .rsplit('/')
            .next()
            .is_some_and(|page| page.starts_with("mobile."));
        if !path_valid || entry.space().map(|space| space.genre(mobile)) != Some(entry.genre) {
            return Err(Error::Protocol(
                "discovery listed an invalid espace path or role".into(),
            ));
        }
    }
    let version = match document.get("version") {
        Some(Value::Array(numbers)) => numbers.iter().filter_map(Value::as_i64).collect(),
        Some(Value::String(text)) => text
            .split('.')
            .filter_map(|part| part.trim().parse().ok())
            .collect(),
        _ => Vec::new(),
    };
    let cas = document.get("CAS").and_then(|cas| {
        let active = cas.get("actif").and_then(Value::as_bool).unwrap_or(false);
        let url = cas
            .get("casURL")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let parsed = Url::parse(url).ok()?;
        (active && validate_http_url(&parsed, false).is_ok()).then(|| url.to_owned())
    });
    let cas_token = document
        .pointer("/CAS/jetonCAS")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_owned);
    Ok(InstanceInfo {
        spaces,
        version,
        establishment: document
            .get("nomEtab")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_owned),
        cas_url: cas,
        cas_token,
        raw: document.clone(),
    })
}

/// A school found around a position.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct School {
    /// Instance root, for example `https://0131927Z.index-education.net/pronote`.
    pub url: String,
    pub name: String,
    pub postal_code: String,
    pub latitude: f64,
    pub longitude: f64,
}

impl School {
    /// Great-circle distance to a position, in metres.
    pub fn distance_m(&self, latitude: f64, longitude: f64) -> f64 {
        const EARTH_RADIUS_M: f64 = 6_371_000.0;
        let to_radians = |degrees: f64| degrees * std::f64::consts::PI / 180.0;
        let (lat1, lat2) = (to_radians(self.latitude), to_radians(latitude));
        let d_lat = lat2 - lat1;
        let d_long = to_radians(longitude - self.longitude);
        let a =
            (d_lat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (d_long / 2.0).sin().powi(2);
        2.0 * EARTH_RADIUS_M * a.clamp(0.0, 1.0).sqrt().asin()
    }
}

/// Encodes `text` for an `application/x-www-form-urlencoded` body.
fn form_encode(text: &str) -> String {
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

/// Sends the supplied latitude and longitude to Index Éducation's school
/// search service at `www.index-education.com`. This request omits account
/// cookies. Sort by [`School::distance_m`] for a nearest-first list.
pub async fn search_schools(
    transport: &dyn Transport,
    latitude: f64,
    longitude: f64,
) -> Result<Vec<School>> {
    if !valid_position(latitude, longitude) {
        return Err(Error::Protocol("invalid school search coordinates".into()));
    }
    let url = Url::parse(GEOLOC_URL).expect("constant URL is valid");
    // The official app sends this exact document, field names first.
    let query = format!(r#"{{"nomFonction":"geoLoc","lat":{latitude},"long":{longitude}}}"#);
    let body = format!("data={}", form_encode(&query));
    let request = Request::post(url.clone(), body.into_bytes())
        .with_header("Content-Type", "application/x-www-form-urlencoded")
        .following_redirects(false)
        .without_cookies();
    let response = transport.request(request).await?;
    if response.final_url != url {
        return Err(Error::UnsafeDestination);
    }
    if response.status != 200 {
        return Err(Error::Http {
            status: response.status,
            body: String::new(),
        });
    }
    parse_schools(&decode_document(&response.text()?)?)
}

fn valid_position(latitude: f64, longitude: f64) -> bool {
    (-90.0..=90.0).contains(&latitude) && (-180.0..=180.0).contains(&longitude)
}

/// Reads the answer of the geolocation service: a list of schools, or an
/// object holding that list under a key.
pub fn parse_schools(document: &Value) -> Result<Vec<School>> {
    let entries = match document {
        Value::Array(_) => document.as_array(),
        Value::Object(_) => document
            .as_object()
            .and_then(|fields| fields.values().find(|value| value.is_array()))
            .and_then(Value::as_array),
        _ => None,
    };
    let Some(entries) = entries else {
        return Err(Error::Protocol(
            "the geolocation answer is not a list".into(),
        ));
    };
    let number = |value: &Value| {
        value.as_f64().or_else(|| {
            value
                .as_str()
                .and_then(|text| text.trim().replace(',', ".").parse().ok())
        })
    };
    Ok(entries
        .iter()
        .filter_map(|entry| {
            let url = entry.get("url")?.as_str()?.trim();
            let (latitude, longitude) = (number(entry.get("lat")?)?, number(entry.get("long")?)?);
            let parsed = Url::parse(url).ok()?;
            if !valid_position(latitude, longitude)
                || validate_http_url(&parsed, false).is_err()
                || parsed.query().is_some()
                || parsed.fragment().is_some()
            {
                return None;
            }
            Some(School {
                url: url.trim_end_matches('/').to_owned(),
                name: entry
                    .get("nomEtab")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                postal_code: entry
                    .get("cp")
                    .map(|value| {
                        value
                            .as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| value.to_string())
                    })
                    .unwrap_or_default(),
                latitude,
                longitude,
            })
        })
        .collect())
}

redacted_debug!(InstanceSpace, InstanceInfo, School);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{Method, MockReply, MockTransport};
    use serde_json::json;
    use std::sync::Arc;

    const INFO: &str = r#"{"modeModif":true,"version":[2026,2,9],"date":"2026-12-04T21:46:59.880Z","espaces":[{"nom":"Espace Direction","URL":"mobile.direction.html","genreEspace":17},{"nom":"Espace Parents","URL":"mobile.parent.html","genreEspace":7,"avecDelegation":true},{"nom":"Espace Élèves","URL":"mobile.eleve.html","genreEspace":6}],"CAS":{"actif":false,"casURL":""},"nomEtab":"SITE DE DEMONSTRATION","collectivite":{"L":"Collectivite","genreCollectivite":0}}"#;

    fn transport_with(reply: MockReply) -> Arc<MockTransport> {
        let transport = MockTransport::new();
        transport.route_url("InfoMobileApp.json", reply);
        transport.route_url("geoloc.php", MockReply::status(200).with_body(r#"[{"url":"https:\/\/0131927Z.index-education.net\/pronote","nomEtab":"COLLEGE HONORE DAUMIER","lat":"43.261157538","long":"5.387322425","cp":"13008"},{"url":"https:\/\/x.index-education.net\/pronote\/","nomEtab":"LYCEE X","lat":43.5,"long":5.5,"cp":"13003"},{"nomEtab":"no url"}]"#));
        Arc::new(transport)
    }

    #[tokio::test]
    async fn recognizes_an_ip_suspension_before_sign_in() {
        let transport = transport_with(MockReply::text(
            "<html><body>Votre adresse IP est provisoirement suspendue!</body></html>",
        ));
        let url = Url::parse("https://school.example/pronote/").unwrap();
        assert!(matches!(
            instance_info(&*transport, &url).await,
            Err(Error::IpSuspended)
        ));
    }

    #[tokio::test]
    async fn reads_the_mobile_information_file() {
        let transport = transport_with(
            MockReply::status(200)
                .with_header("Content-Type", "text/json; charset=UTF-8")
                .with_body(INFO),
        );
        let info = instance_info(
            &*transport,
            &Url::parse("https://demo.index-education.net/pronote/mobile.eleve.html").unwrap(),
        )
        .await
        .unwrap();
        let request = &transport.requests()[0];
        assert_eq!(request.method, Method::Get);
        assert_eq!(
            request.url.as_str(),
            "https://demo.index-education.net/pronote/InfoMobileApp.json?id=0D264427-EEFC-4810-A9E9-346942A862A4"
        );
        assert_eq!(info.version_text(), "2026.2.9");
        assert_eq!(info.establishment.as_deref(), Some("SITE DE DEMONSTRATION"));
        assert_eq!(info.cas_url, None);
        assert_eq!(info.cas_token, None);
        assert_eq!(info.spaces.len(), 3);
        let parents = info.space(Space::Parent).unwrap();
        assert_eq!(
            (parents.name.as_str(), parents.page.as_str(), parents.genre),
            ("Espace Parents", "mobile.parent.html", 7)
        );
        assert!(parents.delegated);
        assert!(!info.space(Space::Student).unwrap().delegated);
        assert_eq!(info.space_with_genre(17).unwrap().name, "Espace Direction");
        assert!(info.space(Space::Professor).is_none());
        assert!(info.raw.get("modeModif").and_then(Value::as_bool).unwrap());
    }

    #[test]
    fn parses_the_information_document() {
        let document: Value = serde_json::from_str(INFO).unwrap();
        let info = parse_instance_info(&document).unwrap();
        assert_eq!(info.version, [2026, 2, 9]);
        let cas = parse_instance_info(&json!({
            "espaces": [{"nom": "Élèves", "URL": "mobile.eleve.html", "genreEspace": 6}],
            "version": "2024.1.2", "nomEtab": "", "CAS": {"actif": true, "casURL": "https://cas.example.fr/"}
        }))
        .unwrap();
        assert_eq!(cas.cas_url.as_deref(), Some("https://cas.example.fr/"));
        assert_eq!(cas.cas_token, None, "no token in that file");
        assert_eq!(cas.version_text(), "2024.1.2");
        assert!(cas.establishment.is_none());
        // The token of the enrollment, as a delegated instance publishes it.
        let delegated = parse_instance_info(&json!({
            "espaces": [{"nom": "Élèves", "URL": "mobile.eleve.html", "genreEspace": 6, "avecDelegation": true}],
            "version": [2026, 2, 9],
            "CAS": {"actif": true, "casURL": "", "jetonCAS": " a-cas-token "}
        }))
        .unwrap();
        assert_eq!(delegated.cas_token.as_deref(), Some("a-cas-token"));
        assert!(delegated.cas_url.is_none());
        assert!(delegated.space(Space::Student).unwrap().delegated);
        for cas in [
            json!({"actif": true, "jetonCAS": "  "}),
            json!({"actif": true, "jetonCAS": ""}),
            json!({"actif": true, "jetonCAS": 42}),
            json!({"actif": true}),
        ] {
            let info = parse_instance_info(&json!({
                "espaces": [{"nom": "Élèves", "URL": "mobile.eleve.html", "genreEspace": 6}],
                "CAS": cas
            }))
            .unwrap();
            assert_eq!(info.cas_token, None);
        }
        // The official shell reads the token without looking at the flag of
        // the versions before 2022: an espace that says it delegates and a
        // published token are what the enrollment needs.
        let unflagged = parse_instance_info(&json!({
            "espaces": [{"nom": "Élèves", "URL": "mobile.eleve.html", "genreEspace": 6}],
            "CAS": {"actif": false, "jetonCAS": "a-cas-token"}
        }))
        .unwrap();
        assert_eq!(unflagged.cas_token.as_deref(), Some("a-cas-token"));
        assert!(unflagged.cas_url.is_none());
        let inactive = parse_instance_info(&json!({"espaces": [{"nom": "a", "URL": "parent.html", "genreEspace": 2}], "CAS": {"actif": true, "casURL": ""} })).unwrap();
        assert_eq!(inactive.cas_url, None);
        assert!(
            parse_instance_info(&json!({"version": [1]})).is_err(),
            "no espace"
        );
        assert!(parse_instance_info(&json!({"espaces": "x"})).is_err());
        assert!(
            parse_instance_info(&json!({"espaces": [{"nom": "a", "URL": "x"}]})).is_err(),
            "genreEspace is required"
        );
    }

    #[test]
    fn decodes_a_document_wrapped_in_a_page() {
        let wrapped =
            "<html><body><pre>{\"espaces\": [], \"nomEtab\": \"X &amp; Y\"}</pre></body></html>";
        assert_eq!(
            decode_document("\u{feff}{\"espaces\": []}").unwrap(),
            json!({"espaces": []})
        );
        let value = decode_document(wrapped).unwrap();
        assert_eq!(value["nomEtab"], "X & Y");
        assert!(decode_document("<html>maintenance</html>").is_err());
        assert_eq!(
            info_url(&Url::parse("https://h.fr/pronote/eleve.html?a=1").unwrap())
                .unwrap()
                .as_str(),
            "https://h.fr/pronote/InfoMobileApp.json?id=0D264427-EEFC-4810-A9E9-346942A862A4"
        );
        assert_eq!(
            info_url(&Url::parse("https://h.fr").unwrap())
                .unwrap()
                .as_str(),
            "https://h.fr/InfoMobileApp.json?id=0D264427-EEFC-4810-A9E9-346942A862A4"
        );
    }

    #[tokio::test]
    async fn searches_schools_around_a_position() {
        let transport = transport_with(MockReply::status(500));
        let schools = search_schools(&*transport, 43.29, 5.37).await.unwrap();
        let request = &transport.requests()[0];
        assert_eq!(request.method, Method::Post);
        assert_eq!(request.url.as_str(), GEOLOC_URL);
        assert_eq!(
            request.header("Content-Type"),
            Some("application/x-www-form-urlencoded")
        );
        assert_eq!(
            String::from_utf8(request.body.clone()).unwrap(),
            r"data=%7B%22nomFonction%22%3A%22geoLoc%22%2C%22lat%22%3A43.29%2C%22long%22%3A5.37%7D"
        );
        assert_eq!(schools.len(), 2, "an entry without a URL is skipped");
        assert_eq!(
            schools[0].url,
            "https://0131927Z.index-education.net/pronote"
        );
        assert_eq!(schools[0].name, "COLLEGE HONORE DAUMIER");
        assert_eq!(
            (schools[0].latitude, schools[0].longitude),
            (43.261157538, 5.387322425)
        );
        assert_eq!(schools[0].postal_code, "13008");
        assert_eq!(schools[1].url, "https://x.index-education.net/pronote");
        // The search point is a few kilometres away.
        let distance = schools[0].distance_m(43.29, 5.37);
        assert!((2500.0..4500.0).contains(&distance), "{distance}");
        assert_eq!(
            schools[0].distance_m(schools[0].latitude, schools[0].longitude),
            0.0
        );
    }

    #[tokio::test]
    async fn school_search_omits_cookies_and_rejects_redirects_and_invalid_coordinates() {
        let transport = MockTransport::new();
        let endpoint = Url::parse(GEOLOC_URL).unwrap();
        transport.set_cookie(&endpoint, "account", "private");
        transport.push(
            MockReply::status(307)
                .redirect(307, "https://other.example/search")
                .with_header("Set-Cookie", "search=unsolicited; Path=/"),
        );
        for (lat, lon) in [(f64::NAN, 1.0), (1.0, f64::INFINITY), (-91.0, 1.0)] {
            assert!(search_schools(&transport, lat, lon).await.is_err());
        }
        assert_eq!(transport.request_count(), 0);
        assert!(matches!(
            search_schools(&transport, 43.2, 5.3).await,
            Err(Error::Http { status: 307, .. })
        ));
        assert_eq!(transport.request_count(), 1);
        assert!(transport.requests()[0].header("Cookie").is_none());
        assert_eq!(
            transport.cookie_header(&endpoint).as_deref(),
            Some("account=private")
        );
    }

    #[test]
    fn discovery_rejects_foreign_paths_mismatched_roles_and_invalid_locations() {
        for page in [
            "/mobile.eleve.html",
            "../mobile.eleve.html",
            "//other.example/mobile.eleve.html",
            "https://other.example/mobile.eleve.html",
            "mobile.parent.html",
            "mobile.eleve.html?token=x",
        ] {
            assert!(parse_instance_info(
                &json!({"espaces":[{"nom":"Élèves", "URL": page, "genreEspace":6}]})
            )
            .is_err());
        }
        let schools = parse_schools(&json!([
            {"url":"http://school.example", "lat":1, "long":2},
            {"url":"https://school.example", "lat":"NaN", "long":2},
            {"url":"https://school.example", "lat":91, "long":2},
            {"url":"https://school.example", "lat":1, "long":181},
            {"url":"https://school.example/pronote", "lat":1, "long":2}
        ]))
        .unwrap();
        assert_eq!(schools.len(), 1);
    }

    #[test]
    fn parses_other_answer_shapes() {
        let schools = parse_schools(&json!({"schools": [{"url": "https://a", "nomEtab": "A", "lat": "43,5", "long": 1, "cp": 75000}]})).unwrap();
        assert_eq!(schools[0].latitude, 43.5);
        assert_eq!(schools[0].postal_code, "75000");
        assert_eq!(schools[0].longitude, 1.0);
        assert!(parse_schools(&json!("text")).is_err());
        assert!(parse_schools(&json!({})).is_err());
        assert_eq!(form_encode("a b&c=d/é"), "a+b%26c%3Dd%2F%C3%A9");
    }

    #[tokio::test]
    async fn failures_are_typed() {
        let transport = MockTransport::new();
        transport.push(MockReply::status(404).with_body("nothing"));
        let error = instance_info(&transport, &Url::parse("https://h.fr/pronote/").unwrap())
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Http { status: 404, .. }));
        let transport = MockTransport::new();
        transport.push(MockReply::text("<html>not a school list</html>"));
        let error = search_schools(&transport, 0.0, 0.0).await.unwrap_err();
        assert!(matches!(error, Error::Protocol(_)));
    }
}
