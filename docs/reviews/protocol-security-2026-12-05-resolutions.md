# Protocol security review resolutions

## Public API changes

- `Session::open`, `login`, `logout`, `call`, `call_detailed`, `call_once`, `call_detailed_once`, `children`, `select_member`, `attachment_url`, and `download` retain their signatures. `SessionOptions` adds `allow_insecure_http`, and `LoginOptions` adds `register_device`. Both default to false. Update exhaustive struct literals.
- `Session::generation`, `call_detailed_in_generation`, and `attachment_url_in_generation` let callers bind references to the session that issued them. After re-login, choose the child again and rebuild reference-bearing requests. `Session::mobile_token` returns the current token and device UUID for per-account storage.
- `Reply::rapport_saisie` is an optional `WriteReport` with the raw report and an optional `WriteWarning`. `call` and `call_once` still return only `dataSec.data`. `SessionAttributes` adds the delegated access mode.
- `api::answer_survey(&Value, &[(Value, SurveyAnswer)]) -> Result<Request>` takes one survey and current question references. `api::quiz_questions(Value, &Value, i64, bool) -> Result<Request>` takes the execution ID, item reference, question index and initialization flag. `api::signatory_link(&Value) -> Result<Request>` requires a signer. `api::view_signed_document(&Value) -> Result<Request>` requires a document. `api::evaluation_details_for_pillar` is an additional builder.
- HTTP `transport::Request` now requires its constructors because it carries private request policy. `without_cookies` and `sends_cookies` expose the cookie policy to callers and transport implementations. `ReqwestTransportBuilder::timeout(None)` and `connect_timeout(None)` restore the relevant defaults.
- `Error` adds destination, limit, malformed-reply, uncertain-write, cancelled-write, stale-reference, server expiry, sequence, registration and re-enrollment variants. HTTP body and server title and message fields remain available for source compatibility. Crate-produced errors leave those fields empty. `AuthInfo` exposes the token through its field and omits it from serialization.
- `ent::login_delegated_for` accepts the caller's issuer choice alongside the instance entry URL. `ent::login_delegated` returns a browser step for an instance-selected redirect. `BrowserFlow::validate_callback` checks its expected HTTPS origin and exact espace path. `EntRoute` exposes aliases, end-to-end verification status and the browser route for superseded entries.

## Findings

