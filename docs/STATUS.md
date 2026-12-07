# Status

Updated 2026-12-07, 05:10 CET.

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
- Sizes and motion of the interface, 2026-12-07, after a try on a Pixel in
  dark mode at 120 Hz. The report was that nothing was correctly sized,
  that the padding was odd and that most animations were broken.
  - Type and spacing follow Material 3 where they departed from it: a list
    row sets its title at 16 sp and its other lines at 14 sp in a row of
    72 dp, or 88 with a third line, where it had 14 and 12 in 56 to 64. A
    button keeps its label 24 dp from its end, in a pill of 40 dp inside a
    target of 48. A chip keeps its label 16 dp from its ends. A floating
    button sits 16 dp from the edges. The tone of the navigation bar
    continues under the gesture area.
  - A card in a vertical layout does not stretch any more by default, which
    gave the summary of the skills page three times the height of its
    content.
  - A bottom sheet is as tall as what it shows, at most four fifths of the
    window. It had that maximum whatever it held. Its content is laid out
    once, where each frame of its opening laid it out again.
  - A page keeps its data when it is left. Leaving a page used to empty it,
    so coming back showed a placeholder and a band reading Refreshing until
    a read of the storage ended. A read that lands for a page that is not
    shown is dropped, and the read of Home merges into the data instead of
    replacing all of it: its snapshot once landed over grades the page had
    just read, at a start from a notification.
  - Top-level pages change at once. They used to fade, with the page left
    at half its opacity for a fixed 100 ms and the next one fading in over
    250 ms; the first frame of a page takes longer than that, so the page
    left stayed half faded and the one that arrived never faded in.
  - The band under the app bar states what stays true: no network, a page
    that could not be read in full, a file opening, data that is old. A
    refresh in progress draws a line of 3 dp over the content. The age of
    the data is stated from thirty minutes, and from five when nothing
    renews it, where every page carried it all the time.
  - The snackbar rises from the navigation bar and sinks back into it.
  - The grade trend is scaled to the grades, where grades around 16 out of
    20 drew a line flat along the top of its chart. The subject and report
    pages no longer repeat their icon on every row.
  - On Android 11 and newer the surface asks for sixty frames a second.
    Slint draws at each vsync of the display, and a frame needs more than
    the 8 ms that 120 Hz leaves. Rust makes the request on the surface of
    the window each time Slint sets its renderer up. The window library of
    the NDK holds the function and this app does not link it, so it is
    opened and the function looked up at each call.
  - A tappable area no longer clips, which drew a layer apart for every row
    at every frame.
  - The splash of the system stays until the interface has drawn. The
    native activity gives the surface of its window to Rust and its view
    tree draws nothing, so the system took its splash away at the first
    pass of that tree, before the interface had a frame on the surface.
    The screen was black for 0.7 s on the emulator. The passes of the view
    tree are held until the interface drew three frames on the surface the
    window has, for two seconds at most.
- Release `v0.1.0` on GitHub (2026-12-06, 17:35 CET): the release APK for
  both ABIs, signed with the release key of the project, with its SHA-256.
  It installs and starts on the emulator. Every later release has to use
  the same key and a higher version code (`RUSTNOTE_VERSION_CODE`).
- Release `v0.1.1` on GitHub (2026-12-07): the release APK for both ABIs
  with version code 2, signed with the key of `v0.1.0`, with its SHA-256.
  It carries the icon with the crab, the sizes and motion of the pass, and
  the splash that stays until the interface has drawn. It installs and
  starts on the emulator.
- Continuous integration: the Android job failed on every run of
  2026-12-05, because its setup installed an SDK package that no longer
  exists and the image of the runner pointed `ANDROID_NDK_HOME` at an older
  NDK. Both are repaired (`3976966`, `aa149af`); the run of `a8c600b`
  passed both jobs.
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
- The interface gives Android no accessibility tree: a tool that reads the
  tree of a window finds nothing in Rustnote, so TalkBack cannot read it.
  The `.slint` files carry their accessibility roles and labels, but the
  `accessibility` feature of Slint is not enabled for the Android build.
- The first frames of a scroll over rows not drawn before take longer. On
  the emulator a fling over the home page stuttered for seven frames the
  first time, with gaps of 47 to 83 ms, and held the rhythm of the display
  afterwards. Each row is built when it comes into view. The emulator adds
  the transport of its graphics to that cost, so the share of a phone is
  not known.

## Verified on the emulator, 2026-12-07

Android 16, dark mode, release APK of 0.1.1 for both ABIs (x86_64 side),
with the demonstration data:

- A change of tab produces 20 to 26 frames at the rhythm of the display,
  with no gap over 27 ms. Before the change it produced 18 frames with
  gaps of 12 to 47 ms and one of 232 ms, during which the page left stayed
  at half its opacity.
- The cold start and the return from the background go from the splash of
  the system to the page in place. Five recordings of the final APK show
  no black frame between the two. Before the passes of the view tree were
  held, a start showed 1 to 6 black frames, 33 to 200 ms. On the emulator
  the splash stays 0.6 to 0.9 s at a cold start and about 0.2 s at a
  return, which is the time of the first frames there.
- SurfaceFlinger lists the layer of the app with a requested frame rate of
  60.00 Hz, so the request for sixty frames a second reaches the
  compositor.
- The four top-level pages render in light mode too, after a change of the
  appearance of the system while the app is up.
- The first frame after a change of tab shows the whole page with its data.
  No placeholder, no band.
- The snackbar rises from the bar over about 400 ms. The refresh draws a
  line under the app bar and moves nothing.
- The bottom sheets take the height of their content.
- The launcher draws the themed icon from the monochrome layer: a crab in
  one colour, with the eyes as holes. With themed icons on, the icon stays
  where the launcher put it.
- Every page renders in the headless renderer of the desktop build
  (`cargo run -p rustnote --bin rustnote -- --screenshot <dir>`), 48
  captures, reviewed on 2026-12-07.
- The narrowest screen with the largest text (320 dp, text at 150 %) keeps
  the home page inside its width, where a row grew past it and the list
  scrolled sideways.

## Not verified

- Anything on a physical device.
- The effect of the request for sixty frames a second on a display of
  120 Hz. The emulator has a display of 60 Hz, where the request changes
  nothing.
- The handover from the splash on a device. The splash gives way to the
  page at once, without the cross-fade the system plays for an app whose
  view tree draws: this window has no view tree that draws.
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
