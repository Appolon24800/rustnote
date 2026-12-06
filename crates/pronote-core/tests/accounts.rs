use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use chrono::Utc;
use pronote_core::{
    accounts::{Account, AccountError, AccountManager, Credential},
    parse,
};
use pronote_protocol::Space;
use pronote_store::{Cache, MemorySecretStore, SecretStore, SqliteCache, StoreError};
use serde_json::json;

#[test]
fn saves_metadata_and_secrets_separately_and_switches_accounts() {
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    let secrets = Arc::new(MemorySecretStore::default());
    let manager = AccountManager::new(cache.clone(), secrets.clone());
    let student = Account::new(
        "Student",
        Space::Student,
        "https://test.invalid/pronote",
        "student",
    );
    let parent = Account::new(
        "Parent",
        Space::Parent,
        "https://test.invalid/pronote/mobile.parent.html?x=3",
        "parent",
    );
    let password = Credential::Password("example password".into());
    let token = Credential::MobileToken {
        token: "example token".into(),
        application_uuid: "application".into(),
    };
    assert!(manager.selected().unwrap().is_none());
    let student = manager.add(student, &password).unwrap();
    assert_eq!(manager.selected().unwrap().as_ref(), Some(&student));
    let parent = manager.add(parent, &token).unwrap();
    assert_eq!(
        manager.list().unwrap(),
        vec![student.clone(), parent.clone()]
    );
    assert_eq!(manager.credential(&student.id).unwrap(), password);
    assert_eq!(manager.credential(&parent.id).unwrap(), token);
    let metadata = cache.get("accounts/v1").unwrap().0;
    assert!(!metadata.contains("example"));
    assert!(!metadata.contains("?x=3"));
    assert_eq!(
        parent.mobile_url().unwrap().as_str(),
        "https://test.invalid/pronote/mobile.parent.html"
    );
    assert_eq!(
        student.mobile_url().unwrap().as_str(),
        "https://test.invalid/pronote/mobile.eleve.html"
    );
    manager.select(&parent.id).unwrap();
    let roster = parse::user(&json!({"ressource": {"listeRessources": [
        {"N": "one", "G": 4, "L": "Pat Child", "Etablissement": {"L": "School"}},
        {"N": "two", "G": 4, "L": "Sam Child", "Etablissement": {"L": "School"}}
    ]}}));
    let child = manager.select_child(&parent.id, &roster, 1).unwrap();
    let now = Utc::now();
    manager.record_sync(&child, now).unwrap();
    let selected = manager.selected().unwrap().unwrap();
    assert_eq!(selected.child_identity, child.child_identity);
    assert_eq!(selected.last_sync(), Some(now));
    let first_override = manager.account_for_child(&parent.id, &roster, 0).unwrap();
    let second_override = manager.account_for_child(&parent.id, &roster, 0).unwrap();
    assert_eq!(
        first_override.child_identity,
        second_override.child_identity
    );
    assert_ne!(first_override.child_identity, child.child_identity);
    assert_eq!(
        manager.selected().unwrap().unwrap().child_identity,
        child.child_identity
    );
    assert_eq!(
        manager
            .select_child(&parent.id, &roster, 0)
            .unwrap()
            .last_sync(),
        None
    );
    let again = manager.select_child(&parent.id, &roster, 1).unwrap();
    assert_eq!(again.child_identity, child.child_identity);
    assert_eq!(again.last_sync(), Some(now));
    assert!(manager.select_child(&student.id, &roster, 0).is_err());
    assert!(matches!(
        manager.select_child(&parent.id, &roster, 3),
        Err(AccountError::ReselectChild)
    ));
    let key = format!("account/{}/child/1/home", parent.id);
    cache.put(&key, "cached", 1).unwrap();
    manager.remove(&parent.id).unwrap();
    assert!(cache.get(&key).is_none());
    assert!(secrets.get(&format!("credential/{}", parent.id)).is_none());
    assert_eq!(manager.selected().unwrap().as_ref(), Some(&student));
}

