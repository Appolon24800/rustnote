# Status

Updated 2026-12-05, 17:10 CET.

## Done and merged

- Wire protocol (`pronote-protocol`): sessions, password login for the
  student and parent spaces, parent member selection, crypto, a checked
  transport, discovery, request builders, attachment URLs, one-shot calls.
  The security pass is merged: all 3 blockers are fixed, 10 of 14 majors
  are fixed and 4 partially
  ([resolutions](reviews/protocol-security-2026-12-05-resolutions.md)).
  Credentials go only to an explicitly chosen HTTPS provider, numbered
  writes go out once and are never replayed, every reply is bounded, and
  `Error` omits server text and bodies from its diagnostics. 136 unit
  tests, 1 doc test.
- Data layer (`pronote-core`): models, parsing, HTML to blocks, SQLite
  cache, accounts with a durable child identity, repository per account,
  change detection, typed write outcomes. A write with no confirmed
  outcome is `WriteUncertain` and is never sent again. Commands for
  homework done, news read, discussion reply, discussion read state,
  survey answers and messages. 58 tests.
- Command-line client (`pronote-cli`): the same stack for integration
  tests, over the checked transport, with commands for every write.
- Interface (`rustnote`): every screen, light and dark Material You
  themes, four catalogues, scoped account and child switching, a provider
  over the data layer, the production start with saved accounts, address
  and QR sign-in over HTTPS. Homework in date order, one page title,
  special grades named in the language of the interface. 27 tests,
  including a replay of sign-in, writes, QR enrollment, token restore and
  routes over the demonstration captures.
- Android shell: Gradle project, JNI services (Keystore secrets,
  notifications and channels, links, the look, the safe area), background
  sync with a request budget, files handed to other apps through a
  `FileProvider`, the animator scale and the accessibility timeout read on
  Android. Build scripts, CI workflow.
- Workspace: strict clippy clean, 239 tests passing, 6 ignored (the live
  tests against the demonstration instance and the catalogue parity
  test).

## Verified live, 2026-12-05

Against the public demonstration instance (PRONOTE 2026.2.9), read-only:

- Protocol tests: student and parent sign-in; timetable (6 and 24
  lessons), homework (122), lesson log (449), grades (47), evaluations (20
  and 22), attendance (7), menus, staff (12), discussions (16 for the
  parent's second child); an attachment of 147,489 bytes; keepalive and
  logout.
- Data layer through the CLI: the selected child's exact reference in the
  signature of every child-scoped request, and `ParametresUtilisateur`
  with neither signature nor data.
- The release APK (arm64-v8a and x86_64, debug key) runs on the Android 16
  emulator with the demonstration account and shows real home, timetable,
  homework, grades and a lesson sheet in French. Cold start 285 to 451 ms
  on the emulator.

## In progress, in worktrees

- Interface wiring of the new platform services: the system motion
  setting, the snackbar timeout, and opening and sharing a downloaded
  attachment or report on Android.

## Open

- Headless and browser-based ENT sign-in stay out of the app for this
  release ([resolutions](reviews/protocol-security-2026-12-05-resolutions.md)).
- The interface's live layer sends homework done, news read and new
  messages. Discussion replies, discussion read state and survey answers
  exist in the data layer and still need their actions in the live layer.
- The remaining partially fixed security review items (structured error
  metadata, cookie jar SameSite behaviour, delegated browser callback
  handoff, durable mobile-token rotation, manifest and lockfile dependency
  cleanup) are tracked in
  [resolutions](reviews/protocol-security-2026-12-05-resolutions.md).
- An instance without encryption is refused. The sign-in screen says so.

## Not verified

- Anything on a physical device.
- Encrypted and compressed sessions.
- QR-code and token logins, two-factor authentication, ENT logins, on a
  real instance.
- The news read-state request, discussion replies and survey answers
  against an instance that has them: the demonstration student account has
  messaging disabled and no news.
- The homework done state on the server: on the demonstration instance
  `SaisieTAFFaitEleve` is acknowledged, and the assignment reads back as
  not done.
- The file hand-off and the motion setting on a device.
