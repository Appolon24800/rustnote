# Working rules for agents

Several agents work in this repository at the same time, each in its own git
worktree. These rules keep their work mergeable.

## Ownership

An agent changes only the paths of its assignment. Shared files have an owner
who is the only one to edit them:

| Path | Owner |
| --- | --- |
| `Cargo.toml`, `.cargo/config.toml`, `rust-toolchain.toml` | integrator |
| `crates/pronote-protocol/**`, `docs/api/**` | protocol |
| `crates/pronote-core/**`, `crates/pronote-store/**` | data |
| `ui/**`, `crates/rustnote/src/ui/**`, `crates/rustnote/src/app/**` | UI |
| `crates/rustnote/src/platform/**`, `crates/rustnote/src/android.rs`, `android/**`, `scripts/**` | platform |
| `crates/pronote-i18n/**` | localisation |

A needed change outside your paths goes into your final report with the exact
diff. Do not apply it.

## Worktree hygiene for the integrator

- Remove a worktree only after its agent has reported, and identify it by
  the exact path that agent named. Never select worktrees by guessing which
  branch name belongs to which run: on 2026-12-05 that deleted the checkout
  of two agents that had just started.
- While any agent is running, do not remove worktrees at all. Reclaim disk
  between waves, from the list of paths the finished agents gave.

## Reference material

The official PRONOTE app and the scripts its instances serve are proprietary.
They are kept outside the repository, on this machine under
`~/Projects/rustnote-reference/`:

| Path | Content |
| --- | --- |
| `apk/x217/` | Official app 2.0.17: extracted base APK, `assets/www` shell scripts |
| `apk/jadx217/` | jadx output of the base APK |
| `demo/eleve/`, `demo/parent/` | Client bundles served by the demonstration instance |
| `demo/probe_demo.py` | Working handshake and login against the demonstration instance |
| `pronotepy/` | MIT-licensed open-source client used as a cross-check |

Read them to learn how the protocol works. Never copy their code, comments,
assets or translation tables into this repository. Describe behaviour in your
own words and write original code. Small factual items are fine: function
names, JSON keys, numeric constants, the public RSA modulus.

Never commit reference material, decompiled output or captured bundles.

## Verification target

`https://demo.index-education.net/pronote/` is the public demonstration
instance of Index Éducation. The account `demonstration` with password
`pronotevs` is published in pronotepy's test suite. Use it for integration
tests behind an opt-in environment variable:

```sh
PRONOTE_DEMO=1 cargo test -p pronote-protocol -- --ignored
```

Rules: at most ten logins per hour from this machine, no load tests, no
requests that modify the demonstration data beyond marking homework done and
switching it back.

## Build hygiene

- Run one cargo command at a time in your worktree. `.cargo/config.toml`
  already limits each build to three jobs.
- Do not start an emulator or a Gradle daemon. The integrator runs devices.
- `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings`
  pass before you finish.
- Tests that need the network are marked `#[ignore]`.

## Code style

- Rust 2021, stable toolchain. No `unsafe` outside `android.rs` and the JNI
  layer.
- Public items carry a doc comment that says what it does, not what it is
  called. Comments explain decisions and constraints.
- Errors are typed enums with `thiserror`. `anyhow` is for the application
  layer only.
- Dates are `chrono::NaiveDate` and `NaiveDateTime` in the instance's local
  time. PRONOTE has no time zones.
- UI strings never appear in Slint or Rust literals. They are Fluent ids
  resolved through `pronote-i18n`.

## Commits

- Imperive subject under 72 characters, body explains why.
- One logical change per commit. The worktree branch is merged by the
  integrator.
- No AI attribution trailers, no generated-with footers.

## Reports

End with: what was built, the commands you ran and their results, what is not
verified, and the list of changes you need outside your paths.
