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

## Live wiring handoff

Implement `LiveProvider` against `crates/rustnote/src/app/provider.rs` and pass
an `Arc<dyn DataProvider>` to `app::boot_with_provider` in the launcher.
`app::boot_with_target` takes the same provider and an optional parsed cold
notification. The provider owns repository and session selection. Its methods
return `Request<'_, T>`, a boxed `Send` future whose error is `ProviderError`.
The worker runs Tokio with I/O enabled. Put synchronous SQLite, keystore and
file operations on a blocking worker, and make any operation that can outlive
cancellation safe to finish in the original scope. The controller gives a
request 20 seconds and checks the result on the Slint event thread.

### Restore and read school records

- Implement `accounts()` and `startup()` so both can finish from local storage.
  The controller restores the roster before it requests school records.
  `accounts()` returns `Resource<Vec<ClientInfo>>` with stable `ClientInfo.id`
  and `Student.id` values, current membership and per-child `Capabilities`.
  `startup()` and `save_startup(Startup)` store the last remembered scope,
  route, period IDs, timetable settings, list offset, language and appearance.
  Save atomically. Temporary accounts and secrets stay out of `Startup`.
- Resolve every `Scope { account, child }` against the current roster before
  opening a repository or reading its cache. Use durable child IDs to partition
  storage. `Repository::cached_only` currently partitions parents by child
  index. Core needs a stable child cache key and must reject or invalidate
  legacy entries where the account and child cannot be established. Resolve
  the active wire child separately for each authenticated session.
- Implement `read(scope, key, mode)` with the matching `SchoolResource` for
  each `ReadKey`. `CacheOnly` uses local data and returns `CacheMiss` if absent.
  `Normal` uses the repository policy and `Force` calls the `refresh_*` method.
  Return an empty collection for a successful empty response. Use `Forbidden`
  for denied access, `Unsupported` for missing capabilities, and `Offline`
  when the network is unavailable. Use `Freshness::Cached { fetched_at }` for a
  stored copy or `Freshness::Stale { fetched_at, cause }` after a failed refresh.
  Use `Freshness::Fresh` for a confirmed current response.
- `Timetable` calls `timetable_range(first, last)` with inclusive school dates.
  Preserve local start and end times and usable slot boundaries. Update
  `school_now(scope)` from `SchoolClock::from_instance` or a stored school-local
  clock anchor. Its synchronous accessor must return without I/O.
  For `Homework { today }`, map the days shown by Home and the homework tab to
  a window that includes overdue work. `Periods(tab)` supplies the IDs, dates,
  label and published current-period flag for grades, skills and reports.
  Map `Grades`, `Skills` and `Reports` to `grades`, `evaluations` and
  `report_card`. `Grades(None)` returns dated data for the recent marks on Home.
  Preserve missing marks, scales and class statistics as optional values.
- Map `Attendance`, `Messages`, `News`, `Menus(date)` and `Teachers` to the
  corresponding scoped repository reads. Expose `agenda` and `lesson-log`
  only with the `Agenda { first, last }` and `LessonLog { first, last }` reads
  wired. Convert the agenda Monday through `pronote_core::repository::school_week`.
  Expose `documents` only when `Documents` returns `Vec<SchoolDocument>` with
  durable record IDs and attachments for that child.
- Opt in with `reads_detail(DetailResource)` for detail loaded separately.
  `Detail(Lesson(id))` returns `LessonContent`, using the timetable lesson's
  current log reference with `lesson_content`. `Detail(Discussion(id))` returns
  a complete `Discussion`, using `messages` with the current discussion
  reference. `Detail(Report(period_id))` returns the complete `Report` for that
  published period. The returned ID must match the request. The controller keeps
  the parent list visible during the independent cache-first detail read and
  retries the failed detail with `Force`.

The controller keeps at most one read ticket per active `ReadKey`, including
its dates, period or detail ID. It captures the current scope generation and
issues a separate request ID for each ticket. Leaving a route, closing a
detail, changing an argument, replacing a ticket or switching scope cancels
work that the new view no longer needs. Completion must match both the active
scope generation and the current ticket. The provider must still isolate its
cache and resolve every ID inside the request's captured scope. The UI can
cache access rights for display, so the provider must check current authority
before contacting the server for a write or private file.

