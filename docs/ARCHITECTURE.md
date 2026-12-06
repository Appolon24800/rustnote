# Architecture

## Goals

- A day-to-day usable PRONOTE client for students and parents on Android.
- Cold start under 2 seconds on a mid-range phone, with cached data on the
  first frame.
- Material 3 with Material You (wallpaper) colour, light and dark, with motion.
- The four interface languages of the official client: French, Italian,
  English, Spanish.
- Everything the official mobile client reads, as far as the instance allows
  the account to see it.

## Non-goals

- Spaces other than élève and parent: professor, direction, vie scolaire.
- Push through Index Éducation's Firebase project. Their servers only deliver
  to devices registered with their app. Rustnote polls in the background and
  posts local notifications.

## Crates

Dependencies point downwards.

```
crates/rustnote            UI glue, platform services, headless preview
  ├─ pronote-core          models, parsing, accounts, repository, sync
  │    ├─ pronote-protocol wire protocol: Session, requests, ENT logins
  │    └─ pronote-store    SecretStore, Cache traits
  └─ pronote-i18n          Fluent catalogues
```

| Crate | Owns | Must not |
| --- | --- | --- |
| `pronote-protocol` | HTTP, cookies, crypto, request numbering, login, the mobile enrollment of a delegated espace, request payloads | Know about lessons or grades |
| `pronote-core` | Domain types, `Value` to model parsing, accounts, cache orchestration, change detection | Touch Slint or the OS |
| `pronote-store` | `SecretStore`, `Cache` traits and the SQLite cache | Hold business logic |
| `pronote-i18n` | Catalogues, locale choice, server LCID | Depend on Slint |
| `rustnote` | Slint wiring, `Services` implementations, Android entry | Contain parsing logic |

## Data flow

1. `android_main` calls `slint::android::init`, builds the window and runs
   `app::boot`.
2. `boot` installs platform services, applies the theme and the locale, then
   reads the cache. The first frame shows cached data or an empty state.
3. A Tokio runtime on a background thread runs the repository: cache first,
   then network, then cache update. Results cross to the UI thread with
   `slint::invoke_from_event_loop` and replace Slint models in one step.
4. A periodic job refreshes in the background, compares with the previous
   state and posts notifications through `Services::notify`.

## Contracts

### Protocol to core

`Session::call(Request) -> Value` is the only data entry point. `Request`
carries the function name, the tab number (`onglet`), the `data` payload and,
for parent accounts, the child. The protocol may repeat a known consultation
with reference-free data after a fresh login. Numbered writes go out once:
a write whose reply cannot be read fails with `WriteOutcomeUnknown`, and
the data layer reports it as `RepositoryError::WriteUncertain`.

### Core to UI

Defined in wave 2 in `pronote-core::repository`. The UI codes against the
repository through an async trait so that screens can be developed and
captured against a mock.

### UI to OS

`rustnote::platform::Services` is the only OS surface: secret store,
notifications, URLs, share sheet, badge, accent colour, dark mode, locale,
and the in-app browser of a sign-in through a school portal.
Android implements it over JNI; desktop implementations are development aids.

### Slint to Rust

`ui/app.slint` exports the `Backend` global with callbacks. Each screen owns a
store global with `loading`, `error` and model properties. Rust sets data;
Slint never computes business values. Strings come from `pronote-i18n` through
a `lang` property so bindings re-evaluate on language change.

## The portal of a school

An instance can delegate the sign-in of an espace to the portal of the
school. The application signs in there with the mobile enrollment of the
official client and with nothing else: no password of the portal reaches
Rust, and the headless ENT adapters of the protocol stay out of the app.
Three layers share the work, and each checks the one below.

- `pronote-protocol::ent::MobileEnrollment` names the three cookies of the
  enrollment on the instance root, the espace opened with `fd=1`, and reads
  the hand-off of the web client strictly: only from the espace, with
  `status: 0` and a login and a token. It never talks to a network or to a
  browser.
- `rustnote::platform::Services::open_portal` hands one `PortalSignIn` to
  the platform and answers with a `PortalSession` or a `PortalFailure`.
  The transaction is checked before the platform gets it, and the report of
  the platform is checked against it before the application sees it. A
  platform without a browser answers `Unavailable` at once.
- `BrowserActivity` on Android runs the transaction in a WebView whose
  profile is empty before and after, reads the hand-off only while the
  address of the view is the espace, gives the page no permission and no
  access, and loads nothing that is not HTTPS.

The provider of the application (`app/live`) then signs in with the token
of the hand-off, `Credentials::MobileToken`, and the account keeps it as a
QR account does. A hand-off that is not the espace, a refusal, a missing
token, a browser closed, a timeout and a browser that cannot run the
transaction are outcomes of their own, and none of them stores an account.
No token, cookie or hand-off reaches a log, an error or a `Debug` output.

## Threading

- UI thread: Slint event loop. All widget access.
- Runtime thread: Tokio multi-thread runtime, network and storage only.
- JNI: the Java VM is attached on the calling thread. Calls are short.
- A portal sign-in waits on a runtime thread while `BrowserActivity` reports
  from the UI thread. A sign-in is never cut: it runs to its end even after
  the interface gave up on it, because it saves its account from a thread
  that an aborted task does not stop.

## Theming

`ui/m3/tokens.slint` holds the Material 3 colour roles, type scale, shape,
spacing and motion durations. Rust assigns every colour role from one scheme:
the system accent on Android 12 and newer, otherwise a scheme generated from a
seed colour. Dark mode switches the role set without touching components.

## Startup budget

| Step | Target |
| --- | --- |
| Process start to `android_main` | 150 ms |
| Slint init and first layout | 350 ms |
| Cache read (SQLite, warm) | 80 ms |
| First frame with content | under 1 s |

Rules that keep it there: no network on the start path, lazy creation of
screens, one SQLite connection opened once, images decoded off the UI thread.

## Source of protocol knowledge

`docs/api` describes the protocol. It was established from the official
client's behaviour on the public demonstration instance and from the
open-source pronotepy notes. The reference material itself is not part of this
repository. See `docs/AGENTS.md` for the rule on copying.
