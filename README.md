<div align="center">

<img src="assets/icon.svg" width="112" alt="The icon of Rustnote" />

# Rustnote

</div>

Rustnote is a native, open-source client for PRONOTE, the school information
system published by Index Éducation. It is written in Rust, renders with
[Slint](https://slint.dev) and follows Material 3 with Material You theming.
The target is Android, with a desktop build for development.

The project is independent from Index Éducation and is not endorsed by it.

## Status

Work in progress. See [docs/STATUS.md](docs/STATUS.md) for what works, what is
in progress and what is untested.

## Install

Android 8.0 or newer. The [releases](https://github.com/Appolon24800/rustnote/releases)
carry one APK for arm64-v8a and x86_64 with its SHA-256. Obtainium follows
the releases of the repository.

## Layout

| Path | Content |
| --- | --- |
| `crates/pronote-protocol` | Wire protocol: transport, crypto, sessions, logins, request payloads |
| `crates/pronote-core` | Domain models, parsing, accounts, cache orchestration, change detection |
| `crates/pronote-store` | Persistence traits: secret store and cache |
| `crates/pronote-i18n` | Fluent catalogues for the UI languages |
| `crates/rustnote` | The app: Slint glue, platform services, headless preview |
| `crates/pronote-cli` | Command-line client: live verification of the data layer, offline replay of fixtures |
| `ui/` | Slint UI: `m3/` design tokens and components, `screens/` pages |
| `android/` | Gradle project that packages the Rust library into an APK |
| `fixtures/` | Sanitised captures from the public demonstration instance, with the requests that produced them |
| `docs/` | Architecture, the PRONOTE API notes, the ENT catalogue, reviews, research notes |
| `scripts/` | Build and development scripts |

Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) before changing code and
[docs/AGENTS.md](docs/AGENTS.md) before working with agents.

## Development

Requirements: stable Rust, and for Android the Android SDK with NDK r30 or
newer plus `cargo-ndk`.

```sh
cargo test --workspace
cargo run -p rustnote                          # desktop window
cargo run -p rustnote -- --screenshot captures # headless PNG pages
```

Android: see [docs/BUILD-ANDROID.md](docs/BUILD-ANDROID.md).

The command-line client drives the same data layer and works against a real
instance or offline:

```sh
cargo run -p pronote-cli -- --offline fixtures grades --period 0
cargo run -p pronote-cli -- login https://example.fr/pronote/mobile.eleve.html IDENTIFIANT
```

## Participate

[Contributing](docs/CONTRIBUTING.md), [security](SECURITY.md),
[third-party components](THIRD-PARTY.md).

## Licence

GPL-3.0-or-later, see [LICENSE](LICENSE). Slint is used under its GPLv3
option. Roboto is embedded under the SIL Open Font License 1.1, see
[ui/fonts/LICENSE.txt](ui/fonts/LICENSE.txt).

The protocol notes under `docs/reference/pronotepy` come from the
[pronotepy](https://github.com/bain3/pronotepy) project, MIT licensed.