### Write, sign in and open files

- Implement `write(scope, mutation)` for the `WriteKind` values the child's
  capability set advertises. `Mutation` carries durable homework, discussion,
  announcement, survey or recipient IDs. Resolve homework with
  `set_homework_done`, announcements with `mark_news_read` and messages with
  `send_message` after looking up their current-session references. Advertise
  `ReadThread` and `Vote` once there are confirmed repository commands for
  those writes. `MessageTarget::Reply` is a discussion ID and
  `MessageTarget::Recipient` is an authorized recipient ID. The teacher read
  must only set `can_message` for valid recipients in that scope.
- Return `Committed { thread }` after server acknowledgement, with a durable
  thread ID if the response establishes it. Map `RepositoryError::WriteCommitted`
  to `CommittedCacheFailed { thread }`. Use `Failed(ProviderError)` for a known
  refusal or a failure before submission. For a lost response after possible
  submission, return `Uncertain`. The controller refreshes applicable reads,
  keeps the draft on failure or uncertainty while the editor is open, and
  blocks a second send in that scope for the process after an uncertain send.
  Leaving the route or switching scope detaches the write completion from the
  old view. Never automatically repeat a potentially committed write.
- Turn on `can_connect()` and `can_discover()` with corresponding implementations
  of `connect(Credentials)` and `establishments()`. Credentials include the
  chosen space and remember flag. `connect` returns a validated `ClientInfo`;
  use the platform secret store only when the user requests remembering the
  account. The provider enforces the protocol's transport policy for the
  requested address and any discovery or login redirect. QR and ENT need a
  provider that can complete typed token or delegated login and handle
  cancellation through `Services::scan_qr_code` or `open_in_app_browser`.
- Implement `file(scope, FileRequest::Attachment(id) | FileRequest::Report(period))`
  with authenticated retrieval and a private-file URI. Use `report_pdf` for
  reports. `OpenFile::ContentUri` must point to a platform-owned content provider
  that can grant the receiver access. The controller drops the ticket when the
  source record closes and only calls `Services::open_url` on the event thread
  for a matching completion. On Android, the opener must set
  `FLAG_GRANT_READ_URI_PERMISSION` and specify the MIME type. External HTTPS
  links take the URL action. A system share action needs an equivalent URI grant
  on `ACTION_SEND` and a platform service for sharing a private file.

### Deliver notifications, appearance changes and Back

- WorkManager refreshes remembered accounts through the same provider and
  derives notifications from confirmed new or changed records. Set
  `Services::notify`'s page field from `NotificationTarget { scope, route }.page()`.
  Android prepends `rustnote://` and queues both the launch intent and
  `onNewIntent` URL for `Services::take_deep_link()`. Alternatively decode with
  `NotificationTarget::from_link` and call `app::deliver_notification` on the
  Slint thread. The controller validates membership and destination permission,
  switches scope if needed, waits for the destination read, and leaves the
  destination visible if its record is gone. Add a timetable date to lesson
  notifications so the controller can request the correct week.
- After startup and on system changes, call `app::appearance_changed` for
  dark mode and wallpaper accent and `app::accessibility_changed` with system
  reduced motion and Android's recommended snackbar timeout in milliseconds.
  Both run on the Slint thread. The platform supplies insets and font scaling
  through Slint's window metrics. Verify those metrics and the accessibility
  tree on Android.
- Deliver Back after Android's input method gets first chance to close. When
  Slint receives `Key.Back`, the root forwards it to `Backend.back()`. If the
  host forwards Back directly, call `ui.global::<Backend>().invoke_back()` on
  the Slint thread. `true` means the controller closed the top overlay, stepped
  through setup, discarded compose or restored its source thread, closed the
  detail, or popped a destination. `false` at an app root lets Android perform
  its normal Back action. Avoid delivering the same Back through both paths.
