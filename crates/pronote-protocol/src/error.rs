//! Error type for the protocol layer.

/// Convenience alias used across the crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Everything that can go wrong while talking to a PRONOTE instance.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A network-level failure: DNS, TLS, timeout, connection reset.
    #[error("network error: {0}")]
    Transport(String),

    /// The server answered HTTP with a non-success status.
    #[error("http {status}: {body}")]
    Http { status: u16, body: String },

    /// The server rejected a request. `code` is the numeric `Erreur.G` value
    /// (22: object from a previous session, 25: too many requests, ...).
    #[error("server error {code}: {title} ({message})")]
    Server {
        code: i64,
        title: String,
        message: String,
    },

    /// The session or an object created in it is no longer valid.
    #[error("session expired")]
    SessionExpired,

    /// Identification or authentication was refused.
    #[error("authentication failed: {0}")]
    AuthFailed(String),

    /// The server suspended this IP address after too many failed logins.
    #[error("ip address suspended by the server")]
    IpSuspended,

    /// A payload could not be decrypted or decompressed with the current key
    /// and IV. Usually a sign of a lost request number.
    #[error("decryption failed: {0}")]
    Crypto(String),

    /// The server sent something this client does not know how to read.
    #[error("unexpected payload: {0}")]
    Protocol(String),

    /// A feature this client does not implement.
    #[error("unsupported: {0}")]
    Unsupported(String),
}
