//! The ENT catalogue: every login route the client knows, embedded in the
//! binary at compile time.
//!
//! `data/providers.json` is the catalogue that `docs/ent/README.md` documents.
//! An entry names a public login entry point, its flow kind and variant, the
//! parameters the exchange needs, and what the research established about
//! signing in without a browser. `load` turns the entries into
//! [`EntRoute`]s. A route whose evidence is `source-only` gets its headless
//! exchange, an [`EntFlowSpec`]; the other routes need a browser.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use url::Url;

use super::EntFlowSpec;

/// The catalogue as it ships with the crate.
const CATALOGUE: &str = include_str!("../../data/providers.json");

/// Host of Index Éducation's hub EduConnect. The hub is the one CAS entry
/// that takes the PRONOTE instance itself as its service.
const HUB_HOST: &str = "hubeduconnect.index-education.net";

/// Who publishes a login route. The kind describes the route owner, not the
/// software supplier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntRouteKind {
    /// An academic or national service.
    Academie,
    /// A regional, departmental or city portal.
    Collectivite,
    /// A route specific to one school.
    Etablissement,
    /// A vendor or a private school network.
    Prive,
}

/// The protocol family of a route, as the catalogue names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EntFlowKind {
    /// A CAS server.
    Cas,
    /// A Keycloak realm.
    Keycloak,
    /// An OpenID Connect authorization endpoint.
    Oidc,
    /// A portal login form followed by redirects.
    FormThenRedirect,
    /// No credential form of its own: a browser session hands its cookies over.
    CookiesOnly,
    /// The sign-in needs a browser.
    Browser,
}

/// The exchange a route follows inside its [`EntFlowKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EntFlowVariant {
    /// A CAS server with its own password form.
    CasPassword,
    /// A CAS server that sends the user to EduConnect.
    CasEduconnect,
    /// A CAS of Édifice whose identity provider depends on the tenant.
    EdificeCas,
    /// The CAS form of Atrium Sud, with device fingerprint fields.
    AtriumForm,
    /// Open ENT NG: `email` and `password` posted to `/auth/login`.
    OpenEntNg,
    /// Open ENT NG reached through EduConnect's unsolicited SSO entry.
    #[serde(rename = "open-ent-ng-educonnect")]
    OpenEntNgEduConnect,
    /// A SAML entry that sends the user to EduConnect.
    SamlEduconnect,
    /// A Shibboleth WAYF page that selects EduConnect.
    WayfEduconnect,
    /// A WAYF page whose continuation is not established.
    WayfForm,
    /// The local account form of laclasse.com.
    LaclasseForm,
    /// A plain form whose field names are not confirmed.
    SimpleForm,
    /// Toutatice.
    Toutatice,
    /// An ATEN page whose script prepares cookies before the form goes out.
    AtenJavascript,
    /// A portal the user navigates.
    InteractivePortal,
    /// The national ÉduConnect page, which creates no transaction for a school.
    EduconnectSaml,
    /// A portal session whose cookies are handed over.
    InteractiveCookieHandoff,
    /// oZe ENT (Kosmos): a Keycloak realm and an API listing the PRONOTE entry.
    Oze,
    /// A Keycloak realm that asks for the identifier before the password.
    KeycloakIdentifierFirst,
    /// An OpenID Connect authorization endpoint backed by Keycloak.
    OidcKeycloak,
}

/// What the catalogue established about signing in without a browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EntHeadless {
    /// A source describes the HTTP sequence. Rustnote has not verified it.
    SourceOnly,
    /// The route needs page JavaScript or an interactive procedure.
    #[serde(rename = "required")]
    BrowserRequired,
    /// The evidence does not say whether a client can complete the route.
    Unknown,
}

/// One entry of the catalogue, as the JSON file holds it.
#[derive(Debug, Deserialize)]
struct RawRoute {
    id: String,
    name: String,
    kind: EntRouteKind,
    start_url: String,
    flow: EntFlowKind,
    variant: EntFlowVariant,
    #[serde(default)]
    parameters: Map<String, Value>,
    headless: EntHeadless,
}

