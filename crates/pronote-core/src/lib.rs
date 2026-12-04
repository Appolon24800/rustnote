//! Domain data, offline parsing and account-scoped access to PRONOTE.

pub mod accounts;
pub mod api;
pub mod fixtures;
pub mod model;
pub mod parse;
pub mod repository;
pub mod sync;
pub mod text;

pub use pronote_store::{Cache, SecretStore};
