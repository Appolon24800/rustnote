//! Account metadata, credential storage, and parent child selection.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    sync::Arc,
};

use chrono::{DateTime, Utc};
use pronote_protocol::{Credentials, Space};
use serde::{Deserialize, Serialize};
use url::Url;

use pronote_store::{Cache, CacheTransaction, SecretStore, StoreError};

use crate::model::{Resource, User};

const INDEX: &str = "accounts/v1";

/// A locally assigned child ID and the metadata needed to resolve it at login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChildIdentity {
    id: uuid::Uuid,
    name: String,
    school: String,
}

impl ChildIdentity {
    /// Returns the local ID used for this child's cache and sync history.
    pub fn id(&self) -> uuid::Uuid {
        self.id
    }

    fn evidence(child: &Resource) -> Option<(&str, &str)> {
        let name = child.reference.label.trim();
        let school = child.school.as_ref()?.label.trim();
        (!name.is_empty() && !school.is_empty()).then_some((name, school))
    }

    /// Resolves the selected child only if its name and school still identify
    /// exactly one valid student resource in the current parent roster.
    pub fn resolve<'a>(&self, user: &'a User) -> Result<&'a Resource, AccountError> {
        let mut matches = user.children.iter().filter(|child| {
            Self::evidence(child) == Some((self.name.as_str(), self.school.as_str()))
        });
        let child = matches.next().ok_or(AccountError::ReselectChild)?;
        if matches.next().is_some()
            || child.reference.kind != Some(4)
            || child.reference.id.is_empty()
            || user.children.iter().any(|entry| {
                let name = entry.reference.label.trim();
                let school = entry.school.as_ref().map(|school| school.label.trim());
                Self::evidence(entry).is_none()
                    && (name.is_empty() || name == self.name)
                    && school.is_none_or(|school| school.is_empty() || school == self.school)
            })
            || user
                .children
                .iter()
                .filter(|entry| entry.reference.id == child.reference.id)
                .count()
                != 1
        {
            return Err(AccountError::ReselectChild);
        }
        Ok(child)
    }
}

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
    /// Verified parent selection. Legacy roster indices are discarded on read.
    #[serde(default)]
    pub child_identity: Option<ChildIdentity>,
    #[serde(default)]
    known_children: Vec<ChildIdentity>,
    /// Last successful sync timestamps by local child ID, or `student`.
    #[serde(default)]
    pub last_sync_by_child: BTreeMap<String, DateTime<Utc>>,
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
    /// The saved child is missing, unverified, or ambiguous in the current roster.
    #[error("select a child again from the current parent roster")]
    ReselectChild,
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
            child_identity: None,
            known_children: Vec::new(),
            last_sync_by_child: BTreeMap::new(),
        }
    }

    /// Resolves an explicit picker index against the current roster and saves
    /// only the durable identity. The index is never persisted or used as a key.
    pub fn choose_child(&mut self, user: &User, index: usize) -> Result<(), AccountError> {
        if self.space != Space::Parent {
            return Err(AccountError::ChildSelection);
        }
        let child = user
            .children
            .get(index)
            .ok_or(AccountError::ReselectChild)?;
        let (name, school) = ChildIdentity::evidence(child).ok_or(AccountError::ReselectChild)?;
        let identity = self
            .known_children
            .iter()
            .find(|saved| (saved.name.as_str(), saved.school.as_str()) == (name, school))
            .cloned();
        let identity = match identity {
            Some(saved) => saved,
            None => ChildIdentity {
                id: uuid::Uuid::new_v4(),
                name: name.into(),
                school: school.into(),
            },
        };
        identity.resolve(user)?;
        if !self.known_children.contains(&identity) {
            self.known_children.push(identity.clone());
        }
        self.child_identity = Some(identity);
        Ok(())
    }

    /// Returns the last successful sync time for the current selection.
    pub fn last_sync(&self) -> Option<DateTime<Utc>> {
        self.sync_partition()
            .ok()
            .and_then(|key| self.last_sync_by_child.get(&key).copied())
    }

    fn sync_partition(&self) -> Result<String, AccountError> {
        if self.space == Space::Parent {
            return self
                .child_identity
                .as_ref()
                .map(|child| child.id.to_string())
                .ok_or(AccountError::ReselectChild);
        }
        Ok("student".into())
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
    #[serde(default)]
    pending_additions: BTreeMap<String, Account>,
    #[serde(default)]
    pending_secret_deletions: BTreeSet<String>,
}

