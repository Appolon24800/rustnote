# Building and running the Android app

Rustnote is one Rust library, `librustnote.so`, that Slint draws the whole
interface from. The Gradle project in `android/` packages it with a small
amount of Kotlin for what needs an Activity.

## What the build needs

| Tool | Version | For |
| --- | --- | --- |
| Rust | stable, with the `aarch64-linux-android` and `x86_64-linux-android` targets | the library |
| cargo-ndk | 4 | gives Cargo the compiler of the NDK |
| JDK | 17 | Gradle and the Android Gradle plugin |
| Android SDK | platform 36, build-tools 36.0.0 | the Kotlin parts |
| NDK | r30 (`30.0.16248370`) or newer | Slint's prebuilt Skia needs its C++ library |

```sh
rustup target add aarch64-linux-android x86_64-linux-android
cargo install --locked cargo-ndk
sdkmanager "platforms;android-36" "build-tools;36.0.0" "ndk;30.0.16248370"
```

Set `JAVA_HOME` and `ANDROID_HOME`. The build script takes the newest NDK of
the SDK, or the one `ANDROID_NDK_HOME` names, so a machine that sets the
variable has to name r30 or newer there. The continuous integration does:
the image of its runner points the variable at an older NDK.

## Build an APK

```sh
scripts/build-android.sh --debug --abi x86_64   # emulator
scripts/build-android.sh                        # release, arm64-v8a and x86_64
scripts/build-android.sh --apk-only             # Gradle only, libraries already built
```

The script compiles the library into `android/app/src/main/jniLibs`, runs
Gradle once without a daemon, and copies the APK and its SHA-256 to
`dist/rustnote-<version>-<variant>-<abis>.apk`. `RUSTNOTE_VERSION_CODE` sets
the version code of the APKs; the version name comes from the workspace.

Gradle stays small on purpose: `android/gradle.properties` limits its JVM to
2 GB, runs one build at a time and starts no daemon.

### Signing a release

Without a key the release APK is signed with the debug key: it installs, and
is not for distribution. Give the key through the environment
(`RUSTNOTE_KEYSTORE_FILE`, `RUSTNOTE_KEYSTORE_PASSWORD`, `RUSTNOTE_KEYSTORE_ALIAS`,
`RUSTNOTE_KEY_PASSWORD`) or through `android/keystore.properties`:

```properties
storeFile=/absolute/path/to/rustnote.jks
storePassword=...
keyAlias=rustnote
keyPassword=...
```

The key password defaults to the store password. The file is ignored by Git.

```sh
keytool -genkeypair -v -keystore rustnote.jks -alias rustnote \
  -keyalg RSA -keysize 4096 -validity 10000
```

## What runs on the device

