# Rustnote UI guide

The launcher reads remembered accounts through the same account manager,
secret store and SQLite cache as background sync. It restores the saved
account, child and permitted destination. Cached records for that destination
are projected before the window opens. The worker then refreshes the data.
An installation without an account opens setup.

Settings, Accounts, lists the accounts of the device with a row to remove
one. The provider takes its credential, its saved data and its session
away, and stops the periodic sync once no account is left; the scope goes
to another account or to the welcome screen.

An account the family chooses not to keep has no entry in the account
index. Its session keeps its copy of the records in memory, which serves
the pages while the instance cannot be reached. It cannot open again once
it ends: the interface then reports its records as unavailable. The
startup record keeps the account that was remembered before.

The manual setup checks the instance address and offers its spaces: those
that take a PRONOTE password for a direct student or parent sign-in, and on
Android those whose sign-in goes through the school portal. Android also
accepts a PRONOTE QR code and its four-digit confirmation code. When the
family chooses to remember the account, Rustnote saves the password or the
mobile token in the platform secret store and schedules sync. Rustnote stores
the identifier of the application in the same store: every QR enrollment,
every portal enrollment and every later sign-in by token names it. School
search is absent, and the platform supplies no location for it.

Set `RUSTNOTE_START=demo` for the fictional demo. Set `RUSTNOTE_MOCK=offline`
or `RUSTNOTE_MOCK=error` to simulate connectivity problems with those records.
On desktop, `RUSTNOTE_DEMO=1` starts the public PRONOTE demo in an isolated
in-memory store. That mode uses one read-only login per process and offers
no write.

A `rustnote://<page>` link and a notification target open their page in the
active account. The controller takes the link the platform holds every
500 ms. While no active account can take it, the controller reads the saved
accounts again before it sets the link aside, because the platform can save
an account under a running welcome screen. `app::open_page` opens a page link
on the Slint thread for a platform that pushes its links.

Nothing on the start path calls `Services::web_user_agent()`. Its first call
in a process initialises the WebView and takes up to three seconds, so it
belongs in an ENT or browser step only.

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
- `app/live` is the production provider: accounts, sign-in by address, by QR
  code and through the school portal, scoped repository reads and writes,
  report files and the startup
  record. `app/live/tests.rs` replays it over a mock transport that answers
  from the demonstration captures. `RUSTNOTE_REPLAY_TRACE=1` lists every call
  that mock answers.

## Provide live school data

Production calls `app::boot` with `app/live` as its provider. Tests can pass
a provider to `app::boot_with_provider` or a cold notification target to
`app::boot_with_target`. Every read and action carries the account ID and
child ID. The provider checks both against the roster and resolves current
session references inside that scope. The controller discards results for
a superseded scope, read key or request.

The first read of a page uses `CacheOnly`, followed by `Normal`. The initial
restored page and manual refresh use `Force`. The home timeline uses
`Repository::home`. Home also reads the attendance record: the home page
carries a few attendance events, not the record, and the line that counts
them takes the record. The timetable uses inclusive local dates and the school's
slot boundaries. If the grid cannot place every lesson, the timetable
shows a day list. The captured answer of the demonstration instance carries
no slot boundaries, so its timetable is a day list. The instance clock
advances by elapsed time and has a saved anchor for offline startup.

Theme, colour, language, sync interval, notification categories and the
remembered destination use a non-secret startup record in the cache.
The Android sync worker already posts scoped notification links. Notification
category choices are saved in the startup record; the worker does not
announce a change of a muted category.

The repository sends a selection or a change once, on the session that
supplied its references. The provider advertises the writes that command
covers: homework done and undone from the student space, news marked read,
and a new message when the account may write to teachers or to the staff.
The outcome is typed. A refusal or a blocked delivery keeps the draft of a
message. A lost response after a send leaves it uncertain and blocks another
send in that scope for the process. A failure before the write went out,
such as an instance that cannot be reached during the lookup of the
record, has a known outcome: nothing was sent, it is reported as that
failure and it blocks nothing.