/// Manages the local list of accounts and their selection.
pub struct AccountManager {
    cache: Arc<dyn Cache>,
    secrets: Arc<dyn SecretStore>,
}

impl AccountManager {
    /// Uses the provided cache for metadata and secret store for credentials.
    pub fn new(cache: Arc<dyn Cache>, secrets: Arc<dyn SecretStore>) -> Self {
        let manager = Self { cache, secrets };
        if let Ok(index) = manager.read() {
            for id in index.pending_additions.keys() {
                if let Err(error) = manager.finish_addition(id, None) {
                    log::warn!("account enrollment recovery failed: {error}");
                }
            }
            for id in index.pending_secret_deletions {
                if let Err(error) = manager.finish_removal(&id) {
                    log::warn!("credential cleanup still pending: {error}");
                }
            }
        }
        manager
    }

    fn read(&self) -> Result<Index, AccountError> {
        read_index(self.cache.try_get(INDEX)?)
    }

    fn update<T>(
        &self,
        operation: impl FnOnce(&mut Index, &dyn CacheTransaction) -> Result<T, AccountError>,
    ) -> Result<T, AccountError> {
        let mut operation = Some(operation);
        let mut result = None;
        self.cache.transaction(&mut |tx| {
            let mut index = match read_index(tx.get(INDEX)?) {
                Ok(index) => index,
                Err(error) => {
                    result = Some(Err(error));
                    return Ok(false);
                }
            };
            result = Some(operation.take().expect("transaction callback runs once")(
                &mut index, tx,
            ));
            if result.as_ref().is_some_and(Result::is_ok) {
                let value = serde_json::to_string(&index)
                    .map_err(|_| StoreError::Corrupted("invalid account index".into()))?;
                tx.put(INDEX, &value, Utc::now().timestamp())?;
                Ok(true)
            } else {
                Ok(false)
            }
        })?;
        result.expect("transaction callback runs once")
    }

    /// Returns the accounts saved on this device.
    pub fn list(&self) -> Result<Vec<Account>, AccountError> {
        Ok(self.read()?.accounts)
    }

    /// Returns the selected account if one exists.
    pub fn selected(&self) -> Result<Option<Account>, AccountError> {
        Self::cached_account(self.cache.as_ref(), None)
    }

    /// Returns the local record for the given identifier.
    pub fn get(&self, id: &str) -> Result<Account, AccountError> {
        Self::cached_account(self.cache.as_ref(), Some(id))?
            .ok_or_else(|| AccountError::Unknown(id.into()))
    }

    /// Reads the requested or default account without opening the secret store.
    pub fn cached_account(
        cache: &dyn Cache,
        id: Option<&str>,
    ) -> Result<Option<Account>, AccountError> {
        let index = read_index(cache.try_get(INDEX)?)?;
        let selected = id.or(index.selected.as_deref());
        let account = index
            .accounts
            .into_iter()
            .find(|account| Some(account.id.as_str()) == selected);
        match (account, id) {
            (None, Some(id)) => Err(AccountError::Unknown(id.into())),
            (account, _) => Ok(account),
        }
    }

    /// Adds an account and selects it when there is no current selection.
    pub fn add(
        &self,
        mut account: Account,
        credential: &Credential,
    ) -> Result<Account, AccountError> {
        account.instance_url = account.root_url()?.to_string();
        let secret = serde_json::to_string(credential).map_err(|_| AccountError::Data)?;
        self.update(|index, tx| {
            if index.accounts.iter().any(|entry| entry.id == account.id)
                || tx.get(&removed_key(&account.id))?.is_some()
                || index
                    .pending_additions
                    .get(&account.id)
                    .is_some_and(|pending| pending != &account)
            {
                return Err(StoreError::Unavailable("account ID already used".into()).into());
            }
            index
                .pending_additions
                .insert(account.id.clone(), account.clone());
            Ok(())
        })?;
        self.finish_addition(&account.id, Some(&secret))?
            .ok_or(AccountError::Unknown(account.id))
    }

    fn finish_addition(
        &self,
        id: &str,
        secret: Option<&str>,
    ) -> Result<Option<Account>, AccountError> {
        self.update(|index, _| {
            let Some(account) = index.pending_additions.get(id) else {
                return Ok(index
                    .accounts
                    .iter()
                    .find(|account| account.id == id)
                    .cloned());
            };
            let key = account_key(id);
            match secret {
                Some(secret) => self.secrets.set(&key, secret)?,
                None => {
                    let Some(stored) = self.secrets.try_get(&key)? else {
                        return Ok(None);
                    };
                    serde_json::from_str::<Credential>(&stored).map_err(|_| AccountError::Data)?;
                }
            }
            let account = account.clone();
            index.pending_additions.remove(id);
            index.selected.get_or_insert_with(|| account.id.clone());
            index.accounts.push(account.clone());
            Ok(Some(account))
        })
    }

