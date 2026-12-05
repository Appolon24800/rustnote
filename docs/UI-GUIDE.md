# Rustnote UI guide

The launcher reads remembered accounts through the same account manager,
secret store and SQLite cache as background sync. It restores the saved
account, child and permitted destination. Cached records for that destination
are projected before the window opens. The worker then refreshes the data.
An installation without an account opens setup.

The manual setup checks the instance address for direct student and parent
sign-in. Android also accepts a PRONOTE QR code and its four-digit confirmation
code. When the family chooses to remember the account, Rustnote saves the
password or mobile token in the platform secret store and schedules sync.
Rustnote stores the QR application UUID in the same store. ENT sign-in and
school search are absent. The platform currently supplies no location for
school search.

Set `RUSTNOTE_START=demo` for the fictional demo. Set `RUSTNOTE_MOCK=offline`
or `RUSTNOTE_MOCK=error` to simulate connectivity problems with those records.
On desktop, `RUSTNOTE_DEMO=1` starts the public PRONOTE demo in an isolated
in-memory store. That mode uses one read-only login per process.

## Structure

- `ui/app.slint` defines the app bar, bottom navigation, drawer, sheet and
  shared loading and error messages.
- `ui/m3/tokens.slint` defines Material 3 values. The shared controls in
  `ui/m3/components.slint` use the tokens, including focus and press feedback.
- `ui/screens/` contains the home timeline, timetable, school record lists,
  setup and compose forms, and detail layouts.
- `ui/viewmodels.slint` defines the view models and callbacks. Rust maps dates,
  totals and record states to display values in `app/presentation.rs`.
- `app/model.rs` contains school records. `app/provider.rs` defines the
  asynchronous provider contract, including scoped reads, writes, files and
  non-secret startup state. `app/mock.rs` supplies the fictional demo.
- `app/mod.rs` and `app/actions.rs` own the active account and child, routes
  and forms. A scope change clears records and overlays and cancels outstanding
  reads. A detached write can finish in its original scope but its result
  cannot populate another child's view.
- `app/worker.rs` runs provider calls on a Tokio runtime with networking
  enabled. It supervises each call and posts its result through
  `slint::invoke_from_event_loop`. Synchronous store and file operations
  belong on a blocking worker inside the provider.
- `app/timetable.rs` projects the school's slot boundaries and separate lanes
  for concurrent lessons. Supply the instance clock from `SchoolClock` and
  leave unusable slot data empty to select the day list.

## Provide live school data

Production calls `app::boot` with `app/live` as its provider. Tests can pass
a provider to `app::boot_with_provider` or a cold notification target to
`app::boot_with_target`. Every read and action carries the account ID and
child ID. The provider checks both against the roster and resolves current
session references inside that scope. The controller discards results for
a superseded scope, read key or request.

The first read of a page uses `CacheOnly`, followed by `Normal`. The initial
restored page and manual refresh use `Force`. The home timeline uses
`Repository::home`. The timetable uses inclusive local dates and the school's
slot boundaries. If the grid cannot place every lesson, the timetable
shows a day list. The instance clock advances by elapsed time and has a saved
anchor for offline startup.

Theme, colour, language, sync interval, notification categories and the
remembered destination use a non-secret startup record in the cache.
The Android sync worker already posts scoped notification links. Notification
category choices are saved for the worker to consume.

Current-session actions need the repository's one-shot session methods.
The interface disables homework changes, marking news or messages read,
poll responses, and sending or replying to messages. Lesson and discussion
details use the one-shot adapter when it is present. Older builds can show
the timetable and discussion summaries. Report PDFs can open on desktop. Published attachment downloads and Android file opening need
the repository's attachment resolver and a private Android file provider.

## Add a screen

1. Add the destination and an icon to `DESTINATIONS` in
   `app/presentation.rs`. Entries after the first four appear in the drawer.
2. Add the title and any other labels to all four `main.ftl` catalogues.
3. Add a resource to the provider when the screen requires new school data.
   Map its records to a model for Slint. Use a `ListView` for scrolling lists
   that can grow with the number of records.
4. Route the screen and its actions through `Backend`. Project access from
   the active scope and check permissions again in the callback. Keep navigation and
   data changes in Rust. Reuse the controls in `ui/m3/components.slint`.
