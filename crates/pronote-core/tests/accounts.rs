use std::sync::Arc;

use chrono::Utc;
use pronote_core::accounts::{Account, AccountManager, Credential};
use pronote_protocol::Space;
use pronote_store::{Cache, MemorySecretStore, SecretStore, SqliteCache};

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
    manager.add(student.clone(), &password).unwrap();
    assert_eq!(manager.selected().unwrap().as_ref(), Some(&student));
    manager.add(parent.clone(), &token).unwrap();
    assert_eq!(
        manager.list().unwrap(),
        vec![student.clone(), parent.clone()]
    );
    assert_eq!(manager.credential(&student.id).unwrap(), password);
    assert_eq!(manager.credential(&parent.id).unwrap(), token);
    let metadata = cache.get("accounts/v1").unwrap().0;
    assert!(!metadata.contains("example"));
    assert_eq!(
        parent.mobile_url().unwrap().as_str(),
        "https://test.invalid/pronote/mobile.parent.html"
    );
    assert_eq!(
        student.mobile_url().unwrap().as_str(),
        "https://test.invalid/pronote/mobile.eleve.html"
    );
    manager.select(&parent.id).unwrap();
    let child = manager.select_child(&parent.id, 1).unwrap();
    let now = Utc::now();
    manager.record_sync(&child, now).unwrap();
    let selected = manager.selected().unwrap().unwrap();
    assert_eq!(selected.selected_child, Some(1));
    assert_eq!(selected.last_sync, Some(now));
    assert!(manager.select_child(&student.id, 0).is_err());
    let key = format!("account/{}/child/1/home", parent.id);
    cache.put(&key, "cached", 1).unwrap();
    manager.remove(&parent.id).unwrap();
    assert!(cache.get(&key).is_none());
    assert!(secrets.get(&format!("credential/{}", parent.id)).is_none());
    assert_eq!(manager.selected().unwrap().as_ref(), Some(&student));
}