    /// Loads the secret needed to sign in to a local account.
    pub fn credential(&self, id: &str) -> Result<Credential, AccountError> {
        self.get(id)?;
        let value = self
            .secrets
            .try_get(&account_key(id))?
            .ok_or_else(|| AccountError::MissingCredential(id.into()))?;
        serde_json::from_str(&value).map_err(|_| AccountError::Data)
    }

    /// Replaces the credential of a saved account and keeps its record: its
    /// children identities, its cached resources and its history of syncs.
    pub fn replace_credential(
        &self,
        id: &str,
        credential: &Credential,
    ) -> Result<Account, AccountError> {
        let secret = serde_json::to_string(credential).map_err(|_| AccountError::Data)?;
        self.update(|index, _| {
            let account = find(index, id)?.clone();
            self.secrets.set(&account_key(id), &secret)?;
            Ok(account)
        })
    }

    /// Removes an account, its cached resources, and its credential.
    pub fn remove(&self, id: &str) -> Result<(), AccountError> {
        self.update(|index, tx| {
            if let Some(position) = index.accounts.iter().position(|account| account.id == id) {
                index.accounts.remove(position);
                if index.selected.as_deref() == Some(id) {
                    index.selected = index.accounts.first().map(|account| account.id.clone());
                }
            } else if index.pending_additions.remove(id).is_none()
                && tx.get(&removed_key(id))?.is_none()
            {
                return Err(AccountError::Unknown(id.into()));
            }
            tx.remove_prefix(&cache_prefix(id))?;
            tx.put(&removed_key(id), "removed", Utc::now().timestamp())?;
            index.pending_secret_deletions.insert(id.into());
            Ok(())
        })?;
        self.finish_removal(id)
    }

    fn finish_removal(&self, id: &str) -> Result<(), AccountError> {
        self.secrets.try_delete(&account_key(id))?;
        self.update(|index, _| {
            index.pending_secret_deletions.remove(id);
            Ok(())
        })
    }

    /// Makes an account the default for new operations.
    pub fn select(&self, id: &str) -> Result<Account, AccountError> {
        self.update(|index, _| {
            let account = find(index, id)?.clone();
            index.selected = Some(account.id.clone());
            Ok(account)
        })
    }

    /// Saves the parent child selection for subsequent repositories.
    pub fn select_child(
        &self,
        id: &str,
        user: &User,
        child: usize,
    ) -> Result<Account, AccountError> {
        self.edit(id, |account| account.choose_child(user, child))
    }

    /// Returns an account for a one-off child override and saves that child's cache identity.
    pub fn account_for_child(
        &self,
        id: &str,
        user: &User,
        child: usize,
    ) -> Result<Account, AccountError> {
        self.update(|index, _| {
            let account = find(index, id)?;
            let selected = account.child_identity.clone();
            account.choose_child(user, child)?;
            let temporary_selection = account.clone();
            account.child_identity = selected;
            Ok(temporary_selection)
        })
    }

    /// Records a successful sync for the selected child or student account.
    pub fn record_sync(
        &self,
        account: &Account,
        at: DateTime<Utc>,
    ) -> Result<Account, AccountError> {
        let key = account.sync_partition()?;
        self.edit(&account.id, |stored| {
            let last = stored.last_sync_by_child.entry(key).or_insert(at);
            *last = (*last).max(at);
            Ok(())
        })
    }

    fn edit(
        &self,
        id: &str,
        edit: impl FnOnce(&mut Account) -> Result<(), AccountError>,
    ) -> Result<Account, AccountError> {
        self.update(|index, _| {
            let account = find(index, id)?;
            edit(account)?;
            Ok(account.clone())
        })
    }
}

fn read_index(entry: Option<(String, i64)>) -> Result<Index, AccountError> {
    let mut index: Index = entry
        .map(|(value, _)| serde_json::from_str(&value).map_err(|_| AccountError::Data))
        .transpose()?
        .unwrap_or_default();
    for account in &mut index.accounts {
        account.instance_url = account.root_url()?.to_string();
    }
    Ok(index)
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

pub(crate) fn removed_key(id: &str) -> String {
    format!("removed-account/{id}")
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
