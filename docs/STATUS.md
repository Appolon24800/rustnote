# Status

Updated 2026-12-05, 08:50 CET.

## Done and merged

- Wire protocol: sessions, password login for the student and parent
  spaces, parent member selection, crypto, transports, discovery, request
  builders, attachment URLs, one-shot calls. 120 unit tests, 1 doc test.
- Data layer: models, parsing, HTML to blocks, SQLite cache, accounts with
  a durable child identity, repository per account, change detection, typed
  write outcomes. 45 tests.
- Interface: every screen, light and dark Material You themes, four
  catalogues, scoped account and child switching, supervised requests, a
  school clock and grid. 21 tests.
- Android shell: Gradle project, JNI services, background sync on the
  hardened data layer, build scripts, CI workflow.
- Workspace: strict clippy clean, 204 tests passing, 5 ignored (live tests
  and the catalogue parity test).

## Verified live, 2026-12-05

Against the public demonstration instance (PRONOTE 2026.2.9):

- Protocol tests: student and parent sign-in; timetable (6 and 24 lessons),
  homework (122), lesson log (449), grades (47), evaluations (20 and 22),
  attendance (7), menus, staff (12), discussions (16 for the parent's second
  child); an attachment of 147,489 bytes; keepalive and logout.
- Data layer through the CLI: the selected child's exact reference in the
  signature of every child-scoped request, and `ParametresUtilisateur` with
  neither signature nor data.
- The x86_64 debug APK builds, installs on the Android 16 emulator and shows
  the welcome screen. First frame at +2.58 s for that debug build on a
  loaded machine.

## In progress, in worktrees

- Live wiring: a provider over the data layer for every screen, the
  production start with saved accounts, address and QR sign-in, writes,
  persisted settings, routes (GPT 6.2 Sol).
- Android finish: the status-bar safe area, every service verified on the
  emulator, background sync end to end, cold-start figures of a release
  build (GLM 5.4).

## Open

- Protocol security review: 3 blockers, 14 majors
  ([review](reviews/protocol-security-2026-12-05.md)). Headless ENT login
  stays out of the app until they are fixed.
- The app bar is drawn under the status bar on Android 16.

## Not verified

- Anything on a physical device.
- Encrypted and compressed sessions, plain-HTTP instances.
- QR-code and token logins, two-factor authentication, ENT logins, on a
  real instance.
- The homework done state on the server: on the demonstration instance
  `TAFFait` stays false for every assignment tried.
