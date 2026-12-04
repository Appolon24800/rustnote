//! Domain layer: typed models parsed from PRONOTE payloads, the account
//! manager, and the repository that serves cached data and refreshes it.
//!
//! Planned modules:
//!
//! * `model` — serialisable domain types (Lesson, Homework, Grade, ...).
//! * `parse` — `serde_json::Value` to model conversions. PRONOTE lists are
//!   objects with `G` (kind), `N` (id), `L` (label) and `V` (value) keys.
//! * `accounts` — stored accounts, credentials, parent child selection.
//! * `repository` — cache-then-network access per account and resource.
//! * `sync` — background refresh and change detection for notifications.
//! * `text` — HTML fragments from the server to displayable text.

pub use pronote_store::{Cache, SecretStore};