| ID | State | Commit | Regression test and remaining work |
| --- | --- | --- | --- |
| B1 | Fixed | `c6d8eda`, `b60e81c`, `028c22e`, `35fac4f` | `unfamiliar_documents_actions_and_methods_never_get_credentials`, `interactive_issuer_routes_do_not_send_credentials_or_assertions`, and `delegated_login_ignores_location_on_error_status_and_rejects_http_catalogue`. Only explicitly chosen HTTPS provider forms can receive a credential POST. SAML, WAYF and other interactive exchanges use the browser pending verified transitions and role-specific tests. |
| B2 | Fixed | `1ea217d`, `fe517cb` | `http_requires_explicit_instance_opt_in`, `redirect_checks_destination_before_reusing_a_request`, and `mock_follows_redirects_only_when_asked`. Numbered POSTs never follow redirects. The transport stops HTTPS downgrades and cross-origin 307 and 308 responses, and strips the body and caller headers from bodyless cross-origin redirect hops. |
| B3 | Fixed | `349eb91`, `61e9e87` | `only_known_consultations_allow_replay`, `unreadable_write_replies_are_uncertain_and_never_replayed`, and `an_expired_session_logs_in_again_once`. The app's data layer still needs to map the new unknown-outcome error. |
| M1 | Fixed | `774985d`, `aa1b63d`, `9ab5c66` | `reqwest_counts_http_gzip_output_before_buffering_it`, `response_budget_counts_decoded_chunks_before_copying_them`, `inflation_enforces_input_and_output_budgets_independently`, and `inflation_requires_a_complete_stream`. HTTP-decoded replies have an 8 MiB limit, downloads 64 MiB, and protocol DEFLATE 4 MiB compressed and 16 MiB inflated. |
| M2 | Fixed | `cf7473f`, `f1f2e33`, `a1af753`, `aa1b63d`, `626c434` | `wire_data_and_credentials_are_redacted` and `legacy_error_fields_do_not_print_untrusted_text`. Typed payload fields remain available for deliberate use. |
| M3 | Partially fixed | `1ea217d`, `ea8f9fd`, `a280835`, `aa1b63d` | `http_and_payload_failures_are_typed`, `a_refused_call_names_the_function_and_omits_server_text`, and `legacy_error_fields_do_not_print_untrusted_text`. Crate diagnostics omit URLs, bodies and decrypted text. Malformed numbered replies carry function and HTTP status. Legacy network, HTTP and server error variants still lack uniform structured operation metadata. |
| M4 | Partially fixed | `9a706b5`, `fe517cb` | `jar_limits_cookies_to_the_origin_and_path`, `jar_honours_expiry_and_limits_storage`, and `mock_carries_cookies_across_requests`. All Domain attributes are rejected. The jar accepts Secure cookies only over HTTPS, limits storage, and keeps HttpOnly out of the public accessor. Full browser SameSite behavior needs site context. The caller still owns the jar lifecycle and must provide a fresh transport per account and ENT transaction. |
| M5 | Fixed | `5a07a86` | `cancellation_spends_the_order_and_failed_relogin_keeps_old_state_invalid` and `a_session_that_expires_again_gives_up_after_one_relogin`. A cancelled exchange spends its order. A replacement wire session becomes visible only after login succeeds. |
| M6 | Fixed | `61e9e87`, `1542512`, `f75d359` | `parent_spaces_sign_with_the_selected_member`, `stale_objects_and_ip_suspension_do_not_trigger_replay`, and `download_resolves_urls_against_the_instance_root`. A parent replay never guesses the child. Callers handling references across separately opened sessions must keep their generation with the reference. |
| M7 | Fixed | `f1f2e33`, `a1af753`, `441192c` | `write_report_distinguishes_failure_cancellation_and_warning`. The demo verifies reads only. Live write acknowledgement and function-specific notices need a permitted account. |
| M8 | Fixed | `a1af753`, `e627143`, `76360ff` | `handshake_and_exchange_check_response_identity`, `open_with_options_sends_the_client_identifier_and_bypass`, and `pages`. Normal replies bind origin, path, session, function, order, and payload shape. A standalone `Erreur` invalidates the wire state. |
| M9 | Fixed | `a8e12aa`, `8a3f9c2` | `replies_inflate_directly_to_json_text`, `encoding_matches_independent_vectors`, and `encryption_and_compression_follow_the_page_flags`. Independent raw-DEFLATE and AES vectors cover the inbound paths. The demo advertises neither option. |
| M10 | Fixed | `c6d8eda`, `b60e81c` | `interactive_issuer_routes_do_not_send_credentials_or_assertions` and `caller_cannot_replace_or_duplicate_the_configured_issuer_selection`. The browser handles ÉduConnect storage and profile selection. |
| M11 | Partially fixed | `028c22e`, `c18070a` | `callback_requires_the_instance_space_and_complete_delegated_mode` and `delegated_login_requires_an_issuer_choice_even_for_a_known_ent`. Completion requires a delegated page on the expected instance and space. Typed cookie or mobile-token transfer still needs an authenticated browser transaction and platform integration. |
| M12 | Partially fixed | `c6416bd`, `b170bc9` | `recovery_rotates_mobile_tokens_without_registering_the_device` and `double_authentication_verifies_the_pin_and_registers_the_device`. The crate publishes a replacement token with its UUID after success and avoids implicit registration. Durable account storage and live token and enrollment behavior need integration and verification. |
| M13 | Fixed | `a387558` | `survey_payloads_edit_only_the_named_questions`. The read-state builder omits every survey field. This payload follows the documented recipient form and needs live verification with an account that has news. The data-layer path that still builds the old payload is listed below. |
| M14 | Fixed | `1542512`, `c6d8eda` | `download_resolves_urls_against_the_instance_root`, `attachment_urls_encrypt_the_reference_with_the_session_key`, and the live student attachment. Downloads stay on the exact instance origin, and the old oZe external-route request uses the browser. |
| m1 | Partially fixed | `b170bc9`, `c6416bd` | `ent_login_uses_the_handed_over_credentials` checks that the original issuer password and delegated fields are dropped. Explicit buffer erasure needs coordinated dependency and lockfile changes. HTTP, JSON, caller-owned credentials, and cookie copies have separate lifetimes. |
| m2 | Fixed | `a6d6f09`, `4f8e188` | `qr_failures_share_one_error_and_validate_both_fields` covers leading zeros, ASCII digits, the ciphertext bound, and invalid plaintext. The QR cipher has no authentication tag. Server login remains the final check. |
| m3 | Fixed | `a280835`, `a8e12aa` | `encrypted_key_handoff_rejects_malformed_lists_uniformly` and `encoding_matches_independent_vectors`. Invalid encrypted key handoffs return one public error. TLS authenticates the connection. |
| m4 | Partially fixed | `028c22e`, `1dd80b9` | `every_nonzero_integer_enables_credential_case_comparison` and `callback_requires_the_instance_space_and_complete_delegated_mode`. Legacy unsalted passwords, mobile canonical-login variants, and delegated sentinel behavior still need trusted fixtures. |
| m5 | Fixed | `f75d359` | `server_error_codes_map_to_typed_errors` and `stale_objects_and_ip_suspension_do_not_trigger_replay`. Code 25 remains a server limit with no assumed retry delay. |
| m6 | Fixed | `48789ee`, `e627143`, `8a3f9c2` | `start_parser_skips_inert_text_and_reads_nested_literals_and_escapes` and `reads_the_served_mobile_page`. The parser rejects incomplete or ambiguous calls without evaluating scripts. |
| m7 | Fixed | `35fac4f` | `only_successful_unambiguous_controls_are_sent` and `unfamiliar_documents_actions_and_methods_never_get_credentials`. Unsupported or ambiguous controls require a browser. |
| m8 | Fixed | `c18070a`, `0491f3e`, `8a3f9c2` | `explicit_issuer_accepts_the_live_service_url_and_legacy_id`, `detection_recognises_the_route_of_a_start_url`, and `only_supported_https_adapters_get_a_headless_exchange`. Catalogue evidence remains distinct from runtime support. |
| m9 | Fixed | `43d4f3b`, `e627143`, `626c434` | `discovery_rejects_foreign_paths_mismatched_roles_and_invalid_locations` and `decodes_a_document_wrapped_in_a_page`. CAS discovery is an untrusted hint. |
| m10 | Partially fixed | `fe517cb` | `school_search_omits_cookies_and_rejects_redirects_and_invalid_coordinates` and `searches_schools_around_a_position`. The library sends the exact supplied coordinates to Index Éducation without cookies or redirects. Any app that exposes this service must describe the recipient and coordinates and offer manual selection. |
| m11 | Fixed | `341cd20`, `e627143` | `overview_payloads_match_captured_requests`, `homework_payloads`, and `evaluations_and_presence_payloads`. The fixture covers the captured overview shapes. Quiz review and document links still need live accounts with those features. |
| m12 | Fixed | `3828351` | `calendar_tokens_and_versions_are_encoded_as_query_values`. The returned URL contains a private subscription token. |
| m13 | Deferred | None | No dependency migration or audit change. The RSA advisory concerns private-key timing and production uses only public-key encryption. The integrator owns coordinated Chrono, scraper and lockfile changes and release-graph auditing. |
| N1 | Fixed | `78543df` | `base64_rejects_mixed_alphabets_padding_and_nonzero_tail_bits` and `base64_helpers`. |
| N2 | Partially fixed | `e627143` | `reqwest_transport_builds_and_sends_its_user_agent`. The legacy session user-agent field documents the transport builder as the source. Unused dependency features and dependencies need manifest and lockfile work across the workspace. |

