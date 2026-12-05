# Rustnote UI guide

The launcher opens the production welcome screen. The repository adapter is
not installed yet; the welcome screen offers a separate fictional demo. Set
`RUSTNOTE_START=demo` to open that dashboard directly. Set
`RUSTNOTE_MOCK=offline` to show cached demo records or `RUSTNOTE_MOCK=error` to
simulate an unavailable demo provider.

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

## Install a data provider

Pass the adapter to `app::boot_with_provider`. `accounts` identifies the roster
by stable account and child IDs. Validate those IDs again when resolving a
repository or cache prefix. For each requested key the UI reads `CacheOnly`
first, then `Normal`; manual refresh and targeted retry use `Force`. Return
permission errors separately from empty results, and attach the timestamp and
cause when falling back to an older copy.

Resolve durable write IDs to current session references just before sending.
Report a definite refusal or a confirmed commit, including a commit followed
by a cache failure. A lost send response is uncertain; the controller keeps
the draft and blocks another send in that scope for the process. Private
documents need a platform-approved `content://` URI with a read grant. The
adapter owns persistence and uses the secret store only for explicit account
remembering. `Startup` contains no password.

For a notification, serialize `NotificationTarget::page()` into
`Services::notify`'s page field. The UI decodes the platform's `rustnote://`
link, validates the roster and rights, and opens the destination while its
record loads. A missing record leaves the destination open.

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
```

The renderer writes one PNG per named state. Its default scale is 2, which
gives 824 × 1830 for a 412 × 915 window. It prepares the state with
the mock fixtures, then advances the Slint clock before taking each capture.
`home-dark` forces dark mode and `home-en` forces English. `home-es-narrow`
uses a 320 × 640 window, a long establishment name and 150% typography in Spanish.

## Adjust appearance and language

`app/theme.rs` uses `material-colors` to generate both schemes from one seed.
System mode reads dark mode and the wallpaper colour through `Services`.
Choose a preset seed in Settings to use that colour instead. Rust assigns the
active roles to `Palette` and applies the reduced-motion preference to
`Motion.reduced`. An injected production provider can persist these choices
with the non-secret startup state. The platform may call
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
