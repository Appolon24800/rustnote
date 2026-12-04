//! Account metadata, credential storage, and parent child selection.

use std::{
    fmt,
    sync::{Arc, Mutex},
};

use chrono::{DateTime, Utc};
use pronote_protocol::{Credentials, Space};
use serde::{Deserialize, Serialize};
use url::Url;

use pronote_store::{Cache, SecretStore, StoreError};

const INDEX: &str = "accounts/v1";

/// A local account record. Use [`AccountManager::credential`] to load its secret.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    /// Local identifier, independent of the current PRONOTE session.
    pub id: String,
    /// Name shown in the account picker.
    pub display_name: String,
    /// PRONOTE space used by this account.
    #[serde(with = "space_serde")]
    pub space: Space,
    /// Instance root or space page used for sign-in.
    pub instance_url: String,
    /// Login identifier.
    pub login: String,
    /// Index of the selected child in the parent resource list.
    pub selected_child: Option<usize>,
    /// Time of the last successful background sync.
    pub last_sync: Option<DateTime<Utc>>,
}

/// Authentication material kept in the secret store.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub enum Credential {
    /// Direct sign-in using an account password.
    Password(String),
    /// Mobile sign-in using enrollment data.
    MobileToken {
        /// Token issued by PRONOTE.
        token: String,
        /// Stable UUID used when registering this application.
        application_uuid: String,
    },
}

impl fmt::Debug for Credential {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Password(_) => "Password(<redacted>)",
            Self::MobileToken { .. } => "MobileToken(<redacted>)",
        })
    }
}

/// Errors from account management.
#[derive(Debug, thiserror::Error)]
pub enum AccountError {
    /// The cache or secret store could not complete an operation.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// Stored data did not match the account schema.
    #[error("invalid stored account data")]
    Data,
    /// The given local ID is unknown.
    #[error("account not found: {0}")]
    Unknown(String),
    /// The account has no usable stored secret.
    #[error("credential unavailable for account {0}")]
    MissingCredential(String),
    /// Child selection applies only to the parent space.
    #[error("child selection requires a parent account")]
    ChildSelection,
    /// The instance address cannot be used for HTTP requests.
    #[error("invalid PRONOTE instance address")]
    Address,
}

impl Account {
    /// Creates an account with a new local identifier and no sync history.
    pub fn new(
        display_name: impl Into<String>,
        space: Space,
        instance_url: impl Into<String>,
        login: impl Into<String>,
    ) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            display_name: display_name.into(),
            space,
            instance_url: instance_url.into(),
            login: login.into(),
            selected_child: None,
            last_sync: None,
        }
    }

    /// Resolves the instance root from the saved address.
    pub fn root_url(&self) -> Result<Url, AccountError> {
        let mut url = Url::parse(&self.instance_url).map_err(|_| AccountError::Address)?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.has_host()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(AccountError::Address);
        }
        url.set_query(None);
        url.set_fragment(None);
        let path = url.path();
        if path.ends_with(".html") {
            return url.join(".").map_err(|_| AccountError::Address);
        }
        if !path.ends_with('/') {
            let path = format!("{path}/");
            url.set_path(&path);
        }
        Ok(url)
    }

    /// Resolves the mobile sign-in page for this account.
    pub fn mobile_url(&self) -> Result<Url, AccountError> {
        self.root_url()?
            .join(self.space.page(true))
            .map_err(|_| AccountError::Address)
    }

    /// Builds the protocol credentials with the saved login and secret.
    pub fn protocol_credentials(&self, credential: &Credential) -> Credentials {
        match credential {
            Credential::Password(password) => Credentials::Password {
                identifiant: self.login.clone(),
                password: password.clone(),
                pour_ent: false,
            },
            Credential::MobileToken {
                token,
                application_uuid,
            } => Credentials::MobileToken {
                login: self.login.clone(),
                token: token.clone(),
                app_uuid: application_uuid.clone(),
                account_pin: None,
                device_name: None,
            },
        }
    }
}

#[derive(Default, Deserialize, Serialize)]
struct Index {
    accounts: Vec<Account>,
    selected: Option<String>,
}

/// Manages the local list of accounts and their selection.
pub struct AccountManager {
    cache: Arc<dyn Cache>,
    secrets: Arc<dyn SecretStore>,
    lock: Mutex<()>,
}

impl AccountManager {
    /// Uses the provided cache for metadata and secret store for credentials.
    pub fn new(cache: Arc<dyn Cache>, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            cache,
            secrets,
            lock: Mutex::new(()),
        }
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, ()>, StoreError> {
        self.lock
            .lock()
            .map_err(|_| StoreError::Unavailable("account lock poisoned".into()))
    }

    fn read(&self) -> Result<Index, AccountError> {
        self.cache
            .try_get(INDEX)?
            .map(|(value, _)| serde_json::from_str(&value).map_err(|_| AccountError::Data))
            .unwrap_or_else(|| Ok(Index::default()))
    }

    fn write(&self, index: &Index) -> Result<(), AccountError> {
        let value = serde_json::to_string(index).map_err(|_| AccountError::Data)?;
        self.cache.put(INDEX, &value, Utc::now().timestamp())?;
        Ok(())
    }

