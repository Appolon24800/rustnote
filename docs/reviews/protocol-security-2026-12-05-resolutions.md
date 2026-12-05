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
| N2 | Partially fixed | `e627143` | `reqwest_transport_builds_and_sends_its_user_agent`. The legacy session user-agent field documents the transport builder as the source. Unused dependency features and dependencies need manifest and lockfile work across the workspace. On 2026-12-05 at 20:50 the integrator removed the two dependencies nothing referenced, `log` in `pronote-protocol` and `reqwest` in `pronote-cli` (`d4fc8a8`); unused dependency features remain. |

## Verification

The supplied baseline was 120 unit tests. The final protocol run passed 136 unit tests and one doc test. The filtering rules replaced several mocks that expected insecure ENT submissions with tests for browser fallback and origin checks.

`cargo fmt --all`, `cargo clippy -p pronote-protocol --all-targets -- -D warnings`, and `cargo test -p pronote-protocol` passed. Every Cargo command used `CARGO_BUILD_JOBS=2`.

One invocation of `PRONOTE_DEMO=1 cargo test -p pronote-protocol --test demo -- --ignored --nocapture` passed both tests with two sign-ins. Both roles read school data and logged out. The student test downloaded a 147,489-byte PDF. The selected parent child's lesson log contained no attachment. The tests sent no school-data writes.

Keep headless ENT out of the app for this release. Before offering a route, verify its origin and transition allowlist, student and parent login, unknown-page fallback, the delegated PRONOTE handshake, and supported role or MFA steps with authorized accounts. A browser-based sign-in also needs a platform transaction that validates its callback and transfers the intended account's token or cookies. The demo cannot verify these paths, provider-domain cookie compatibility, encrypted/compressed modes on a live instance, or Android TLS behavior.

## Changes outside the protocol crate

The security pass left the data layer, the command-line client, the app and
the architecture page to their owners. They were adapted after the merge of
the protocol work (`8eb473e`), and `cargo test --workspace` is the check
that the whole workspace builds against the new API.

- Data layer (`crates/pronote-core`, `30d96bc`, merged in `b23a6b2`):
  `SessionApi::call_once_at_generation` calls `Session::call_detailed_once`,
  retires its session when the session is no longer logged in or is lost,
  and merges `Reply::rapport_saisie` into the returned object under
  `RapportSaisie`, so that the readers of a write report keep their shape.
  `Repository::mark_news_read` sends `api::mark_news_read`. A write that
  fails with `Transport`, `WriteOutcomeUnknown`, `MalformedReply`,
  `Desynchronized`, `ResponseTooLarge`, `Crypto`, `Protocol` or a server
  HTTP error is `RepositoryError::WriteUncertain` and is never sent again;
  `WriteCancelled` is `RepositoryError::Refused`. A stale reference on the
  server refreshes the discussions like code 22 did.
- Command-line client (`crates/pronote-cli/src/live.rs`, `30d96bc`): the
  client sends through the checked `ReqwestTransport` and reads discovery
  through `discovery::instance_info`, so the redirect, size and cookie rules
  of the protocol apply to it too.
- App (`crates/rustnote/src/app/live/mod.rs`, `30d96bc`, and a later
  correction): an unknown write outcome is `WriteOutcome::Uncertain`; a
  cancelled write and a refused destination are `Forbidden`; a device to
  register or an account to enroll again is `Unsupported`. A session the
  instance ended during the sign-in is reported as unavailable, not as an
  unsupported instance version.
- Background sync (`crates/rustnote/src/platform/sync.rs`, `a807a7a`): a
  session the instance ended, a desynchronised sequence, a stale reference
  and an unreadable reply let the next run try again without asking the user
  to sign in; a refused destination, an oversized reply, an unconfirmed
  write, a cancelled write and a device to register are failures.
- `docs/ARCHITECTURE.md`: the protocol paragraph now describes the repeat of
  a known consultation and the single sending of a write.
