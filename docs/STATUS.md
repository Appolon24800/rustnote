# Status

Updated 2026-12-04.

## Done

- Workspace with five crates and a compiling Slint shell (desktop and Android
  targets).
- Crypto primitives with tests, including the published first order number.
- Protocol contract: `Session`, `Request`, `Credentials`, transport trait.
- Headless renderer: `cargo run -p rustnote -- --screenshot <dir>`.
- API notes: request catalogue of the official client, verified handshake
  against the demonstration instance.

## In progress

- Wire protocol implementation (transport, sessions, logins, ENT).
- API documentation per feature, from the official client.
- Material 3 design system and screens.
- Android packaging and platform services.
- Catalogues for the four interface languages.

## Not started

- Domain models, parsing, cache, accounts, change detection.
- Background refresh and notifications.

## Not verified

- Anything on a physical device.
- Encrypted and compressed sessions.
- QR-code, token and ENT logins on a real instance.
