# Status

Updated 2026-12-05, 01:10 CET.

## Done and merged

- Wire protocol: sessions, password login for the student and parent
  spaces, parent member selection, crypto, transports, discovery and
  request builders. 97 tests against a fake instance.
- Verified live on 2026-12-05 against the demonstration instance through
  `pronote-cli`: sign-in in both spaces, home with distinct data for each
  child, grades (19), evaluations (28), attendance (18 events), menus,
  staff (12), news categories, agenda.
- Android shell, JNI services, build scripts and the Fluent loader,
  merged from an interrupted run and not yet verified on a device.
- Interface with every screen against mock data, light and dark Material
  You themes, four catalogues, 40 captures.
- Two independent reviews, of the data layer and of the interface, with
  their findings.

## In progress, in worktrees

- ENT flows: twelve failing tests, the catalogue of 97 routes to wire in,
  the demonstration test (GLM 5.4).
- Android: the locale defect, every service verified on the emulator,
  background sync with notifications, cold start figures (GLM 5.4).
- Data layer: the findings of its review, with regression tests (GPT 6.2 Sol).
- Interface: the findings of its review (GPT 6.2 Sol).

## Not started

- Wiring the interface to the data layer through a live provider.
- Notification targets delivered to a page.

## Not verified

- Anything on a physical device.
- Encrypted and compressed sessions, plain-HTTP instances.
- QR-code, token and ENT logins, two-factor authentication, on a real instance.
- The homework done state on the server: the demonstration assignment
  submits online and kept `TAFFait` false.