## Verification

The supplied baseline was 120 unit tests. The final protocol run passed 136 unit tests and one doc test. The filtering rules replaced several mocks that expected insecure ENT submissions with tests for browser fallback and origin checks.

`cargo fmt --all`, `cargo clippy -p pronote-protocol --all-targets -- -D warnings`, and `cargo test -p pronote-protocol` passed. Every Cargo command used `CARGO_BUILD_JOBS=2`.

One invocation of `PRONOTE_DEMO=1 cargo test -p pronote-protocol --test demo -- --ignored --nocapture` passed both tests with two sign-ins. Both roles read school data and logged out. The student test downloaded a 147,489-byte PDF. The selected parent child's lesson log contained no attachment. The tests sent no school-data writes.

Keep headless ENT out of the app for this release. Before offering a route, verify its origin and transition allowlist, student and parent login, unknown-page fallback, the delegated PRONOTE handshake, and supported role or MFA steps with authorized accounts. A browser-based sign-in also needs a platform transaction that validates its callback and transfers the intended account's token or cookies. The demo cannot verify these paths, provider-domain cookie compatibility, encrypted/compressed modes on a live instance, or Android TLS behavior.

## Proposed changes outside protocol ownership

This worktree leaves the data layer, app, manifests at the workspace root, and lockfile to their owners. The patch below adapts the current data layer to the protocol's unknown-outcome error, detailed write reports, and dedicated news read-state request. It also updates the existing fixtures. Apply it against the current versions of those files after merging the protocol work.