| File | Role |
| --- | --- |
| `RustnoteApp.kt` | The application class. It gives WorkManager its configuration the day the first sync is scheduled, so that the interface starts without it. |
| `MainActivity.kt` | The `NativeActivity` that loads the library and shows the Slint window. It hands the link of the intent to Rust, reports the window insets and the look changes, asks for the camera and the right to notify, and hosts the QR scanner. |
| `BrowserActivity.kt` | The in-app browser of a sign-in through the school portal. Rust gives it one transaction as JSON: it empties the profile of the WebView, sets the cookies of the mobile enrollment, opens the espace with `fd=1`, and reads the hand-off of the web client while the address of the view is that espace and nowhere else. It reports the page and the hand-off to Rust once the cookies are gone, and keeps its toolbar and page out of the system bars and the keyboard. See [Sign in through a school portal](#sign-in-through-a-school-portal). |
| `SyncWorker.kt` | The periodic background sync, through WorkManager. |
| `NativeBridge.kt` | The `external` methods of `librustnote.so`. |
| `src/debug/` | Only in the debug build type. `DebugHost.kt` starts the service probes and pads the window for the safe area check, `NativeDebug.kt` declares their native methods, and `DebugAccountReceiver.kt` saves an account without the interface. |
| `src/release/DebugHost.kt` | The empty `DebugHost` of the release build. |
| `src/main/res/xml/file_paths.xml` | The one directory the manifest's `FileProvider` serves: the downloads of the cache. |
| `crates/rustnote/src/android.rs` | Their Rust side, and `android_main`. |
| `crates/rustnote/src/platform/android/` | The `Services` implementation over JNI: Keystore secrets, the shared cache, notifications and channels, links, the look, the safe area, files handed to other apps. `files.rs` builds the view and share intents, `motion.rs` reads the animator duration scale and the recommended timeout. |
| `crates/rustnote/src/platform/sync.rs` | The background sync itself: accounts, sessions, budget, change detection and the texts of the notifications. |
| `crates/rustnote/src/platform/portal.rs` | The portal sign-in between Rust and Kotlin: the transaction as one JSON document, and the report of the browser checked against it before the application sees it. |

The application id is `dev.appolon.rustnote`. The app keeps its data in its
private files directory: `rustnote/secrets.bin` holds the credentials, each
encrypted with an AES-256-GCM key of the Android Keystore, and
`rustnote/cache.sqlite3` is the cache. The interface and the background sync
open the same two.

## Safe area

Android 15 and newer draw every window edge to edge: the status bar and the
navigation bar are transparent and cover the top and the bottom of the
window, and nothing moves the content out of their way. `MainActivity` reads
the window insets (system bars and display cutout) and reports them to Rust,
which serves them through `Services`:

```rust
let services = platform::services();
services.safe_area_top();    // u32, physical pixels
services.safe_area_bottom(); // u32, physical pixels
services.on_safe_area_changed(handler); // SafeAreaChangeHandler, called on the UI thread
```

Both heights are `0` on other platforms, and until the activity has reported
the insets for the first time.

The interface applies them. The values are physical pixels and Slint lengths
are logical pixels, so divide them by the scale factor of the window. In
`ui/app.slint`, two properties on the root and two bindings on `shell`:

```slint
export component App inherits Window {
    // Heights from `Services::safe_area_top()` and `Services::safe_area_bottom()`,
    // in logical pixels.
    in-out property <length> safe-top: 0px;
    in-out property <length> safe-bottom: 0px;

    // ... the other properties

    shell := Rectangle {
        x: (parent.width - self.width) / 2;
        y: root.safe-top;
        height: parent.height - root.safe-top - root.safe-bottom;
```

Every overlay is inside `shell`, so the app bar, the navigation bar, the
drawer, the sheets and the snackbar stay clear of the system bars. The
window background shows behind them; give it the colour of the app bar for a
status bar of the same tone.

In Rust, at boot and in the handler:

```rust
use std::sync::Arc;
use slint::ComponentHandle;

fn apply_safe_area(ui: &App) {
    let services = platform::services();
    let scale = ui.window().scale_factor();
    ui.set_safe_top((services.safe_area_top() as f32 / scale).into());
    ui.set_safe_bottom((services.safe_area_bottom() as f32 / scale).into());
}

apply_safe_area(&ui);
let weak = ui.as_weak();
services.on_safe_area_changed(Arc::new(move || {
    if let Some(ui) = weak.upgrade() {
        apply_safe_area(&ui);
    }
}));
```

Call `apply_safe_area` from the look-change handler too: a change of the
display density changes the scale factor.

Until the interface applies this, a debug build shows the same layout with
the probe `padding`. The Rust library draws into the surface of the whole
window, so a padding of the views would move nothing: the probe makes the
window smaller than the display instead, and the system draws the bars
around it in black. The padding follows rotations and stays until the
process ends.

## Background sync

Rust schedules the worker after a successful login, through
`Services::schedule_background_sync(interval)`. The interval is at least 15
minutes, which is as often as Android runs periodic work, and the schedule
outlives the process and boots. `Services::cancel_background_sync()` stops it
when the last account is removed.

A run signs in once per saved account, refreshes the student of the account
and every child of a parent account, and posts one notification per change
since the previous run. It sends at most 40 requests per account. When the
budget stops it before every child, the next run starts with the children it
did not reach.

WorkManager starts on demand, with the first schedule: a process that only
shows the interface never opens its database, and nothing schedules work or
touches the network at start. `RustnoteApp` is what makes that possible:
WorkManager asks it for its configuration then. A periodic work runs at
once when it is scheduled, so each new interval also starts with a sync.

To force a run on an emulator or a device:

```sh
adb shell dumpsys jobscheduler | grep -A3 dev.appolon.rustnote   # the job id
adb shell cmd jobscheduler run -f dev.appolon.rustnote <job id>
adb logcat -s rustnote Rustnote:I WM-WorkerWrapper:I
```

### Add an account without the interface

A debug build has a receiver that saves an account through the same path as
a sign-in from the interface: the account manager of the data layer over the
secret store and the cache of the app. It schedules the periodic sync, whose
first run follows at once. An account that is saved already is not saved
twice, so the same command also runs the sync of that account on demand. The
release build has no such receiver.

```sh
adb shell am broadcast -n dev.appolon.rustnote/.DebugAccountReceiver \
  -a dev.appolon.rustnote.DEBUG_ACCOUNT \
  --es address https://demo.index-education.net/pronote/mobile.eleve.html \
  --es space student --es identifiant demonstration --es password <password>
adb logcat -s rustnote Rustnote:I WM-WorkerWrapper:I
```

`space` is `student` or `parent`. Grant the right to notify first, since no
window is there to ask for it: `adb shell pm grant dev.appolon.rustnote
android.permission.POST_NOTIFICATIONS`. The first run of an account saves
what the instance returns and posts nothing: later runs compare with it. To
see a notification from a change, run the probe `forget-grade` and send the
command again. Stop the periodic runs with the probe `sync-cancel` when the
account is on the demonstration instance, which limits the logins.

## Sign in through a school portal

An instance can delegate the sign-in of an espace to the portal of the
school, its ENT. The user then signs in on the pages of the portal, and the
web client of the instance, back on the espace, exposes a mobile token for
the application. `BrowserActivity` runs that enrollment in the in-app
browser. Rust gives it one transaction, `Services::open_portal`, which the
intent carries as JSON:

```json
{"cookies": [{"url": "https://host/pronote/", "name": "validationAppliMobile", "value": "...", "max_age": 300}],
 "url": "https://host/pronote/mobile.eleve.html?fd=1",
 "callback": "https://host/pronote/mobile.eleve.html",
 "timeout_ms": 320000}
```

What the browser does and never does:

- It removes every cookie of the profile and clears its storage, cache,
  form data and history before it sets the cookies of the enrollment and
  opens `url`, and again when the transaction ends. The report to Rust
  follows the removal of the cookies, with a bound of two seconds, and the
  empty jar is written to disk.
- The hand-off is read with `evaluateJavascript`, and only while the
  address of the view is `callback`: HTTPS, the same origin and the same
  path, whatever the query is. The script checks the address of its page a
  second time before it reads `window.loginState`. Nothing is exposed to
  the page with `addJavascriptInterface`.
- The page gets no file, content or camera access, no popup and no second
  window, no position, no microphone and no permission at all. It downloads
  nothing. A navigation to anything that is not HTTPS is cancelled, a
  request over plain HTTP meets an empty answer, and the sign-in ends when
  the main frame lands on plain HTTP.

The report names the page the hand-off was read on. Rust checks that page
against the callback of the transaction again (`platform::portal`), then
the provider checks the hand-off against the espace through the protocol.
Only then does the application sign in with the token, and the account
keeps that token as a QR account does.

A window the system closes for good is a sign-in the user gave up. One it
creates again, after a change the manifest does not handle, runs the
transaction over under the same request, which keeps waiting in Rust.

No ENT account was available, so the sign-in itself is verified by the
replays of the provider only. The transaction of the browser ran on the
Android 16 emulator on 2026-12-06 at 06:43 CET, through the probe below,
with the espace of the demonstration instance as page and callback: the
cookie `ielang` reached the page, which came in French; the transaction
ended by the time given and by the user with the outcome expected.

The probe runs the browser with the cookies, the page and the callback of
your choice. Quote the argument for the shell of the device, since it
contains `|` and `?`:

```sh
adb shell "am start -n dev.appolon.rustnote/.MainActivity \
  -a dev.appolon.rustnote.PROBE --es probe \
  'portal=https://school.example/pronote/mobile.eleve.html?fd=1|https://school.example/pronote/mobile.eleve.html|300|https://school.example/pronote/,ielang,1036,0'"
adb logcat -s rustnote
```

The sign-in closes itself after the seconds given. `probe portal result:`
then says how it ended: the page without its query and the names of its
cookies when a hand-off was read, or `FAILED,` and why: `closed by the user
before the callback page exposed a handoff`, `closed by the time given`,
`failed: ...` with the reason of the platform, or that the platform has no
in-app browser. A page that is not the callback gives `failed: the browser
reported a page that is not the callback`.

## Links

A notification opens its page through a `rustnote://<page>` link
(`home`, `timetable`, `homework`, `grades`, `skills`, `reports`,
`attendance`, `messages`, `news`, `menus`, `teachers`, `identity`,
`settings`). Rust keeps the latest link until the interface takes it with
`Services::take_deep_link()`. Other apps can open the same links, and an
unknown page is ignored.

```sh
adb shell am start -a android.intent.action.VIEW -d rustnote://grades
```

## Files: open and share

Lesson attachments and report PDFs are files of the app's private cache.
Another app cannot read a path there, and since Android 7 an intent cannot
carry a `file:` link. The file goes as a `content:` link of the app's
`FileProvider` (AndroidX), which the manifest declares over one directory,
named in `res/xml/file_paths.xml`: the downloads of the cache. The intent
carries a grant to read that link. The other app streams the file through
the provider and never sees the directory.

The data layer downloads into the path that `Services` names, and the
interface hands the file over from there:

```rust
let services = platform::services();
let path: std::path::PathBuf = services.cache_file_path("bulletin.pdf");
// The data layer writes the download into `path`.
let opened: Result<(), String> = services.open_file(&path, "application/pdf");
let shared: Result<(), String> = services.share_file(&path, "application/pdf");
```

| Call | What it does |
| --- | --- |
| `cache_file_path(name)` | A path under `cache/downloads/` of the app. Only the last component of `name` is kept, so that a file name from outside cannot reach another directory; a name with nothing left gives `download`. The directory is created when it is missing. |
| `open_file(path, mime_type)` | Starts `ACTION_VIEW` with the type. The system opens the app it picks for that type, or a chooser when several match. |
| `share_file(path, mime_type)` | Starts the share sheet with `ACTION_SEND`. The app the user picks receives the grant. |

An empty `mime_type` makes the system read the type from the file name.
Both calls fail when the file does not exist or is not under
`cache/downloads/`. `open_file` also fails when no installed app handles
the type: its message starts with `platform::NO_APP_FOR_FILE`. On other
platforms the path is under the temporary directory, in a directory only
the user can read, and both calls fail.

The grant covers that one file and lasts while the receiving activity is
up. The system may empty the cache for storage space, so a download is
made again when the user asks for the file and it is gone.

## Motion and snackbar timeout

Android lets a user ask for no animation: the accessibility option Remove
animations sets the three animation scales to zero, and the developer
options set each of them. Slint animates on its own and the system scales
nothing of it, so the app reads the setting and decides. In Rust, at
start and in the handler:

```rust
use std::sync::Arc;
use slint::ComponentHandle;

let services = platform::services();
// Read both and give them to the interface: `reduced` for its animations,
// `snackbar_ms` for the time a snackbar stays.
let read = || (services.reduced_motion(), services.snackbar_timeout_ms());
let weak = ui.as_weak();
services.on_motion_setting_changed(Arc::new(move || {
    if let Some(ui) = weak.upgrade() {
        let (reduced, snackbar_ms) = read();
        // Apply both to the interface, as the start of the app did.
    }
}));
```

`reduced_motion()` is `true` when the animator duration scale is zero.
Remove animations sets that scale to zero with the window and transition
scales, and the developer options set it alone. `MainActivity` watches the
setting and reports each change through
`NativeBridge.onMotionSettingChanged()`, which wakes the handler on the
Slint thread. The handler is kept for the rest of the process, and a burst
of changes wakes it once.

`snackbar_timeout_ms()` is the time the system recommends for a snackbar.
Android 10 and newer give the time the user asked for in the
accessibility settings (Time to take action), for text with a control,
through `AccessibilityManager.getRecommendedTimeoutMillis`. Without such
a request, and on older systems, it is the 4 seconds of Material Design.
The interface keeps a snackbar up for that time and never under 8
seconds, because a snackbar carries the confirmation of a write and its
action to undo or retry it.
`MainActivity` watches the two settings that hold the request as well, so
that the handler runs for them too. Their keys are hidden constants of the
SDK: a system that renames them reports no change of the timeout, and the
app reads it again at its next start.

## Service probes

A debug build starts a probe of the platform services when its main activity
is launched with the action `dev.appolon.rustnote.PROBE` and a `probe`
extra. The probe runs on a native thread and logs what came back under the
tag `rustnote`. The release build has no probe.

```sh
adb shell am start -n dev.appolon.rustnote/.MainActivity \
  -a dev.appolon.rustnote.PROBE --es probe info
adb logcat -s rustnote
```

| Probe | What the log shows |
| --- | --- |
| `info` | System locale, dark mode, accent colour, version, WebView user agent, the safe area |
| `safe-area` | Registers the handler. Each change of the insets logs both heights. |
| `padding` | Pads the window out of the system bars, as the section Safe area says |
| `look` | Registers the look handler. Each look change logs dark mode and the accent colour. |
| `secret-put`, `secret-check`, `secret-remove` | One entry of the Keystore secret store, written, read back (after a process restart, for example) and deleted |
| `cache` | Opens the cache, writes and reads an entry |
| `accounts` | The saved accounts, whether each credential reads back, and whether its comparison is saved |
| `notify=<page>`, `notify=scoped` | Posts a notification `7101` that opens a page, or `7102` with the typed target the background sync uses |
| `badge=<count>` | Sends the badge broadcast |
| `open-url=<url>` | Opens the link in another app |
| `share=<text>` | Opens the share sheet |
| `files` | Writes `probe.pdf` and `probe.txt` where the downloads go, through `cache_file_path` |
| `open-file=<name>\|<mime type>`, `share-file=<name>\|<mime type>` | Opens one of them in another app, or the share sheet with it. An empty type lets the system read it from the file name. The log says why it failed when the file is missing, outside `cache/downloads/`, or of a type that no app opens. |
| `motion` | Registers the handler and logs reduced motion and the snackbar timeout. Each change of the animator duration scale or of the accessibility timeout logs both again. |
| `portal=<page>\|<callback>\|<seconds>\|<cookie>...` | Runs a portal sign-in in the in-app browser, as the application does for an ENT. A cookie is `<url>,<name>,<value>,<seconds>`, and `0` seconds keeps it for the session. When the browser closes: the page without its query, the names of its cookies and the shape of its hand-off, or why it ended. Never a value. See [Sign in through a school portal](#sign-in-through-a-school-portal). |
| `scan` | Starts the QR scanner. When it closes, the text or why not. |
| `deep-link` | The link that waits for the interface. The launch intent can carry it: `-d rustnote://grades` |
| `forget-grade` | Takes one grade out of the saved comparison of the first student account. The next sync reports it as new. |
| `sync-run` | Runs one background sync now and logs its report |
| `sync-schedule=<minutes>`, `sync-cancel` | Schedules or cancels the periodic sync |

## Measure the start

The cold start is the `Displayed` line of the activity, from a stopped
process. Measure a release build, after one launch that let the system
optimise the new install, and take the figure of each of three launches:

```sh
adb shell am force-stop dev.appolon.rustnote
adb shell am start -W -n dev.appolon.rustnote/.MainActivity | grep -E "TotalTime|WaitTime"
adb logcat -d | grep "Displayed dev.appolon.rustnote" | tail -1
```

Nothing of the platform runs at start besides loading the library, the
`attach` call that gives Rust the application context, and the listeners
for the window insets and for the animator duration scale. WorkManager opens with the first schedule, the WebView
provider with the first portal sign-in, and the notifications with the first
notification. The file provider is installed at start like every provider
of the manifest, and reads the directory it serves with the first file
handed over. A release build compiles the probes out and ships no debug
class.

## Continuous integration

`.github/workflows/ci.yml` runs on every push and pull request. These two jobs
need no secret:

- **Format, lint and test**: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`.
- **Android debug APK (x86_64)**: `scripts/build-android.sh --debug --abi
  x86_64`, with the APK as an artifact, then the release variant compiled
  with the same library, which checks the source sets of that build type.

On `main`, a version of `Cargo.toml` that has no GitHub release yet is also
built for both ABIs, signed and published, once both jobs above pass. To
release, in one push:

1. Raise `version` in `Cargo.toml` (and `Cargo.lock`).
2. Raise the default `versionCode` in `android/app/build.gradle.kts`.
3. Write the notes in `docs/releases/<version>.md`.

The run stops when the notes are missing, the certificate is not the release
one, or the version code does not grow. The key is in the repository secrets
`RUSTNOTE_KEYSTORE_BASE64`, `RUSTNOTE_KEYSTORE_PASSWORD` and
`RUSTNOTE_KEY_PASSWORD`.