/// One login route of the catalogue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntRoute {
    /// Stable id for saved accounts, for example `ent-27`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Who publishes the route.
    pub kind: EntRouteKind,
    /// The public page an anonymous sign-in starts from. It can lack the
    /// parameters a real transaction needs, such as the service an instance
    /// hands over.
    pub start_url: Url,
    /// The protocol family of the route.
    pub flow: EntFlowKind,
    /// The exchange the route follows inside its flow kind.
    pub variant: EntFlowVariant,
    /// What the catalogue established about signing in without a browser.
    pub headless: EntHeadless,
    /// The query and form fields the exchange needs, as the catalogue records
    /// them. A JSON `null` marks a value the research could not establish.
    pub parameters: Map<String, Value>,
    /// The headless exchange, when the evidence allows one.
    exchange: Option<EntFlowSpec>,
}

impl EntRoute {
    /// The headless exchange of the route, or `None` when the user has to
    /// sign in with a browser.
    pub fn headless_flow(&self) -> Option<&EntFlowSpec> {
        self.exchange.as_ref()
    }

    /// True when the sign-in needs a browser: the catalogue marks the route
    /// `required` or `unknown`.
    pub fn needs_browser(&self) -> bool {
        self.exchange.is_none()
    }

    /// A parameter the catalogue holds as text.
    pub fn parameter(&self, name: &str) -> Option<&str> {
        self.parameters.get(name).and_then(Value::as_str)
    }

    /// True when an instance that redirects to `url` hands its login over to
    /// this route: same origin, a path that starts with the route's own, and
    /// every parameter the route's start URL names. A parameter the route
    /// leaves empty, the service of a CAS, may hold anything.
    pub fn matches(&self, url: &Url) -> bool {
        let path = self.start_url.path();
        self.start_url.origin() == url.origin()
            && url
                .path()
                .strip_prefix(path)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/') || path.ends_with('/'))
            && self
                .start_url
                .query_pairs()
                .filter(|(_, value)| !value.is_empty())
                .all(|(key, value)| {
                    url.query_pairs()
                        .any(|(other, other_value)| other == key && other_value == value)
                })
    }
}

/// Reads the catalogue. The message of an error names the entry at fault.
fn load() -> Result<Vec<EntRoute>, String> {
    #[derive(Deserialize)]
    struct Catalogue {
        providers: Vec<RawRoute>,
    }
    let catalogue: Catalogue = serde_json::from_str(CATALOGUE)
        .map_err(|e| format!("the embedded ENT catalogue is not valid JSON ({e})"))?;
    catalogue
        .providers
        .into_iter()
        .map(|raw| {
            let id = raw.id.clone();
            let start_url = Url::parse(&raw.start_url)
                .map_err(|e| format!("{id}: start URL `{}` is not valid ({e})", raw.start_url))?;
            let exchange =
                exchange_of(&raw, start_url.clone()).map_err(|e| format!("{id}: {e}"))?;
            Ok(EntRoute {
                id: raw.id,
                name: raw.name,
                kind: raw.kind,
                start_url,
                flow: raw.flow,
                variant: raw.variant,
                headless: raw.headless,
                parameters: raw.parameters,
                // The research behind `required` and `unknown` routes found
                // page JavaScript, an interactive procedure or no evidence, so
                // the browser signs in, whatever exchange the variant suggests.
                exchange: if raw.headless == EntHeadless::SourceOnly {
                    exchange
                } else {
                    None
                },
            })
        })
        .collect()
}