```diff
--- a/crates/pronote-core/src/api.rs
+++ b/crates/pronote-core/src/api.rs
@@ -165,9 +165,22 @@
             return Err(Error::SessionExpired);
         }
-        let result = session.call_once(with_member(request, member)?).await;
-        if result.as_ref().is_err_and(Error::is_session_lost) {
+        let result = session
+            .call_detailed_once(with_member(request, member)?)
+            .await;
+        if !session.is_logged_in() || result.as_ref().is_err_and(Error::is_session_lost) {
             self.retired.store(true, Ordering::Release);
         }
-        result
+        result.map(|reply| {
+            let Some(report) = reply.rapport_saisie else {
+                return reply.data;
+            };
+            let mut fields = match reply.data {
+                Value::Object(fields) => fields,
+                Value::Null => Default::default(),
+                data => return serde_json::json!({"data": data, "RapportSaisie": report.raw}),
+            };
+            fields.insert("RapportSaisie".into(), report.raw);
+            Value::Object(fields)
+        })
     }
 
--- a/crates/pronote-core/src/repository.rs
+++ b/crates/pronote-core/src/repository.rs
@@ -1344,5 +1344,8 @@
             Err(
                 RepositoryError::StaleSelection
-                | RepositoryError::Protocol(pronote_protocol::Error::Server { code: 22, .. }),
+                | RepositoryError::Protocol(
+                    pronote_protocol::Error::Server { code: 22, .. }
+                    | pronote_protocol::Error::StaleReferenceOnServer { .. },
+                ),
             ) => {
                 let refreshed = self.fetch_discussions(false).await?;
@@ -1494,6 +1497,8 @@
             ));
         }
-        let mut row = reference_identity(raw);
-        if row["N"].is_null() || raw["public"].is_null() || raw["genrePublic"].is_null() {
+        if reference_identity(raw)["N"].is_null()
+            || raw["public"].is_null()
+            || raw["genrePublic"].is_null()
+        {
             return Err(RepositoryError::Missing("news audience or reference"));
         }
@@ -1512,34 +1517,5 @@
             ));
         }
-        if handle.tab == 7 {
-            let mut request = api::mark_news_read(std::slice::from_ref(raw));
-            request.data["listeActualites"][0]["E"] = json!(2);
-            return self.write(request, &context).await;
-        }
-        row["E"] = json!(2);
-        row["lue"] = json!(true);
-        row["genrePublic"] = raw["genrePublic"].clone();
-        row["public"] = raw["public"].clone();
-        row["listeQuestions"] = json!(parse::list(&raw["listeQuestions"])
-            .map(|question| {
-                let question = parse::typed(question);
-                let mut edit = reference_identity(question);
-                for key in ["genreReponse", "reponse"] {
-                    if let Some(value) = question.get(key) {
-                        edit[key] = value.clone();
-                    }
-                }
-                edit
-            })
-            .collect::<Vec<_>>());
-        row["marqueLueSeulement"] = json!(true);
-        for key in ["estPublic", "supprimee", "validationDirecte"] {
-            if let Some(value) = raw.get(key) {
-                row[key] = value.clone();
-            }
-        }
-        row["saisieActualite"] = json!(false);
-        let data = json!({"genreSaisie": 0, "saisieActualite": false, "listeActualites": [row]});
-        self.write(Request::new("SaisieActualites", handle.tab, data), &context)
+        self.write(api::mark_news_read(std::slice::from_ref(raw)), &context)
             .await
     }
@@ -1614,4 +1590,5 @@
             Err(RepositoryError::Protocol(
                 error @ (pronote_protocol::Error::Transport(_)
+                | pronote_protocol::Error::WriteOutcomeUnknown { .. }
                 | pronote_protocol::Error::Crypto(_)
                 | pronote_protocol::Error::Protocol(_)
@@ -1622,4 +1599,7 @@
                 let _ = self.invalidate();
                 return Err(RepositoryError::WriteUncertain(error));
+            }
+            Err(RepositoryError::Protocol(pronote_protocol::Error::WriteCancelled { .. })) => {
+                return Err(RepositoryError::Refused("the server cancelled the write".into()));
             }
             other => other?,
--- a/crates/pronote-core/tests/writes.rs
+++ b/crates/pronote-core/tests/writes.rs
@@ -405,16 +405,13 @@
     assert_eq!(work[0]["N"], task.reference.id);
     assert_eq!(work[0]["TAFFait"], true);
-    assert_eq!(find("SaisieAccueil").onglet, Some(7));
-    let home_news = &find("SaisieAccueil").data["listeActualites"][0];
-    assert_eq!(home_news["public"], news_row()["public"]);
-    assert_eq!(
-        home_news["listeQuestions"],
-        json!([{"genreReponse": 0, "reponse": {"avecReponse": false}}])
-    );
-    assert_eq!(find("SaisieActualites").onglet, Some(8));
-    assert_eq!(
-        find("SaisieActualites").data["listeActualites"][0]["public"],
-        news_row()["public"]
-    );
+    let news_writes: Vec<_> = calls.iter().filter(|call| call.function == "SaisieActualites").collect();
+    assert_eq!(news_writes.len(), 2);
+    for write in news_writes {
+        assert_eq!(write.onglet, Some(8));
+        let row = &write.data["listeActualites"][0];
+        assert_eq!(row["public"], news_row()["public"]);
+        assert_eq!(row["marqueLueSeulement"], true);
+        assert!(row.get("listeQuestions").is_none());
+    }
     assert!(!calls.iter().any(|call| call.function == "PageMesEnfants"));
 }
--- a/crates/rustnote/src/app/live/tests.rs
+++ b/crates/rustnote/src/app/live/tests.rs
@@ -264,5 +264,5 @@
         let mut reply = json!({"id": name, "session": id, "no": no, "dataSec": {"data": payload}});
         if let Some(report) = report {
-            reply["RapportSaisie"] = report;
+            reply["dataSec"]["RapportSaisie"] = report;
         }
         MockReply::json(&reply)
@@ -270,5 +270,5 @@
 
     /// The data of the answer, the key of the next stage and an optional
-    /// refusal report at the top level of the answer.
+    /// refusal report inside the decoded dataSec object.
     fn answer(
         &self,
--- a/docs/ARCHITECTURE.md
+++ b/docs/ARCHITECTURE.md
@@ -57,6 +57,6 @@
 `Session::call(Request) -> Value` is the only data entry point. `Request`
 carries the function name, the tab number (`onglet`), the `data` payload and,
-for parent accounts, the child. The protocol retries once with a fresh login
-when the server reports an expired session.
+for parent accounts, the child. The protocol may repeat a known consultation
+with reference-free data after a fresh login. Numbered writes go out once.
 
 ### Core to UI
```

