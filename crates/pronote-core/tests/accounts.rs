use std::sync::Arc;

use chrono::Utc;
use pronote_core::{
    accounts::{Account, AccountError, AccountManager, Credential},
    parse,
};
use pronote_protocol::Space;
use pronote_store::{Cache, MemorySecretStore, SecretStore, SqliteCache};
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