#[derive(Default)]
struct FallibleSecrets {
    inner: MemorySecretStore,
    unavailable: AtomicBool,
}

impl SecretStore for FallibleSecrets {
    fn get(&self, key: &str) -> Option<String> {
        self.inner.get(key)
    }

    fn set(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.inner.set(key, value)
    }

    fn delete(&self, key: &str) {
        self.inner.delete(key);
    }

    fn clear(&self) {
        self.inner.clear();
    }

    fn try_delete(&self, key: &str) -> Result<(), StoreError> {
        if self.unavailable.load(Ordering::SeqCst) {
            return Err(StoreError::Unavailable("locked".into()));
        }
        self.inner.try_delete(key)
    }
}

#[test]
fn retries_credential_cleanup_after_reopening_the_account_manager() {
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    let secrets = Arc::new(FallibleSecrets::default());
    let manager = AccountManager::new(cache.clone(), secrets.clone());
    let account = Account::new(
        "School",
        Space::Student,
        "https://school.invalid/",
        "student",
    );
    let id = account.id.clone();
    manager
        .add(account, &Credential::Password("secret".into()))
        .unwrap();
    secrets.unavailable.store(true, Ordering::SeqCst);
    assert!(matches!(manager.remove(&id), Err(AccountError::Store(_))));
    assert!(manager.selected().unwrap().is_none());
    assert!(secrets.get(&format!("credential/{id}")).is_some());
    let before = cache.get("accounts/v1").unwrap();
    assert!(AccountManager::cached_account(cache.as_ref(), None)
        .unwrap()
        .is_none());
    assert!(matches!(
        AccountManager::cached_account(cache.as_ref(), Some(&id)),
        Err(AccountError::Unknown(_))
    ));
    assert_eq!(cache.get("accounts/v1").unwrap(), before);

    secrets.unavailable.store(false, Ordering::SeqCst);
    let restarted = AccountManager::new(cache, secrets.clone());
    assert!(restarted.selected().unwrap().is_none());
    assert!(secrets.get(&format!("credential/{id}")).is_none());
}

#[test]
fn recovers_an_account_after_the_credential_write_commits_first() {
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    let secrets = Arc::new(MemorySecretStore::default());
    let pending = Account::new(
        "School",
        Space::Student,
        "https://school.invalid/",
        "student",
    );
    let id = pending.id.clone();
    let credential = Credential::Password("secret".into());
    cache
        .put(
            "accounts/v1",
            &json!({"accounts": [], "selected": null,
        "pending_additions": {(id.clone()): pending}})
            .to_string(),
            0,
        )
        .unwrap();
    let manager = AccountManager::new(cache.clone(), secrets.clone());
    assert!(manager.selected().unwrap().is_none());
    secrets
        .set(
            &format!("credential/{id}"),
            &serde_json::to_string(&credential).unwrap(),
        )
        .unwrap();
    let reopened = AccountManager::new(cache, secrets);
    assert_eq!(reopened.selected().unwrap().unwrap().id, id);
    assert_eq!(reopened.credential(&id).unwrap(), credential);
}

#[test]
fn a_replaced_credential_keeps_the_record_of_the_account() {
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    let secrets = Arc::new(MemorySecretStore::default());
    let manager = AccountManager::new(cache, secrets);
    let account = Account::new(
        "Student",
        Space::Student,
        "https://test.invalid/pronote",
        "student",
    );
    let saved = manager
        .add(account, &Credential::Password("first password".into()))
        .unwrap();
    let token = Credential::MobileToken {
        token: "token of a sign-in".into(),
        application_uuid: "application".into(),
    };

    // The instance accepted a credential that changed: the record stays.
    let kept = manager.replace_credential(&saved.id, &token).unwrap();
    assert_eq!(kept, saved);
    assert_eq!(manager.list().unwrap(), vec![saved.clone()]);
    assert_eq!(manager.credential(&saved.id).unwrap(), token);
    assert!(matches!(
        manager.replace_credential("missing", &token),
        Err(AccountError::Unknown(id)) if id == "missing"
    ));
}