/// The headless exchange a variant describes, whatever the evidence says.
/// `None` for the variants that have no headless exchange at all.
fn exchange_of(route: &RawRoute, start_url: Url) -> Result<Option<EntFlowSpec>, String> {
    use EntFlowVariant::*;
    let text = |name: &str| {
        route
            .parameters
            .get(name)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
    };
    let address = |value: &str| {
        Url::parse(value).map_err(|e| format!("parameter address `{value}` is not valid ({e})"))
    };
    Ok(Some(match route.variant {
        CasPassword => EntFlowSpec::Cas { url: start_url },
        CasEduconnect | SamlEduconnect | WayfEduconnect => {
            if start_url.host_str() == Some(HUB_HOST) {
                EntFlowSpec::HubEduConnect { url: start_url }
            } else {
                EntFlowSpec::EduConnect { url: start_url }
            }
        }
        OpenEntNg => EntFlowSpec::OpenEntNg { url: start_url },
        OpenEntNgEduConnect => {
            let Some(provider_id) = text("providerId") else {
                return Err("the open-ent-ng-educonnect variant needs `providerId`".into());
            };
            let login = text("legacy_local_login_url")
                .map(str::to_owned)
                .or_else(|| text("ent_origin").map(|origin| format!("{origin}/auth/login")))
                .ok_or_else(|| "the open-ent-ng-educonnect variant needs `legacy_local_login_url` or `ent_origin`".to_owned())?;
            EntFlowSpec::OpenEntNgEduConnect {
                provider_id: provider_id.to_owned(),
                login_url: address(&login)?,
            }
        }
        LaclasseForm => {
            let fields = route
                .parameters
                .get("credential_fields")
                .and_then(Value::as_array)
                .ok_or("the laclasse-form variant needs `credential_fields`")?;
            let field = |index: usize| {
                fields
                    .get(index)
                    .and_then(Value::as_str)
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
                    .ok_or_else(|| format!("`credential_fields` has no field {index}"))
            };
            EntFlowSpec::Form {
                url: start_url,
                user_field: field(0)?,
                password_field: field(1)?,
            }
        }
        Toutatice => EntFlowSpec::Toutatice { portal: start_url },
        Oze => EntFlowSpec::Oze { url: start_url },
        OidcKeycloak => EntFlowSpec::Oidc { url: start_url },
        // Édifice tenants, Atrium Sud, the e-lyco portal, the Somme extranet
        // and the identifier-first Keycloak realm describe forms whose
        // continuation, fields or transport the research could not establish.
        // The ATEN pages run a script, the portals need navigation, the
        // national ÉduConnect page opens no transaction, and the ENT77 portal
        // hands cookies over.
        EdificeCas
        | AtriumForm
        | WayfForm
        | SimpleForm
        | AtenJavascript
        | InteractivePortal
        | EduconnectSaml
        | InteractiveCookieHandoff
        | KeycloakIdentifierFirst => return Ok(None),
    }))
}

static ROUTES: OnceLock<Vec<EntRoute>> = OnceLock::new();

