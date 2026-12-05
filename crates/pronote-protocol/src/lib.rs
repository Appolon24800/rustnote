//! Wire protocol client for PRONOTE instances.
//!
//! Layering, bottom to top:
//!
//! * [`transport`] carries HTTP requests and the cookie jar.
//! * [`crypto`] holds the AES, hash and RSA primitives the protocol uses.
//! * [`html`] reads the session attributes from the espace page.
//! * [`space`] names the user spaces and their pages.
//! * [`discovery`] finds instances and lists what they serve.
//! * [`session`] creates a session, sequences request numbers and applies
//!   compression and encryption to payloads.
//! * [`auth`] holds the challenge, QR-code and key-derivation helpers.
//! * [`ent`] logs in through an ENT (CAS, OpenID Connect, ...) and yields the
//!   cookies a PRONOTE session needs. Its login routes come from the
//!   catalogue embedded in the crate, `data/providers.json`.
//! * [`api`] builds typed request payloads for each PRONOTE function.
//!
//! Nothing in this crate knows about grades or lessons. It returns
//! `serde_json::Value` and the `pronote-core` crate turns those into models.
//!
//! The demonstration instance of Index Éducation,
//! `https://demo.index-education.net/pronote/`, serves every feature this
//! crate talks to; the opt-in tests under `tests/` run against it.

pub mod api;
pub mod auth;
pub mod crypto;
pub mod discovery;
pub mod ent;
pub mod error;
pub mod html;
pub mod session;
pub mod space;
pub mod transport;

pub use discovery::{InstanceInfo, InstanceSpace, School};
pub use error::{Error, Result};
pub use html::SessionAttributes;
pub use session::{
    AuthInfo, Credentials, InstanceParams, PeriodRef, Request, Session, SessionConfig,
};
pub use space::Space;
pub use transport::{Method, Response, Transport};