The CLI has a separate HTTP implementation. Switch it to the checked transport before relying on the protocol's redirect, body limit, and cookie policies in the CLI.

```diff
--- a/crates/pronote-cli/src/live.rs
+++ b/crates/pronote-cli/src/live.rs
@@ -1,9 +1,5 @@
-use std::{
-    sync::{Arc, RwLock},
-    time::Duration,
-};
+use std::{sync::Arc, time::Duration};
 
 use anyhow::{bail, Result};
-use async_trait::async_trait;
 use pronote_core::{
     accounts::{Account, Credential},
@@ -11,14 +7,7 @@
 };
 use pronote_protocol::{
-    discovery, transport, Error, InstanceInfo, Method, Response, Session, SessionConfig, Space,
-    Transport,
+    discovery, transport::{ReqwestTransport, ReqwestTransportBuilder}, Error, InstanceInfo,
+    Session, SessionConfig, Space, Transport,
 };
-use reqwest::{
-    cookie::{CookieStore, Jar},
-    header::HeaderValue,
-    redirect::Policy,
-    Client,
-};
-use serde_json::Value;
 use url::Url;
 
@@ -26,5 +15,5 @@
 
 pub async fn connect(account: &Account, credential: &Credential) -> Result<(SessionApi, String)> {
-    let transport: Arc<dyn Transport> = Arc::new(Http::new()?);
+    let transport: Arc<dyn Transport> = Arc::new(http()?);
     connect_with_transport(account, credential, transport).await
 }
@@ -41,24 +30,6 @@
     }
     let root = account.root_url()?;
-    let discovery_url = discovery::info_url(&root)?;
-    let response = transport
-        .request(transport::Request::get(discovery_url))
-        .await?;
-    if !(200..300).contains(&response.status) || response.final_url.origin() != root.origin() {
-        bail!(Error::Unsupported(
-            "PRONOTE mobile discovery at this address".into()
-        ));
-    }
-    let metadata: Value = serde_json::from_slice(
-        response
-            .body
-            .strip_prefix(b"\xef\xbb\xbf")
-            .unwrap_or(&response.body),
-    )?;
-    let url = mobile_page(
-        &root,
-        account.space,
-        &discovery::parse_instance_info(&metadata)?,
-    )?;
+    let metadata = discovery::instance_info(&*transport, &root).await?;
+    let url = mobile_page(&root, account.space, &metadata)?;
     let mut session = Session::open(SessionConfig {
         url,
@@ -107,97 +78,9 @@
 }
 
-#[derive(Default)]
-struct Cookies(RwLock<Jar>);
-
-impl CookieStore for Cookies {
-    fn set_cookies(&self, headers: &mut dyn Iterator<Item = &HeaderValue>, url: &Url) {
-        if let Ok(jar) = self.0.read() {
-            jar.set_cookies(headers, url);
-        }
-    }
-
-    fn cookies(&self, url: &Url) -> Option<HeaderValue> {
-        self.0.read().ok()?.cookies(url)
-    }
-}
-
-struct Http {
-    following: Client,
-    direct: Client,
-    cookies: Arc<Cookies>,
-}
-
-impl Http {
-    fn new() -> Result<Self> {
-        let cookies = Arc::new(Cookies::default());
-        let client = |policy| {
-            Client::builder()
-                .user_agent(USER_AGENT)
-                .timeout(Duration::from_secs(30))
-                .redirect(policy)
-                .cookie_provider(cookies.clone())
-                .build()
-        };
-        Ok(Self {
-            following: client(Policy::limited(10))?,
-            direct: client(Policy::none())?,
-            cookies,
-        })
-    }
-}
-
-#[async_trait]
-impl Transport for Http {
-    async fn request(&self, request: transport::Request) -> pronote_protocol::Result<Response> {
-        let client = if request.follow_redirects {
-            &self.following
-        } else {
-            &self.direct
-        };
-        let mut builder = match request.method {
-            Method::Get => client.get(request.url),
-            Method::Post => client.post(request.url).body(request.body),
-        };
-        for (name, value) in request.headers {
-            builder = builder.header(name, value);
-        }
-        let response = builder.send().await.map_err(network_error)?;
-        let status = response.status().as_u16();
-        let final_url = response.url().clone();
-        let headers = response
-            .headers()
-            .iter()
-            .filter_map(|(name, value)| {
-                Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
-            })
-            .collect();
-        let body = response.bytes().await.map_err(network_error)?.to_vec();
-        Ok(Response {
-            status,
-            headers,
-            body,
-            final_url,
-        })
-    }
-
-    fn cookie_header(&self, url: &Url) -> Option<String> {
-        self.cookies.cookies(url)?.to_str().ok().map(str::to_owned)
-    }
-
-    fn set_cookie(&self, url: &Url, name: &str, value: &str) {
-        if let Ok(jar) = self.cookies.0.read() {
-            jar.add_cookie_str(&format!("{name}={value}"), url);
-        }
-    }
-
-    fn clear_cookies(&self) {
-        if let Ok(mut jar) = self.cookies.0.write() {
-            *jar = Jar::default();
-        }
-    }
-}
-
-fn network_error(error: reqwest::Error) -> Error {
-    Error::Transport(error.without_url().to_string())
+fn http() -> Result<ReqwestTransport, Error> {
+    ReqwestTransportBuilder::new()
+        .user_agent(USER_AGENT)
+        .timeout(Some(Duration::from_secs(30)))
+        .build()
 }
 
@@ -205,11 +88,13 @@
 mod tests {
     use super::*;
+    use async_trait::async_trait;
+    use pronote_protocol::{transport, Response};
     use pronote_core::{api::PronoteApi, parse, repository::Repository};
     use pronote_store::SqliteCache;
-    use serde_json::json;
+    use serde_json::{json, Value};
     use std::sync::Mutex;
 
     struct Observed {
-        http: Http,
+        http: ReqwestTransport,
         requests: Mutex<Vec<(String, Value)>>,
     }
@@ -219,18 +104,15 @@
         let root = Url::parse("https://school.invalid/pronote/").unwrap();
         let mut document = json!({"CAS": {"actif": false}, "espaces": [
-            {"nom": "Student", "genreEspace": 6, "URL": "student-custom.html"},
-            {"nom": "Parent", "genreEspace": 7, "URL": "https://sso.invalid/start"}
+            {"nom": "Student", "genreEspace": 6, "URL": "mobile.eleve.html"},
+            {"nom": "Parent", "genreEspace": 7, "URL": "mobile.parent.html"}
         ]});
         let metadata = discovery::parse_instance_info(&document).unwrap();
         assert_eq!(
-            mobile_page(&root, Space::Student, &metadata)
-                .unwrap()
-                .as_str(),
-            "https://school.invalid/pronote/student-custom.html"
+            mobile_page(&root, Space::Student, &metadata).unwrap().as_str(),
+            "https://school.invalid/pronote/mobile.eleve.html"
         );
-        assert!(matches!(
-            mobile_page(&root, Space::Parent, &metadata),
-            Err(Error::Unsupported(_))
-        ));
+        let mut foreign = document.clone();
+        foreign["espaces"][1]["URL"] = json!("https://sso.invalid/start");
+        assert!(discovery::parse_instance_info(&foreign).is_err());
         document["CAS"]["actif"] = json!(true);
         let metadata = discovery::parse_instance_info(&document).unwrap();
@@ -279,5 +161,5 @@
         for space in [Space::Student, Space::Parent] {
             let observed = Arc::new(Observed {
-                http: Http::new().unwrap(),
+                http: http().unwrap(),
                 requests: Mutex::new(Vec::new()),
             });
```

The following dependency cleanup needs the lockfile owner. Tokio is used directly in protocol tests. The protocol crate uses neither `log` nor `env_logger`. The app and CLI still use those workspace dependencies and require Chrono's clock support.

```diff
--- a/crates/pronote-protocol/Cargo.toml
+++ b/crates/pronote-protocol/Cargo.toml
@@ -10,5 +10,4 @@
 serde = { workspace = true }
 serde_json = { workspace = true }
-tokio = { workspace = true }
 async-trait = { workspace = true }
 reqwest = { workspace = true }
@@ -24,7 +23,6 @@
 regex = { workspace = true }
 scraper = { workspace = true }
-log = { workspace = true }
 rand = { workspace = true }
 
 [dev-dependencies]
-env_logger = { workspace = true }
+tokio = { workspace = true }
--- a/Cargo.lock
+++ b/Cargo.lock
@@ -4348,7 +4348,5 @@
  "cbc",
  "chrono",
- "env_logger",
  "flate2",
- "log",
  "md-5",
  "rand 0.8.8",
```
