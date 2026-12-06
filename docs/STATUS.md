# Status

Updated 2026-12-06, 17:35 CET.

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
  themes, four catalogues, scoped account and child switching, the removal of an
  account with its data, a provider
  over the data layer, the production start with saved accounts, address
  and QR sign-in over HTTPS, and on Android the sign-in through the school
  portal of an instance that delegates its login. Homework in date order,
  one page title,
  special grades named in the language of the interface. The interface
  reads the motion setting of the system and the snackbar timeout it
  recommends, opens and shares a downloaded attachment or report on
  Android, marks a discussion read, replies to it and answers a survey
  of one single-choice question. A comment of a report keeps its title
  and a repeated comment is shown once. 55 tests, including replays of
  sign-in, writes, QR enrollment, the portal sign-in, token restore and
  routes over the demonstration captures.
- Sign-in through the school portal: the mobile enrollment of the official
  client in `pronote-protocol` (`ent::MobileEnrollment`: the three cookies
  on the instance root, the espace opened with `fd=1`, and a strict reading
  of the hand-off of the web client), a transaction of the platform
  (`Services::open_portal`, checked on the way out and on the way back),
  `BrowserActivity` on Android (a WebView profile emptied at both ends, the
  hand-off read only on the espace, no permission and nothing over plain
  HTTP), the provider that signs in with the token of the page, and the
  screens with their four catalogues. The account that follows opens again
  by token, as a QR account does. The sign-in itself is verified by its
  tests only, since no ENT account was available ([ent/flows.md](ent/flows.md)).
  The transaction of the browser ran on the Android 16 emulator through
  its probe, 2026-12-06 at 06:43 CET: the cookies of the enrollment reach
  the page, the espace of the demonstration instance opens in the browser
  of the app, and the transaction ends by its time or by the user with the
  outcome expected.
- Android shell: Gradle project, JNI services (Keystore secrets,
  notifications and channels, links, the look, the safe area), background
  sync with a request budget, files handed to other apps through a
  `FileProvider`, the animator scale and the accessibility timeout read on
  Android. Build scripts, CI workflow.
- Review of 2026-12-06 (Gemini 4 Neon, findings only) over the live
  provider, the background sync and the writes: twelve findings, twelve
  fixed, ten with a regression test
  ([resolutions](reviews/live-2026-12-06-resolutions.md)). The device pass
  of the same night found two defects of the interface, fixed there too.
  The last finding, a sign-in cut while it saves its account, was closed
  with the portal sign-in, which changes the same functions: a sign-in now
  runs to its end, the reply of one nobody waits for keeps the list of
  accounts current, and a retry keeps the account the first one saved.
- Release `v0.1.0` on GitHub (2026-12-06, 17:35 CET): the release APK for
  both ABIs, signed with the release key of the project, with its SHA-256.
  It installs and starts on the emulator. Every later release has to use
  the same key and a higher version code (`RUSTNOTE_VERSION_CODE`).
- Workspace: format check and strict clippy clean, 277 tests passing,
  6 ignored (the live tests against the demonstration instance and the
  catalogue parity test).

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
- The report PDF through the CLI (21:13 CET): the instance refused
  `GenerationPDF` while the request carried empty layout options, and
  answered a PDF of 50,148 bytes once the repository sent those of the
  official client.
- The release APK (arm64-v8a and x86_64, debug key) runs on the Android 16
  emulator with the demonstration account and shows real home, timetable,
  homework, grades and a lesson sheet in French. Cold start 285 to 451 ms
  on the emulator.
- The platform services on the Android 16 emulator, through the probes of
  a debug build of `0844c54`: a PDF written through
  `cache_file_path` opens in the Drive PDF viewer, a text file with no
  type given opens the system chooser, the share sheet opens for a file,
  a missing file and a file outside `cache/downloads/` are refused with
  their reason, and the motion handler registers with animations on and
  a recommendation of 4000 ms. One real background sync through the
  hardened stack ended "Done, 1 accounts, 1 students, 0 notifications, 21
  requests" in 1826 ms.
- The release APK of `cbceaaf` on the Android 16 emulator (21:25 CET),
  with the demonstration account. The report page shows each comment
  once and names who signs the general ones. Download report opens
  `report.pdf` in the Drive PDF viewer within 3 seconds. After the
  return to the page, the share action of the app bar opens the system
  share sheet with the file.

## Open

- Headless ENT sign-in stays out of the app
  ([resolutions](reviews/protocol-security-2026-12-05-resolutions.md)).
- The sign-in through the school portal on a real instance: see
  [Not verified](#not-verified). Three points need an authorized account,
  listed in [ent/flows.md](ent/flows.md).
- The remaining partially fixed security review items (structured error
  metadata, cookie jar SameSite behaviour, durable mobile-token rotation,
  unused dependency features) are tracked in
  [resolutions](reviews/protocol-security-2026-12-05-resolutions.md).
- An instance without encryption is refused. The sign-in screen says so.
- Continuous integration: the Android job failed on every run of
  2026-12-05. Its setup step installed an SDK package that no longer
  exists, then the build stopped for want of NDK r30 because the image of
  the runner points `ANDROID_NDK_HOME` at an older NDK. Both are repaired
  (`3976966`, `aa149af`); the steps after the NDK check had run in no run
  at 04:10 CET.

## Not verified

- Anything on a physical device.
- Encrypted and compressed sessions.
- QR-code and token logins, two-factor authentication, ENT logins, on a
  real instance.
- The sign-in through the school portal on a real instance. No ENT account
  was available: the path is verified by its replay tests only, and the
  transaction of the browser by its probe on the emulator. Not seen: the
  espace opened with the cookies of the enrollment
  ending with the web client in validation mode after the portal returns,
  for each kind of portal; the instance accepting the token of the page for
  this application; a token account of an instance that delegates its login
  opening again, since this client sends `login=true` where the official
  shell sends the cookie `appliMobile=1`; the look of the portal in the
  browser of a device, and the window the system creates again.
- The news read-state request, discussion replies and survey answers
  against an instance that has them: the demonstration student account has
  messaging disabled and no news.
- The homework done state on the server: on the demonstration instance
  `SaisieTAFFaitEleve` is acknowledged, and the assignment reads back as
  not done.
- The survey form and the reply and read-state actions on a device: the
  demonstration account has no news and messaging disabled.
- A lesson attachment opened from its record on a device. Only the
  report PDF was driven there; the lesson attachment is checked by the
  tests of the data layer and was read from the instance by the tests
  of the protocol.
