# Rustnote UI review resolutions

These are UI and provider-boundary changes. The live repository adapter and
Android device verification are separate integration work. The previous
agent's implementation is included in `96e7e59`.

| ID | State | Commit | Verification and remaining work |
| --- | --- | --- | --- |
| U01 | Fixed | `3f3b630` | The injected headless scenario switches accounts and children with overlapping reads and writes and identical record IDs. The live adapter must use stable child IDs in cache keys and validate membership. |
| U02 | Partially fixed | `96e7e59` | The injected headless scenario uses loopback HTTP and checks that a panicking provider ends the loading state and can be retried. Requests time out; the workspace release profile still aborts on panic. Blocking calls belong in the adapter's blocking worker. |
| U03 | Fixed | `ba2032d` | The injected scenario covers pending, committed and failed homework, plus an uncertain send with its draft intact and duplicate submission blocked. The live adapter must map repository outcomes and grant only wired commands. |
| U04 | Fixed | `31f8d2b` | Tests cover midnight on the instance clock, irregular boundaries, concurrent lessons and fallback without a grid. The adapter supplies the scope's clock and boundaries. |
| U05 | Partially fixed | `2b49fea` | The injected scenario keeps cached news during an offline read and retry, and distinguishes connectivity from cache age. Home reads active resources independently. Separate detail reads and a persistent cache await the adapter. |
| U06 | Fixed | `96e7e59`, `3f3b630` | The injected scenario cancels superseded scoped reads and rejects their completions. Search, connections, file requests and reads use cancellable tickets; writes retain their original scope. |
| U07 | Partially fixed | `96e7e59`, `ece945b` | The injected controller restores preferences and validates routes from provider startup state. Production defaults to the unconfigured provider pending persistent storage, remembered-account wiring and scroll restoration. |
| U08 | Fixed | `96e7e59` | The headless scenario touches the reply editor, types into it and sends an actual `Key.Back`. Verify Android IME and activity behavior on-device. |
| U09 | Partially fixed | `ece945b` | The injected scenario queues a cold target and opens a warm target. The URL test covers round-trip encoding and malformed links. WorkManager still needs the live sync and notification producer; Android delivery was not exercised. |
| U10 | Partially fixed | `96e7e59`, `ba2032d` | Scoped permissions determine tabs and writes, including recipient checks at submission. The agenda, lesson log and document inbox still need projections and data mappings. |
| U11 | Fixed | `36c723a` | The grade projection test covers special marks, fractional weights, missing statistics and chart exclusion. Per-tab periods and report dates are optional where the school does not publish them. |
| U12 | Partially fixed | `0d12a6b` | File references resolve on the worker and are tied to the open record. Live PDF and attachment retrieval and platform URI read grants remain to be wired. |
| U13 | Partially fixed | `b7f5e92` | The credential test verifies redaction. Form state is shared and the controller clears the password between steps and on submission. Real QR and ENT sign-in are unavailable until the provider supports them. |
| U14 | Partially fixed | `56b8094` | The injected scenario asserts model identity is retained for a pending homework update. Icons are cached and search and skill grouping reuse indexed input. Large projections still run on the UI thread. |
| U15 | Partially fixed | `96e7e59` | Thread rows, detail rows, attachments and discovery use `ListView`, and the grade trend is capped at 12 marks. The Home day timeline is eager, and allocation under repeated navigation still needs measurement. |
| U16 | Partially fixed | `de623fe` | The narrow Spanish capture includes 150% typography and a long school name. The period strip scrolls, and the timetable switches to the day list on narrow, short or large-text layouts. Android font scaling and insets need device verification. |
| U17 | Partially fixed | `ca1cbc7` | Modal focus is transferred to the overlay and restored to the app bar; background controls are disabled. The Android accessibility tree and TalkBack traversal need device verification. |
| U18 | Partially fixed | `96e7e59` | Details survive the reverse slide and pending destination timers are cancelled on Back. Drawer and sheet exit content, fade-through scale and a source-to-sheet transform remain open. |
| U19 | Partially fixed | `96e7e59` | System mode reads platform dark mode and wallpaper color, and startup preferences are restorable with an adapter. The platform must call the appearance hook on configuration changes and expose system reduced motion to controller timers. |
| U20 | Fixed | `96e7e59` | The Settings and demo account captures cover the visible controls. Biometric, cache clearing and notification preferences are absent; destructive account management is restricted to the demo with confirmation. |
| U21 | Partially fixed | `de623fe` | Typography and touch-target sizing use shared metrics. Full semantic type styles and M3 card variants remain open. |
| U22 | Partially fixed | `96e7e59`, `de623fe` | Home and drawer captures cover divider placement, navigation labels, destination titles and selected colors. Scroll-linked app-bar color and the compose FAB remain open. |
| U23 | Partially fixed | `96e7e59`, `b95a829` | Controls apply a single press layer and keep a keyboard-focus layer. Switch-specific feedback and in-context link hit targets remain open. |
| U24 | Fixed | `96e7e59`, `b7f5e92` | Setup and compose captures cover floating field labels and field-local errors. The full remember label toggles the checkbox. |
| U25 | Partially fixed | `96e7e59` | Sheet and loading captures cover the removal of the fake handle and a named progress node. The snackbar wraps and lasts eight seconds; actions and an accessibility-adjusted timeout remain open. |
| U26 | Partially fixed | `96e7e59` | Removed per-row entry timers and disabled authored animation durations in reduced-motion mode. A full directional easing pass and motion verification remain open. |
| U27 | Partially fixed | `2b49fea`, `96e7e59` | Status and selected row colors use paired roles and modal surfaces have their own tone. Contrast across arbitrary dynamic seeds and subject colors still needs measurement. |
| U28 | Partially fixed | `aaf33f4` | The Fluent test checks zero, one and two in all four languages and Italian absence hours. The loader still accepts string arguments, so selectors are named; native numeric arguments await the localization owner. |
| U29 | Partially fixed | `910e37a`, `96e7e59` | The headless scenario changes language while a lesson sheet is open. Date, year and 24-hour time use catalogue patterns; general locale-aware number grouping and units remain open. |
| U30 | Fixed | `910e37a`, `96e7e59` | Home, records and report captures cover specific empty states and familiar French names. The report action opens the selected publication; French production copy no longer assumes a lycée. |
| U31 | Partially fixed | `96e7e59` | The installed production controller has no capture callback; the preview uses settled fixtures without worker requests. The headless runner's FIFO queue and real sleeps are outside the assigned paths. |
| U32 | Partially fixed | `96e7e59`, `b7f5e92` | The setup and compose errors and discovery and inbox queries are separate. Shared `Entry.state` and some visual styles still use integers. |

