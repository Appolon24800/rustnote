# Status

Updated 2026-12-04, 23:35 CET.

## Done and merged

- Workspace with five crates and a compiling Slint shell (desktop and Android
  targets), with a headless renderer for screenshots.
- Crypto primitives with tests, including the published first order number.
- Protocol contract: `Session`, `Request` with opaque string references,
  `Credentials`, transport trait.
- API notes: 11 documents, a catalogue of 136 functions with Rustnote
  priorities, 71 sanitised fixtures from the demonstration instance, and a
  batch probe (`scripts/dev/pronote_probe.py`). The handshake and the
  password login are verified live.
- ENT catalogue: 97 login routes with flow kind, parameters, provenance and a
  start-URL check, plus the flow notes (`docs/ent`).
- Data layer: models, parsing, HTML to blocks, SQLite cache, accounts,
  repository per account with cache freshness, change detection for
  notifications, and `pronote-cli` with an offline fixture mode. 15 tests.

## In progress, in worktrees

- Wire protocol implementation: transport, sessions, logins, discovery, ENT
  flows, request builders, with a live test against the demonstration
  instance.
- Material 3 design system and screens against mock data.
- Android shell: Gradle project, JNI services, QR scanning, in-app browser,
  background sync, i18n loader, build scripts, CI.
- Second API pass: write requests, response shapes the demo left empty,
  attachments, PDF and iCal.
- Independent review of the data layer.

## Not started

- Wiring the UI to the data layer through a live provider.
- Running sync from Android and posting notifications.
- ENT flows implemented from the catalogue.

## Not verified

- The data layer against a live server. It waits for the protocol crate.
- Anything on a physical device.
- Encrypted and compressed sessions, plain-HTTP instances.
- QR-code, token and ENT logins, two-factor authentication, on a real instance.