    /// Returns the accounts saved on this device.
    pub fn list(&self) -> Result<Vec<Account>, AccountError> {
        Ok(self.read()?.accounts)
    }

    /// Returns the selected account if one exists.
    pub fn selected(&self) -> Result<Option<Account>, AccountError> {
        let index = self.read()?;
        Ok(index
            .accounts
            .into_iter()
            .find(|account| Some(&account.id) == index.selected.as_ref()))
    }

    /// Returns the local record for the given identifier.
    pub fn get(&self, id: &str) -> Result<Account, AccountError> {
        self.list()?
            .into_iter()
            .find(|account| account.id == id)
            .ok_or_else(|| AccountError::Unknown(id.into()))
    }

    /// Adds an account and selects it when there is no current selection.
    pub fn add(&self, account: Account, credential: &Credential) -> Result<Account, AccountError> {
        account.root_url()?;
        let _guard = self.lock()?;
        let mut index = self.read()?;
        if index.accounts.iter().any(|entry| entry.id == account.id) {
            return Err(StoreError::Unavailable("account ID already exists".into()).into());
        }
        let secret = serde_json::to_string(credential).map_err(|_| AccountError::Data)?;
        let key = account_key(&account.id);
        self.secrets.set(&key, &secret)?;
        index.selected.get_or_insert_with(|| account.id.clone());
        index.accounts.push(account.clone());
        if let Err(error) = self.write(&index) {
            self.secrets.try_delete(&key)?;
            return Err(error);
        }
        Ok(account)
    }

    /// Loads the secret needed to sign in to a local account.
    pub fn credential(&self, id: &str) -> Result<Credential, AccountError> {
        let _guard = self.lock()?;
        self.get(id)?;
        let value = self
            .secrets
            .try_get(&account_key(id))?
            .ok_or_else(|| AccountError::MissingCredential(id.into()))?;
        serde_json::from_str(&value).map_err(|_| AccountError::Data)
    }

    /// Removes an account, its cached resources, and its credential.
    pub fn remove(&self, id: &str) -> Result<(), AccountError> {
        let _guard = self.lock()?;
        let mut index = self.read()?;
        if let Some(position) = index.accounts.iter().position(|account| account.id == id) {
            index.accounts.remove(position);
            if index.selected.as_deref() == Some(id) {
                index.selected = index.accounts.first().map(|account| account.id.clone());
            }
        }
        self.cache.try_remove_prefix(&cache_prefix(id))?;
        let key = account_key(id);
        let secret = self.secrets.try_get(&key)?;
        if secret.is_some() {
            self.secrets.try_delete(&key)?;
        }
        if let Err(error) = self.write(&index) {
            if let Some(secret) = secret {
                self.secrets.set(&key, &secret)?;
            }
            return Err(error);
        }
        Ok(())
    }

    /// Makes an account the default for new operations.
    pub fn select(&self, id: &str) -> Result<Account, AccountError> {
        let _guard = self.lock()?;
        let mut index = self.read()?;
        let account = find(&mut index, id)?.clone();
        index.selected = Some(account.id.clone());
        self.write(&index)?;
        Ok(account)
    }

    /// Saves the parent child selection for subsequent repositories.
    pub fn select_child(&self, id: &str, child: usize) -> Result<Account, AccountError> {
        self.edit(id, |account| {
            if account.space != Space::Parent {
                return Err(AccountError::ChildSelection);
            }
            account.selected_child = Some(child);
            account.last_sync = None;
            Ok(())
        })
    }

    /// Records a successful sync for the selected child or student account.
    pub fn record_sync(
        &self,
        account: &Account,
        at: DateTime<Utc>,
    ) -> Result<Account, AccountError> {
        self.edit(&account.id, |stored| {
            if stored.selected_child == account.selected_child {
                stored.last_sync = Some(at);
            }
            Ok(())
        })
    }

    fn edit(
        &self,
        id: &str,
        edit: impl FnOnce(&mut Account) -> Result<(), AccountError>,
    ) -> Result<Account, AccountError> {
        let _guard = self.lock()?;
        let mut index = self.read()?;
        let account = find(&mut index, id)?;
        edit(account)?;
        let account = account.clone();
        self.write(&index)?;
        Ok(account)
    }
}

fn find<'a>(index: &'a mut Index, id: &str) -> Result<&'a mut Account, AccountError> {
    index
        .accounts
        .iter_mut()
        .find(|account| account.id == id)
        .ok_or_else(|| AccountError::Unknown(id.into()))
}

fn account_key(id: &str) -> String {
    format!("credential/{id}")
}

pub(crate) fn cache_prefix(id: &str) -> String {
    format!("account/{id}/")
}

mod space_serde {
    use pronote_protocol::Space;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(space: &Space, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(space.page(true))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Space, D::Error> {
        let page = String::deserialize(deserializer)?;
        Space::from_page(&page).ok_or_else(|| serde::de::Error::custom("unknown PRONOTE space"))
    }
}
