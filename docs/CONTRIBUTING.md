# Contributing to Rustnote

Rustnote is an independent client for PRONOTE. It is not affiliated with
Index Éducation. Contributions are welcome under the terms below.

## Ways to help

- **Bug reports.** Say what you expected, what happened, the app version, the
  Android version, the space (student or parent) and how you sign in (direct,
  QR code, ENT). Never include a password, a token, a QR code or a session id.
  If the problem is a missing or wrong value, add the function name from
  `docs/api/request-catalogue.md`.
- **Captures from an instance.** Fixtures drive the parser tests. Record them
  with `scripts/dev/pronote_probe.py` against your own account, then
  sanitise them as `fixtures/README.md` describes before proposing them.
- **Protocol notes.** Corrections and additions to `docs/api` are valuable,
  with the evidence: the official client's behaviour or a capture.
- **Code.** Pick an open issue, or a finding in `docs/reviews` that is not
  resolved yet.

## What is not accepted

- Code, comments, assets, icons or translation tables copied from the
  official PRONOTE app or from the scripts an instance serves. The protocol
  is documented from observed behaviour; the implementation is original.
- Anything that sends a user's credentials anywhere but the user's own ENT
  and PRONOTE instance.
- UI text written as a literal in Slint or Rust. Strings are Fluent messages
  in `crates/pronote-i18n/locales`, in all four languages.

## Development

Requirements: stable Rust. For Android, the Android SDK with NDK r30 or
newer and `cargo-ndk`.

```sh
cargo test --workspace
scripts/check.sh                      # fmt, clippy with warnings as errors, tests
cargo run -p rustnote                 # desktop window with the demonstration data
cargo run -p rustnote -- --screenshot captures   # PNG of every screen
cargo run -p pronote-cli -- --offline fixtures home   # the data layer on fixtures
```

`docs/ARCHITECTURE.md` explains the crates and their contracts,
`docs/UI-GUIDE.md` the interface, `docs/BUILD-ANDROID.md` the APK, and
`docs/AGENTS.md` the rules that apply when several people or agents work in
parallel.

The live test against the public demonstration instance is opt-in:

```sh
PRONOTE_DEMO=1 cargo test -p pronote-protocol -- --ignored
```

It uses the demonstration account published in the
[pronotepy](https://github.com/bain3/pronotepy) test suite. Keep to a few
logins per hour: the server suspends addresses after repeated failures.

## Pull requests

- One logical change per pull request, with tests that fail without it.
- `scripts/check.sh` passes.
- A change to a screen comes with its capture in light and dark mode.
- A change to parsing or to a request comes with the fixture or the document
  line that justifies it.
- Commit subjects are imperative and under 72 characters. Do not add trailers
  that name the tool or the model that wrote a commit.

## Licence

Contributions are accepted under the project licence,
GPL-3.0-or-later, see [LICENSE](../LICENSE). Third-party components are
listed in [THIRD-PARTY.md](../THIRD-PARTY.md).
