use chrono::Utc;
use pronote_core::accounts::{Account, AccountError, AccountManager, Credential};
use pronote_protocol::{Error, Session};
use pronote_store::{Cache, StoreError};

/// Foreground restoration and WorkManager share the stored mobile token.
pub(crate) static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const COOLDOWN_SECONDS: i64 = 30 * 60;

fn key(account: &Account) -> String {
    format!("account/{}/saved-sign-in", account.id)
}

pub(crate) fn paused(cache: &dyn Cache, account: &Account) -> Result<Option<Error>, StoreError> {
    let Some((reason, written_at)) = cache.try_get(&key(account))? else {
        return Ok(None);
    };
    Ok(
        match (
            reason.as_str(),
            Utc::now().timestamp() < written_at.saturating_add(COOLDOWN_SECONDS),
        ) {
            ("credentials", _) => Some(Error::AuthFailed("saved credentials were rejected".into())),
            ("suspended", true) => Some(Error::IpSuspended),
            ("rate-limited", true) => {
                Some(Error::RateLimited("saved sign-in is cooling down".into()))
            }
            _ => None,
        },
    )
}

pub(crate) fn record_failure(
    cache: &dyn Cache,
    account: &Account,
    error: &Error,
) -> Result<(), StoreError> {
    let reason = match error {
        error if requires_sign_in(error) => "credentials",
        Error::IpSuspended => "suspended",
        Error::RateLimited(_) | Error::Http { status: 429, .. } => "rate-limited",
        _ => return Ok(()),
    };
    cache.put(&key(account), reason, Utc::now().timestamp())
}

pub(crate) fn requires_sign_in(error: &Error) -> bool {
    matches!(
        error,
        Error::AuthFailed(_)
            | Error::InvalidPin
            | Error::PinRequired
            | Error::DeviceRegistrationRequired
            | Error::ReEnrollmentRequired
            | Error::Refused(_)
    )
}

pub(crate) fn clear(cache: &dyn Cache, account: &Account) -> Result<(), StoreError> {
    cache.try_remove_prefix(&key(account))
}

pub(crate) fn rotated_token(session: &Session, previous: &Credential) -> Option<Credential> {
    let Credential::MobileToken { token: old, .. } = previous else {
        return None;
    };
    let (token, application_uuid) = session.mobile_token()?;
    (token != old).then(|| Credential::MobileToken {
        token: token.to_owned(),
        application_uuid: application_uuid.to_owned(),
    })
}

pub(crate) fn finish(
    accounts: &AccountManager,
    cache: &dyn Cache,
    account: &Account,
    rotated: Option<&Credential>,
) -> Result<(), AccountError> {
    if let Some(credential) = rotated {
        accounts.replace_credential(&account.id, credential)?;
    }
    clear(cache, account)?;
    Ok(())
}
