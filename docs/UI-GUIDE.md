# Rustnote UI guide

Rustnote uses fictional school records by default. The welcome screen includes
a demo button. Set `RUSTNOTE_START=demo` to open the dashboard directly.
Set `RUSTNOTE_MOCK=offline` to return records with a stale timestamp or
`RUSTNOTE_MOCK=error` to make loading fail.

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
  asynchronous provider contract and resource freshness. `app/mock.rs`
  implements it with deterministic school records and a simulated delay.
- `app/mod.rs` owns navigation, settings and demo edits. A Tokio runtime
  requests records on background threads. It sends responses through
  `slint::invoke_from_event_loop` before updating the Slint models.
  The UI retains demo edits across refreshes for the life of the process.

## Add a screen

1. Add the destination and an icon to `DESTINATIONS` in
   `app/presentation.rs`. Entries after the first four appear in the drawer.
2. Add the title and any other labels to all four `main.ftl` catalogues.
3. Add a resource to the provider when the screen requires new school data.
   Map its records to a model for Slint. Use a `ListView` for scrolling lists
   that can grow with the number of records.
4. Route the screen and its actions through `Backend`. Keep navigation and
   data changes in Rust. Reuse the controls in `ui/m3/components.slint`.
5. Add a capture name in `app::preview_pages`. Use the Rust controller
   to prepare a representative state in `app::prepare_preview`.

## Capture the UI

```sh
cargo run -p rustnote -- --screenshot /tmp/rustnote-captures
RUSTNOTE_PREVIEW_SCALE=1 RUSTNOTE_PREVIEW_ONLY=home,home-dark,home-en,timetable,lesson-sheet \
  cargo run -p rustnote -- --screenshot /tmp/rustnote-captures
RUSTNOTE_LANG=it RUSTNOTE_DARK=1 RUSTNOTE_ACCENT=006a60 \
  cargo run -p rustnote -- --screenshot /tmp/rustnote-italian
```

The renderer writes one PNG per named state. Its default scale is 2, which
gives 824 × 1830 for a 412 × 915 window. It prepares the state with
the mock fixtures, then advances the Slint clock before taking each capture.
`home-dark` forces dark mode and `home-en` forces English.

## Adjust appearance and language

`app/theme.rs` uses `material-colors` to generate both schemes from one seed.
System mode reads dark mode and the wallpaper colour through `Services`.
Choose a preset seed in Settings to use that colour instead. Rust assigns the
active roles to `Palette` and applies the reduced-motion preference to
`Motion.reduced`. Preferences last until the process exits.

Slint bindings call `Tr.text`, which passes the current language to Rust.
Rust reads the same catalogue for formatted dates and totals and rebuilds
those models when the language changes. The main catalogue API is
`pronote_i18n::tr_args`. Until its Fluent loader resolves keys, the app reads
its single-line catalogue messages as a fallback. Once the loader is
available, remove that fallback and keep the same keys and arguments.
School records keep their original language. Update
`ui/fonts/coverage.slint` if a new language needs more glyphs or a new type
size needs bitmap coverage. The software renderer reads those samples at
build time because catalogue text is available at runtime.