A row of the homework lists names the theme of an assignment when the
instance gives one, with the subject under it. Most assignments have no
theme: their row names the subject, and the first line of the assignment
text under it, because two assignments of one subject differ only there.
The repository changes the done state of an assignment only where the official
client shows its switch: not for work handed in online, and not for a quiz
answered in PRONOTE. The assignment carries `manual_switch`. Its row shows the
state with the box dimmed and its sheet has no action. The teacher read gives
the message action to the recipients of the current session only and lists the
other staff of the school among them. A reply answers the message the instance
names in the messages of its discussion: the live provider reads them once
before it sends, on the one-shot session that sends a new message. Opening a
discussion marks it read wherever the session may read its inbox.
`DataProvider::can_reply` is true for the live provider outside the read-only
demonstration sign-in. Lesson and discussion details read through the one-shot
adapter. Report PDFs and lesson attachments open on every platform: the
download goes where `Services::cache_file_path` names, Android hands it to
other applications with `Services::open_file` and shares it with
`Services::share_file`, and a desktop opens a link to the file. After a
download opened from a record, the record offers a share action.

An instance names a survey in the news list without its questions. The
live news read asks for the detail of each survey. A survey of one
single-choice question gets the form of the interface; a free-text
question, several allowed choices or several questions stay plain content.
The answer names the question by its reference and the option by its rank,
from one as the instance numbers them. It acknowledges the survey as well,
so opening one does not ask to mark it read.
That holds for a survey the interface has no form for: the school refuses a
read state for every survey, so opening one never asks for it.

### Sign in through the school portal

An espace whose sign-in the instance delegates is offered on the screen of
the spaces with a line that says so, where the platform has the in-app
browser, Android. The same espace without a browser is not offered, and an
instance that delegates its login without publishing the token of a mobile
enrollment offers no way through the portal: the address screen then says
so and points at a QR code. `docs/ent/flows.md` describes what the
application implements.

The portal screen asks whether to remember the account, the same box as the
form for a password, and opens the school portal in the browser of the
application. The user signs in there; nothing of the portal reaches the
application but the token the web client of the instance exposes when it
is back on the espace. The screen then stays as it was, with its controls
inert and its button labelled as connecting, while the application signs in
with that token. The account that follows opens again by token, as a QR
account does.

A browser the user closed is not an error: the portal screen shows a neutral
line and opens the portal again. Every other end has its message on that
screen: the portal did not finish in time, the sign-in did not end on the
PRONOTE page of the school, the portal refused it, the school gave no token
for this application, the browser is not available on the device, or the
browser could not run the transaction. The reason of the last one goes to
the log alone. A failure stores no account.

### A sign-in is never cut

A sign-in saves its account from a thread that an aborted task does not
stop. Cutting one while it saves left the account saved and the interface
saying otherwise, and a retry then added the same account again. The worker
now runs every sign-in to its end. The interface gives up on a sign-in in
its own time, with a timer of the controller: a minute for a password or a
QR code; for a portal the window of the browser twice over and a minute
more, since a window the system creates again runs the transaction a second
time. After that its screen reports a timeout.

The reply of a sign-in nobody waits for, because the user left its screen or
because the interface reported a timeout, still counts. A success of a sign-in
that asked to remember the account is in the picker of accounts, the screen
takes back the timeout it reported, and nothing else moves. A failure reports
to nobody. A sign-in the user chose not to keep leaves nothing when nobody
waits for it.

A sign-in that remembers its account and finds one saved with the same
credential, on the same espace of the same instance, keeps that account with
the identities of its children and its history of syncs. The saves of the
sign-ins run one at a time, so a retry finds what the first sign-in saved
whichever ends first. A credential that changed belongs to a new account,
since the account index cannot replace one, and so does a new mobile token.

