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
the SDK, or the one `ANDROID_NDK_HOME` names.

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
| `MainActivity.kt` | The `NativeActivity` that loads the library and shows the Slint window. It hands the link of the intent to Rust, reports look changes, asks for the camera and the right to notify, and hosts the QR scanner. |
| `BrowserActivity.kt` | The in-app browser of the ENT logins. It reports the page under the stop prefix and its cookies to Rust. |
| `SyncWorker.kt` | The periodic background sync, through WorkManager. |
| `NativeBridge.kt` | The `external` methods of `librustnote.so`. |
| `crates/rustnote/src/android.rs` | Their Rust side, and `android_main`. |
| `crates/rustnote/src/platform/android/` | The `Services` implementation over JNI: Keystore secrets, the shared cache, notifications and channels, links, the look. |
| `crates/rustnote/src/platform/sync.rs` | The background sync itself: accounts, sessions, budget, change detection and the texts of the notifications. |

The application id is `dev.appolon.rustnote`. The app keeps its data in its
private files directory: `rustnote/secrets.bin` holds the credentials, each
encrypted with an AES-256-GCM key of the Android Keystore, and
`rustnote/cache.sqlite3` is the cache. The interface and the background sync
open the same two.

### Background sync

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
touches the network at start.

To force a run on an emulator or a device:

```sh
adb shell dumpsys jobscheduler | grep -A3 dev.appolon.rustnote   # the job id
adb shell cmd jobscheduler run -f dev.appolon.rustnote <job id>
adb logcat -s rustnote:R
```

### Links

A notification opens its page through a `rustnote://<page>` link
(`home`, `timetable`, `homework`, `grades`, `skills`, `reports`,
`attendance`, `messages`, `news`, `menus`, `teachers`, `identity`,
`settings`). Rust keeps the latest link until the interface takes it with
`Services::take_deep_link()`. Other apps can open the same links, and an
unknown page is ignored.

```sh
adb shell am start -a android.intent.action.VIEW -d rustnote://grades
```

## Measure the start

The cold start is the `Displayed` line of the activity, from a stopped
process:

```sh
adb shell am force-stop dev.appolon.rustnote
adb shell am start -W -n dev.appolon.rustnote/.MainActivity | grep -E "TotalTime|WaitTime"
adb logcat -d | grep "Displayed dev.appolon.rustnote" | tail -1
```

## Continuous integration

`.github/workflows/ci.yml` runs on every push and pull request, without any
secret:

- **Format, lint and test**: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`.
- **Android debug APK (x86_64)**: `scripts/build-android.sh --debug --abi
  x86_64`, with the APK as an artifact.
