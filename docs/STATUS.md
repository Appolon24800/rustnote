# Status

Updated 2026-12-05, 16:45 CET.

## Done and merged

- Wire protocol (`pronote-protocol`): protocol security pass merged (all 3
  blockers fixed, 10 of 14 majors fixed and 4 partially fixed; see
  [resolutions](reviews/protocol-security-2026-12-05-resolutions.md)).
  `transport::Request` enforces private request policies (HTTPS-only unless
  `SessionOptions::allow_insecure_http` is set, no redirects on numbered POSTs,
  bounded response and DEFLATE budgets, host-only cookies). `Error` adds typed
  `WriteOutcomeUnknown`, `WriteCancelled`, `StaleReferenceOnServer`,
  `Desynchronized`, destination and limit variants and omits untrusted HTTP
  bodies and server text from diagnostics. `Reply` exposes `rapport_saisie`,
  `Session` adds generation-bound calls and `mobile_token`, `api::answer_survey`
  targets one survey with current question references, and `api::mark_news_read`
  uses the dedicated read-state request. 136 unit tests, 1 doc test.
- Data layer (`pronote-core`): `SessionApi::call_once_at_generation` calls
  `call_detailed_once`, retires the session when logged out or lost, and merges
  `RapportSaisie`. `Repository` uses `api::mark_news_read`, maps
  `WriteOutcomeUnknown`, `MalformedReply`, `Desynchronized`, and
  `ResponseTooLarge` to `RepositoryError::WriteUncertain` (never replayed),
  maps `WriteCancelled` to `RepositoryError::Refused`, and refreshes stale
  discussions on `StaleReferenceOnServer`. Merged discussion reply, discussion
  read-state, and single-survey `answer_survey` commands (all via the one-shot
  path), special grade code localization keys, and empty numeric string
  handling. 58 tests.
- CLI (`pronote-cli`): switched to the checked `ReqwestTransport` and
  `discovery::instance_info`, and added commands for discussion reply,
  discussion read-state, and survey answers. 1 unit test, 1 ignored live test.
- Interface and live provider (`rustnote`): offers direct address + password
  and QR-code sign-in over HTTPS only (ENT stays out of the app). The live
  provider maps unknown write outcomes to `WriteOutcome::Uncertain` and
  refused, cancelled, or blocked writes to typed
  `WriteOutcome::Failed(ProviderError::Forbidden)` without inviting retries.
- Android shell: Gradle project, JNI services, background sync on the
  hardened data layer, build scripts, CI workflow.
- Non-app crates (`pronote-protocol`, `pronote-store`, `pronote-core`,
  `pronote-i18n`, `pronote-cli`): strict clippy clean, 212 tests passing
  (211 unit/integration + 1 doc test), 4 ignored. `rustnote` awaits a
  non-exhaustive match update in `crates/rustnote/src/platform/sync.rs`.

## Verified live, 2026-12-05

Against the public demonstration instance (PRONOTE 2026.2.9):

- Protocol tests: student and parent sign-in; timetable (6 and 24 lessons),
  homework (122), lesson log (449), grades (47), evaluations (20 and 22),
  attendance (7), menus, staff (12), discussions (16 for the parent's second
  child); an attachment of 147,489 bytes; keepalive and logout.
- Data layer through the CLI (post-security-merge smoke test with
  `PRONOTE_DEMO=1 PRONOTE_DEMO_STRICT_PARAMS=1`, read-only, 2 sign-ins):
  `Student: 1 home signatures verified`, `Parent: 2 home signatures verified`,
  and `ParametresUtilisateur` had no signature.
- The x86_64 debug APK builds, installs on the Android 16 emulator and shows
  the welcome screen. First frame at +2.58 s for that debug build on a
  loaded machine.

## In progress, in worktrees

- Android finish: the status-bar safe area, every service verified on the
  emulator, background sync end to end, cold-start figures of a release
  build (GLM 5.4).

## Open

- `crates/rustnote/src/platform/sync.rs` (`transient`) needs to match the new
  `pronote_protocol::Error` variants before `cargo test --workspace` and
  `cargo clippy --workspace --all-targets -- -D warnings` pass on `rustnote`.
- Headless and browser-based ENT sign-in stay out of the app for this release
  ([resolutions](reviews/protocol-security-2026-12-05-resolutions.md)); the app
  offers direct address + password and QR-code sign-in only.
- Remaining partially fixed security review items (structured error metadata,
  cookie jar SameSite/lifecycle, delegated browser callback handoff, durable
  mobile-token rotation, manifest/lockfile dependency cleanup) are tracked in
  [resolutions](reviews/protocol-security-2026-12-05-resolutions.md).
- The app bar is drawn under the status bar on Android 16.

## Not verified

- Anything on a physical device.
- Encrypted and compressed sessions, plain-HTTP instances.
- QR-code and token logins, two-factor authentication, ENT logins, on a
  real instance.
- The homework done state on the server: on the demonstration instance
  `TAFFait` stays false for every assignment tried.
