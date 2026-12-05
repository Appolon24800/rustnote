//! Error type for the protocol layer.

/// Convenience alias used across the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Everything that can go wrong while talking to a PRONOTE instance.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// A network-level failure: DNS, TLS, timeout, connection reset.
    #[error("network error: {0}")]
    Transport(String),

    /// The request would go to a destination forbidden by its transport policy.
    #[error("request destination is not allowed")]
    UnsafeDestination,

    /// The server exceeded the request's redirect limit.
    #[error("too many HTTP redirects")]
    RedirectLimit,

    /// The response body exceeded the endpoint's byte budget.
    #[error("response exceeds its {limit}-byte limit")]
    ResponseTooLarge { limit: usize },

    /// The server answered HTTP with a non-success status.
    #[error("HTTP {status}")]
    Http { status: u16, body: String },

    /// The server rejected a request. `code` is the numeric `Erreur.G` value
    /// (22: object from a previous session, 25: too many requests, ...).
    #[error("server error {code}")]
    Server {
        code: i64,
        title: String,
        message: String,
    },

    /// A mutation or unknown function may have reached the server, but its
    /// reply could not confirm the outcome.
    #[error("outcome of {function} is unknown")]
    WriteOutcomeUnknown { function: &'static str },

    /// The instance reported a cancelled write without a failure flag.
    #[error("{function} was cancelled by the server")]
    WriteCancelled { function: &'static str },

    /// The request uses references without a current session and member.
    #[error("request references must be rebuilt from the current session")]
    StaleReference,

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

    /// A named function returned an unreadable response.
    #[error("{function} returned an unreadable reply (HTTP {status})")]
    MalformedReply { function: &'static str, status: u16 },

    /// The server sent something this client does not know how to read.
    #[error("unexpected payload: {0}")]
    Protocol(String),

    /// A feature this client does not implement.
    #[error("unsupported: {0}")]
    Unsupported(String),

    /// The server refused too many requests in a short time (`Erreur.G` 25).
    /// Wait before trying again.
    #[error("too many requests: {0}")]
    RateLimited(String),

    /// The server refused a request because the account lacks the right for
    /// it. Diagnostics omit the server's message.
    #[error("request refused: {0}")]
    Refused(String),

    /// The account asks for its PIN during the login and none was given.
    #[error("the account requires its PIN to log in")]
    PinRequired,

    /// The user must authorize registering this device.
    #[error("the account requires explicit device registration")]
    DeviceRegistrationRequired,

    /// The QR code did not yield a reusable token.
    #[error("the account needs a new mobile enrollment")]
    ReEnrollmentRequired,

    /// The PIN given for the account's double authentication is wrong.
    #[error("invalid account PIN")]
    InvalidPin,
}

impl Error {
    /// Builds an error from the numeric code. Server-supplied text is discarded.
    pub fn from_server_error(
        code: i64,
        title: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        let _ = (title, message);
        match code {
            8 | 10 | 12 | 13 | 20 | 22 => Error::SessionExpired,
            25 => Error::RateLimited("server limit (code 25)".into()),
            _ => Error::Server {
                code,
                title: String::new(),
                message: String::new(),
            },
        }
    }

    pub(crate) fn is_delivery_uncertain(&self) -> bool {
        matches!(
            self,
            Self::Transport(_)
                | Self::UnsafeDestination
                | Self::RedirectLimit
                | Self::ResponseTooLarge { .. }
                | Self::Http { .. }
                | Self::Crypto(_)
                | Self::Protocol(_)
                | Self::MalformedReply { .. }
        )
    }

    /// True when the server reported the session as expired.
    pub fn is_session_expired(&self) -> bool {
        matches!(self, Error::SessionExpired)
    }

    /// True when only a fresh login can go forward: the server reported the
    /// session as expired, or its answers stopped matching the session's
    /// numbering or keys.
    pub fn is_session_lost(&self) -> bool {
        matches!(self, Error::SessionExpired | Error::Crypto(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_error_codes_map_to_typed_errors() {
        assert!(Error::from_server_error(22, "a", "").is_session_expired());
        assert!(Error::from_server_error(10, "a", "").is_session_expired());
        assert!(Error::from_server_error(8, "La page a expiré ! (1)", "").is_session_expired());
        assert!(Error::from_server_error(13, "La page a expiré ! (6)", "").is_session_expired());
        assert!(Error::from_server_error(12, "La page a expiré ! (5)", "").is_session_expired());
        assert!(Error::from_server_error(20, "La page a expiré ! (11)", "").is_session_expired());
        assert_eq!(
            Error::from_server_error(25, "trop de requêtes", ""),
            Error::RateLimited("server limit (code 25)".into())
        );
        assert_eq!(
            Error::from_server_error(25, "title", "msg"),
            Error::RateLimited("server limit (code 25)".into())
        );
        assert!(matches!(
            Error::from_server_error(99, "Titre", "Message"),
            Error::Server { code: 99, title, message } if title.is_empty() && message.is_empty()
        ));
        assert!(!Error::Transport("x".into()).is_session_expired());
        assert!(!Error::AuthFailed("x".into()).is_session_expired());
        assert!(Error::SessionExpired.is_session_lost());
        assert!(Error::Crypto("x".into()).is_session_lost());
        assert!(!Error::Refused("x".into()).is_session_lost());
        assert!(!Error::RateLimited("x".into()).is_session_lost());
    }
}