5. Add a capture name in `app::preview_pages`. Use the Rust controller
   to prepare a representative state in `app::prepare_preview`.

## Capture the UI

```sh
cargo run -p rustnote -- --screenshot /tmp/rustnote-captures
RUSTNOTE_PREVIEW_SCALE=1 RUSTNOTE_PREVIEW_ONLY=home,home-dark,home-en,home-es-narrow,timetable,lesson-sheet \
  cargo run -p rustnote -- --screenshot /tmp/rustnote-captures
RUSTNOTE_LANG=it RUSTNOTE_DARK=1 RUSTNOTE_ACCENT=006a60 \
  cargo run -p rustnote -- --screenshot /tmp/rustnote-italian
RUSTNOTE_DEMO=1 cargo run -p rustnote -- --screenshot /tmp/rustnote-live-captures
```

The renderer writes one PNG per named state. Its default scale is 2, which
gives 824 × 1830 for a 412 × 915 window. It prepares the state with
the mock fixtures, then advances the Slint clock before taking each capture.
`home-dark` forces dark mode and `home-en` forces English. `home-es-narrow`
uses a 320 × 640 window, a long establishment name and 150% typography in Spanish.
The public demo writes `home-live`, `timetable-live`, `homework-live`,
`grades-live`, `attendance-live`, `messages-live` and `menus-live` after
the production controller finishes loading each page. The demo can return
empty lists for some pages.

## Adjust appearance and language

`app/theme.rs` uses `material-colors` to generate both schemes from one seed.
System mode reads dark mode and the wallpaper colour through `Services`.
Choose a preset seed in Settings to use that colour instead. Rust assigns the
active roles to `Palette` and applies the reduced-motion preference to
`Motion.reduced`. The production provider persists these choices with the non-secret startup
state. The platform may call
`app::appearance_changed` when the system appearance changes.

Slint bindings call `Tr.text`, which passes the current language to Rust.
Rust reads the same catalogue for formatted dates and totals and rebuilds
those models, including open details, when the language changes. The app
uses `pronote_i18n`'s Fluent bundles for every translation. Counts pass their
selector name and display value separately because the shared loader
currently accepts only string arguments. School records keep their original language. Update
`ui/fonts/coverage.slint` if a new language needs more glyphs or a new type
size needs bitmap coverage. The software renderer reads those samples at
build time because catalogue text is available at runtime.

## Platform and repository follow-up

The session adapter in `pronote-core` still needs the protocol's one-shot
calls and top-level write report. Its attachment hook must use
`Session::attachment_url` and `Session::download` with the same session and
generation. When those methods are ready, update the matching availability
constants in `app/live/mod.rs`. Discussion replies, read acknowledgements
and survey votes need their own repository commands.

To apply notification preferences, read the startup row in the sync worker.
A deliberately muted change should be acknowledged so it does not appear
when the family enables the category again.

```diff
--- a/crates/rustnote/src/platform/sync.rs
+++ b/crates/rustnote/src/platform/sync.rs
@@
     let scope = school_scope(account);
+    let enabled = stores.cache.get("ui/startup-v1")
+        .and_then(|(raw, _)| {
+            serde_json::from_str::<crate::app::provider::Startup>(&raw).ok()
+        })
+        .and_then(|startup| startup.notification_categories);
     let mut delivered = Vec::new();
     for pending in &result.pending {
-        match stores
-            .services
-            .notify(describe(pending, &scope, child_name))
-        {
+        let notification = describe(pending, &scope, child_name);
+        if enabled.as_ref().is_some_and(|categories| {
+            !categories.contains(notification.channel.id())
+        }) {
+            delivered.push(pending.id.clone());
+            continue;
+        }
+        match stores.services.notify(notification) {
```

Android needs a service that writes an authenticated download to the app's
private cache and returns a FileProvider URI. Opening or sharing that URI
requires a MIME type and a temporary read grant. The controller already
accepts a content URI. Keep account PIN continuation and mobile token
replacement in the account and session layers so startup and background
sync use the same credentials. The worker also needs the explicit PRONOTE
sign-in page option when restoring a QR account on a delegated instance.