A dated `PageCahierDeTexte` request is answered by the demonstration
instance with the assignments still to come on its own clock, whichever
weeks were asked for. The window around the school date therefore comes
back empty there. When it holds nothing, the provider shows the assignments
of the home page and resolves a write on one of them there.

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
RUSTNOTE_LANG=fr RUSTNOTE_DEMO=1 cargo run -p rustnote -- --screenshot /tmp/rustnote-live-captures
```

The renderer writes one PNG per named state. Its default scale is 2, which
gives 824 × 1830 for a 412 × 915 window. It prepares the state with
the mock fixtures, then advances the Slint clock before taking each capture.
`home-dark` forces dark mode and `home-en` forces English. `home-es-narrow`
uses a 320 × 640 window, a long establishment name and 150% typography in Spanish.
`home-safe-area` shows the layout under a 28 px status bar and a 24 px
navigation bar.

The public demo signs in once and writes `home-live`, `timetable-live`,
`homework-live`, `grades-live`, `attendance-live`, `messages-live` and
`menus-live`, then `skills-live`, `reports-live`, `teachers-live` and
`identity-live`, each once the production controller finished loading its
page. A page the instance refuses is reported at the end and costs its own
capture only. `RUSTNOTE_LANG` chooses the language of a capture. The demo
can return empty lists for some pages.

## Adjust appearance and language

With the wallpaper colour, Android 14 and newer give every Material role
through `Services::system_colors`, so the app has the colours of the system.
Otherwise `app/theme.rs` uses `material-colors` to generate both schemes from
one seed, in Tonal Spot, the default variant of Material 3. Subject colours
come from the school. An icon without one takes the secondary container role.
System mode reads dark mode and the wallpaper colour through `Services`.
Choose a preset seed in Settings to use that colour instead. Rust assigns the
active roles to `Palette` and applies the reduced-motion preference to
`Motion.reduced`. The production provider persists these choices with the
non-secret startup state. The controller registers the look handler of
`Services` itself: a look change reapplies the theme and the safe area. The
motion setting of the system reduces the motion beside the preference of the
user, at start and in the handler of
`Services::on_motion_setting_changed`. A snackbar stays as long as
`Services::snackbar_timeout_ms` recommends, and never under eight seconds.

Slint bindings call `Tr.text`, which passes the current language to Rust.
Rust reads the same catalogue for formatted dates and totals and rebuilds
those models, including open details, when the language changes. The app
uses `pronote_i18n`'s Fluent bundles for every translation. Counts pass their
selector name and display value separately because the shared loader
currently accepts only string arguments. School records keep their original
language. Update `ui/fonts/coverage.slint` if a new language needs more glyphs
or a new type size needs bitmap coverage. The software renderer reads those
samples at build time because catalogue text is available at runtime.

## Keep clear of the system bars

On Android 15 and newer the window is edge to edge. `ui/app.slint` takes
`safe-top` and `safe-bottom` in logical pixels: the shell starts below the
first and ends above the last, and every overlay stays inside the shell.
The controller divides `Services::safe_area_top()` and
`Services::safe_area_bottom()` by the scale factor of the window at boot,
when the safe area changes and when the system look changes, since a new
display density moves that factor. The window background takes the tone of
the app bar.

## Platform and repository follow-up

- The report of a refused or blocked send travels in `RapportSaisie`.
  `SessionApi::call_once_at_generation` returns `dataSec.data` alone, and
  `Repository::write` looks for `RapportSaisie` inside that data. A report
  the instance puts beside the data is lost, and the send then counts as
  accepted. The protocol has to carry the report in `Reply`, and the adapter
  has to hand it to the repository.
- The inbox publishes `messagerieDesactivee`. The send right does not follow
  it yet; the instance refuses the send instead.
- Replies, the read state of a discussion and survey answers have replay
  tests over built captures only. The demonstration student account has
  messaging disabled and no news, so no run has sent them to an instance.
- Keep account PIN continuation and mobile token
  replacement in the account and session layers so startup and background
  sync use the same credentials. Both open the page of an account with a
  mobile token with the flag of a direct sign-in.
- The account index cannot replace the credential of a saved account. A
  sign-in that remembers its account keeps the account saved with the same
  credential, on the same espace of the same instance; with a changed
  password, or with a new mobile token from a QR code or a portal, it adds a
  second account for the same login. `AccountManager` needs a way to replace
  the credential of an account, and the interface of production a way to
  remove one.

The background sync applies the notification preferences: it reads the
categories of the startup row, and a change of a muted category is not
announced. It counts as delivered, so it does not appear when the family
enables the category again.