## Integration handoff

- **Platform:** Pass the resolver's content URI to the Android `ACTION_VIEW`
  intent with `FLAG_GRANT_READ_URI_PERMISSION` (`0x0000_0001`), using the
  app's private file provider. Call `app::appearance_changed` on the Slint
  thread after a look change. Schedule notifications from the live sync job;
  pass `NotificationTarget::page()` through the existing notification link.
- **Data:** Provide a stable child resolver for `Repository::cached_only`
  and `Repository::new`, and migrate or invalidate entries previously keyed
  by child index. The UI needs per-tab periods, available destinations and
  writes, the clock and grid, resource freshness, durable file and message
  references, and a distinction between an uncertain write and a refusal.
  Supply a non-secret `Startup` store and keep secrets in the platform
  store. Do not populate a scope from unvalidated legacy cache entries.
- **Localization:** Expose numeric Fluent arguments alongside `tr_args`.
  The current app can pass named selectors without a second catalogue
  loader. The UI also needs locale-aware general number and unit formatting.
- **Integrator:** To supervise panics in release as in the tests, replace
  `panic = "abort"` with `panic = "unwind"` in the root release profile.
  In `crates/rustnote/src/preview.rs`, change the event queue from `Vec` to
  `VecDeque`, change `push`/`pop` to `push_back`/`pop_front`, and remove
  the sleeps in `advance` and `capture` now that capture setup is synchronous.