/// Every route, in the catalogue's order (sorted by id). The catalogue is
/// embedded, and the tests check it, so a failure here is a build defect.
pub(super) fn routes() -> &'static [EntRoute] {
    ROUTES.get_or_init(|| {
        load().expect("the embedded ENT catalogue is valid; its unit tests check it")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_has_a_known_flow_kind_and_a_well_formed_start_url() {
        let document: Value = serde_json::from_str(CATALOGUE).unwrap();
        let entries = document["providers"]
            .as_array()
            .expect("`providers` is a list");
        assert!(!entries.is_empty());
        for entry in entries {
            let id = entry["id"].as_str().unwrap_or("");
            let kind = serde_json::from_value::<EntFlowKind>(entry["flow"].clone())
                .unwrap_or_else(|e| panic!("{id}: unknown flow kind ({e})"));
            let variant = serde_json::from_value::<EntFlowVariant>(entry["variant"].clone())
                .unwrap_or_else(|e| panic!("{id}: unknown variant ({e})"));
            serde_json::from_value::<EntHeadless>(entry["headless"].clone())
                .unwrap_or_else(|e| panic!("{id}: unknown headless evidence ({e})"));
            serde_json::from_value::<EntRouteKind>(entry["kind"].clone())
                .unwrap_or_else(|e| panic!("{id}: unknown kind ({e})"));
            let start_url = entry["start_url"]
                .as_str()
                .and_then(|text| Url::parse(text).ok())
                .unwrap_or_else(|| panic!("{id}: start_url is not a URL"));
            assert!(
                matches!(start_url.scheme(), "http" | "https") && start_url.has_host(),
                "{id}: start URL `{start_url}` is not an http(s) address"
            );
            assert!(
                entry["parameters"].is_object(),
                "{id}: parameters is not an object"
            );
            // The flow kind and the variant agree: each variant belongs to
            // one flow kind.
            let expected = match variant {
                EntFlowVariant::CasPassword
                | EntFlowVariant::CasEduconnect
                | EntFlowVariant::EdificeCas
                | EntFlowVariant::AtriumForm => EntFlowKind::Cas,
                EntFlowVariant::Oze | EntFlowVariant::KeycloakIdentifierFirst => {
                    EntFlowKind::Keycloak
                }
                EntFlowVariant::OidcKeycloak => EntFlowKind::Oidc,
                EntFlowVariant::OpenEntNg
                | EntFlowVariant::OpenEntNgEduConnect
                | EntFlowVariant::SamlEduconnect
                | EntFlowVariant::WayfEduconnect
                | EntFlowVariant::WayfForm
                | EntFlowVariant::LaclasseForm
                | EntFlowVariant::SimpleForm
                | EntFlowVariant::Toutatice => EntFlowKind::FormThenRedirect,
                EntFlowVariant::InteractiveCookieHandoff => EntFlowKind::CookiesOnly,
                EntFlowVariant::AtenJavascript
                | EntFlowVariant::InteractivePortal
                | EntFlowVariant::EduconnectSaml => EntFlowKind::Browser,
            };
            assert_eq!(kind, expected, "{id}: flow and variant disagree");
        }
    }

    #[test]
    fn the_catalogue_loads_in_order() {
        let loaded = load().unwrap();
        let document: Value = serde_json::from_str(CATALOGUE).unwrap();
        assert_eq!(
            loaded.len(),
            document["providers"].as_array().unwrap().len()
        );
        let mut ids: Vec<&str> = loaded.iter().map(|route| route.id.as_str()).collect();
        let sorted = ids.clone();
        ids.sort_unstable();
        assert_eq!(ids, sorted, "the catalogue is sorted by id");
        ids.dedup();
        assert_eq!(ids.len(), loaded.len(), "ids are unique");
        assert_eq!(routes(), loaded.as_slice());
    }

    #[test]
    fn source_only_routes_have_an_exchange_and_the_others_need_a_browser() {
        for route in load().unwrap() {
            match route.headless {
                EntHeadless::SourceOnly => {
                    assert!(
                        route.headless_flow().is_some(),
                        "{}: a source-only route needs a headless exchange",
                        route.id
                    );
                    assert!(!route.needs_browser());
                    assert_ne!(route.flow, EntFlowKind::Browser);
                    assert_ne!(route.flow, EntFlowKind::CookiesOnly);
                }
                EntHeadless::BrowserRequired | EntHeadless::Unknown => {
                    assert!(route.needs_browser(), "{}", route.id);
                    assert!(route.headless_flow().is_none(), "{}", route.id);
                }
            }
        }
    }

    #[test]
    fn each_variant_maps_to_its_exchange() {
        let loaded = load().unwrap();
        let route = |id: &str| loaded.iter().find(|route| route.id == id).unwrap();
        let exchange = |id: &str| route(id).headless_flow().unwrap();
        assert!(matches!(exchange("ent-27"), EntFlowSpec::Cas { .. }));
        assert!(matches!(exchange("arsene-76"), EntFlowSpec::Cas { .. }));
        assert!(matches!(
            exchange("laclasse-educonnect"),
            EntFlowSpec::EduConnect { .. }
        ));
        assert!(matches!(
            exchange("mon-bureau-numerique"),
            EntFlowSpec::EduConnect { .. }
        ));
        assert!(matches!(
            exchange("academie-reunion"),
            EntFlowSpec::EduConnect { .. }
        ));
        assert!(matches!(exchange("e-lyco"), EntFlowSpec::EduConnect { .. }));
        assert!(matches!(
            exchange("hub-educonnect"),
            EntFlowSpec::HubEduConnect { url }
                if url.as_str() == "https://hubeduconnect.index-education.net/EduConnect/cas/login"
        ));
        assert!(matches!(
            exchange("monlycee-idf"),
            EntFlowSpec::OpenEntNg { .. }
        ));
        assert!(matches!(
            exchange("ent-hdf"),
            EntFlowSpec::OpenEntNgEduConnect { ref provider_id, ref login_url, .. }
                if provider_id == "https://enthdf.fr/auth/saml/metadata/idp.xml"
                    && login_url.as_str() == "https://enthdf.fr/auth/login"
        ));
        assert!(matches!(
            exchange("laclasse-lyon"),
            EntFlowSpec::Form { ref user_field, ref password_field, .. }
                if user_field == "username" && password_field == "password"
        ));
        assert!(matches!(
            exchange("toutatice"),
            EntFlowSpec::Toutatice { .. }
        ));

        // The oZe and OpenID Connect variants describe an exchange too; the
        // evidence of their routes keeps the browser in charge.
        let entries: Vec<RawRoute> = serde_json::from_str(CATALOGUE)
            .map(|document: Value| {
                document["providers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|entry| serde_json::from_value(entry.clone()).unwrap())
                    .collect()
            })
            .unwrap();
        let raw = |id: &str| entries.iter().find(|route| route.id == id).unwrap();
        let raw_exchange =
            |id: &str| exchange_of(raw(id), raw(id).start_url.parse().unwrap()).unwrap();
        assert!(matches!(
            raw_exchange("enc-hauts-de-seine"),
            Some(EntFlowSpec::Oze { .. })
        ));
        assert!(matches!(
            raw_exchange("athena-val-doise"),
            Some(EntFlowSpec::Oidc { .. })
        ));
        assert_eq!(route("enc-hauts-de-seine").headless, EntHeadless::Unknown);
        assert_eq!(route("athena-val-doise").headless, EntHeadless::Unknown);
        // Routes without any headless exchange.
        for id in [
            "au-college-84",
            "clicecole",
            "atrium-sud",
            "e-lyco-portal",
            "extranet-colleges-somme",
            "neo-province-sud",
            "educonnect",
            "ent-77-portal",
        ] {
            assert!(raw_exchange(id).is_none(), "{id}");
        }
    }

    #[test]
    fn a_route_matches_the_redirects_that_lead_to_it() {
        let loaded = load().unwrap();
        let route = |id: &str| loaded.iter().find(|route| route.id == id).unwrap();
        let url = |text: &str| Url::parse(text).unwrap();
        // The service an instance hands over may follow the route's parameters.
        assert!(route("ent-27").matches(&url(
            "https://cas.ent27.fr/login?selection=ATS_parent_eleve&service=https%3A%2F%2Fx"
        )));
        // Another selection is another route.
        assert!(!route("ent-27").matches(&url("https://cas.ent27.fr/login?selection=EDU")));
        // The origin and the path have to match; a longer path is accepted
        // only at a segment boundary.
        assert!(
            !route("ent-27").matches(&url("http://cas.ent27.fr/login?selection=ATS_parent_eleve"))
        );
        assert!(!route("ent-27").matches(&url(
            "https://cas.ent27.fr/other?selection=ATS_parent_eleve"
        )));
        assert!(!route("monlycee-idf").matches(&url("https://ent.iledefrance.fr/auth/login2")));
        assert!(route("monlycee-idf")
            .matches(&url("https://ent.iledefrance.fr/auth/login?redirect=%2F")));
        // A homepage route covers every page of its host.
        assert!(route("au-college-84").matches(&url("https://aucollege84.vaucluse.fr/auth/cas")));
        assert!(!route("au-college-84").matches(&url("https://other.vaucluse.fr/")));
        // A route whose path ends with a slash covers what follows it too.
        assert!(route("educonnect").matches(&url("https://educonnect.education.gouv.fr/idp/x")));
        assert!(route("ent-27").parameter("providerId").is_none());
        assert_eq!(
            route("ent-hdf").parameter("providerId"),
            Some("https://enthdf.fr/auth/saml/metadata/idp.xml")
        );
    }
}
