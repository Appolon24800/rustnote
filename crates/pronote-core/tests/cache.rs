use std::{
    future::Future,
    path::PathBuf,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc,
    },
    task::{Context, Poll, Waker},
};

use async_trait::async_trait;
use chrono::NaiveDate;
use pronote_core::{
    accounts::{Account, AccountManager, Credential},
    api::PronoteApi,
    fixtures::FixtureApi,
    model::Reference,
    repository::{Freshness, Repository, RepositoryError},
};
use pronote_protocol::{Error, InstanceParams, Request, Space};
use pronote_store::{Cache, CacheTransaction, MemorySecretStore, SqliteCache, StoreError};
use serde_json::Value;
use tokio::sync::Notify;

struct TestApi {
    fixtures: FixtureApi,
    gate: Notify,
    mode: AtomicU8,
}

impl TestApi {
    fn new() -> Arc<Self> {
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        Arc::new(Self {
            fixtures: FixtureApi::open(fixtures, Space::Student).unwrap(),
            gate: Notify::new(),
            mode: AtomicU8::default(),
        })
    }
}

#[async_trait]
impl PronoteApi for TestApi {
    async fn call(&self, request: Request, member: Option<&Reference>) -> Result<Value, Error> {
        match self.mode.load(Ordering::SeqCst) {
            1 if request.function == "PageAccueil" => self.gate.notified().await,
            2 if request.function == "PageAccueil" => {
                return Err(Error::Transport("simulated network loss".into()))
            }
            3 if request.function == "PageAccueil" => {
                return Err(Error::Http {
                    status: 403,
                    body: "denied".into(),
                })
            }
            4 if request.function == "PageEmploiDuTemps" => self.gate.notified().await,
            5 if request.function == "PageAccueil" => {
                self.gate.notified().await;
                return Err(Error::Transport("simulated network loss".into()));
            }
            _ => {}
        }
        self.fixtures.call(request, member).await
    }

    async fn params(&self) -> InstanceParams {
        self.fixtures.params().await
    }
    async fn user_params(&self) -> Value {
        self.fixtures.user_params().await
    }
    fn space(&self) -> Space {
        Space::Student
    }
}

fn account() -> Account {
    Account::new(
        "School",
        Space::Student,
        "https://school.invalid/pronote/",
        "user",
    )
}

#[tokio::test]
async fn adapters_must_opt_in_to_sending_session_bound_requests() {
    let api = TestApi::new();
    let result = api
        .call_once_at_generation(0, Request::new("PageAccueil", 7, Value::Null), None)
        .await;
    assert!(matches!(result, Err(Error::Unsupported(_))));
    assert_eq!(api.fixtures.request_count(), 0);
}

#[tokio::test]
async fn cache_only_ignores_network_lock_and_forced_reads_share_one_flight() {
    let api = TestApi::new();
    let account = account();
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    let left = Repository::new(account.clone(), cache.clone(), api.clone()).unwrap();
    let right = Repository::new(account.clone(), cache.clone(), api.clone()).unwrap();
    left.refresh_home().await.unwrap();
    api.mode.store(1, Ordering::SeqCst);

    let mut refresh_left = std::pin::pin!(left.refresh_home());
    let mut refresh_right = std::pin::pin!(right.refresh_home());
    let mut context = Context::from_waker(Waker::noop());
    assert!(matches!(
        refresh_left.as_mut().poll(&mut context),
        Poll::Pending
    ));
    assert!(matches!(
        refresh_right.as_mut().poll(&mut context),
        Poll::Pending
    ));
    assert!(matches!(
        std::pin::pin!(right.offline_view().home())
            .as_mut()
            .poll(&mut context),
        Poll::Ready(Ok(_))
    ));
    let independent = right.refresh_timetable_week(4).await.unwrap();
    assert!(!independent.data.lessons.is_empty());
    api.gate.notify_waiters();
    assert_eq!(
        refresh_left.await.unwrap().fetched_at,
        refresh_right.await.unwrap().fetched_at
    );
    assert_eq!(api.fixtures.request_count(), 3);

    let other_api = TestApi::new();
    let other = Repository::new(account.clone(), cache.clone(), other_api.clone()).unwrap();
    let mut refresh_left = std::pin::pin!(left.refresh_home());
    assert!(matches!(
        refresh_left.as_mut().poll(&mut context),
        Poll::Pending
    ));
    let mut different_session = std::pin::pin!(other.refresh_home());
    assert!(matches!(
        different_session.as_mut().poll(&mut context),
        Poll::Ready(Ok(_))
    ));
    assert_eq!(other_api.fixtures.request_count(), 1);
    api.gate.notify_waiters();
    refresh_left.await.unwrap();

    let key = format!("account/{}/data-v2/2026-08-31/initial/home", account.id);
    let (cached, _) = cache.get(&key).unwrap();
    cache.put(&key, &cached, 1_700_000_000).unwrap();
    api.mode.store(2, Ordering::SeqCst);
    let stale = right.home().await.unwrap();
    assert_eq!(stale.freshness, Freshness::Stale(stale.fetched_at));
    assert!(stale
        .refresh_error
        .unwrap()
        .contains("simulated network loss"));
    api.mode.store(3, Ordering::SeqCst);
    assert!(right.home().await.is_err());
}

#[tokio::test]
async fn stale_worker_cannot_overwrite_a_snapshot_or_resurrect_a_removed_account() {
    let slow = TestApi::new();
    let fast = TestApi::new();
    let account = account();
    let path =
        std::env::temp_dir().join(format!("rustnote-worker-{}.sqlite3", uuid::Uuid::new_v4()));
    let cache = Arc::new(SqliteCache::open(&path).unwrap());
    let manager = AccountManager::new(cache.clone(), Arc::new(MemorySecretStore::default()));
    manager
        .add(account.clone(), &Credential::Password("secret".into()))
        .unwrap();
    let left = Repository::new(account.clone(), cache.clone(), slow.clone()).unwrap();
    let right = Repository::new(
        account.clone(),
        Arc::new(SqliteCache::open(&path).unwrap()),
        fast,
    )
    .unwrap();
    let date = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    slow.mode.store(4, Ordering::SeqCst);
    let mut poll = std::pin::pin!(left.sync(date));
    let mut context = Context::from_waker(Waker::noop());
    assert!(matches!(poll.as_mut().poll(&mut context), Poll::Pending));
    right.sync(date).await.unwrap();
    slow.mode.store(0, Ordering::SeqCst);
    slow.gate.notify_waiters();
    assert!(matches!(poll.await, Err(RepositoryError::ConcurrentSync)));

    slow.mode.store(1, Ordering::SeqCst);
    let mut refresh = std::pin::pin!(left.refresh_home());
    assert!(matches!(refresh.as_mut().poll(&mut context), Poll::Pending));
    manager.remove(&account.id).unwrap();
    slow.gate.notify_waiters();
    assert!(matches!(refresh.await, Err(RepositoryError::Removed)));
    assert!(matches!(
        right.sync(date).await,
        Err(RepositoryError::Removed)
    ));
    assert!(cache
        .get(&format!("account/{}/sync/v3", account.id))
        .is_none());
    std::fs::remove_file(path).unwrap();
}

struct NoWrites(SqliteCache);

impl Cache for NoWrites {
    fn get(&self, key: &str) -> Option<(String, i64)> {
        self.0.get(key)
    }
    fn put(&self, _: &str, _: &str, _: i64) -> Result<(), StoreError> {
        unreachable!()
    }
    fn remove(&self, key: &str) {
        self.0.remove(key);
    }
    fn remove_prefix(&self, prefix: &str) {
        self.0.remove_prefix(prefix);
    }
    fn clear(&self) -> Result<(), StoreError> {
        self.0.clear()
    }
    fn transaction(
        &self,
        _: &mut dyn FnMut(&dyn CacheTransaction) -> Result<bool, StoreError>,
    ) -> Result<(), StoreError> {
        Err(StoreError::Unavailable("write failed".into()))
    }
}

#[tokio::test]
async fn live_data_survives_cache_persistence_failure() {
    let api = TestApi::new();
    let cache = Arc::new(NoWrites(SqliteCache::in_memory().unwrap()));
    let repo = Repository::new(account(), cache, api).unwrap();
    let home = repo.refresh_home().await.unwrap();
    assert!(!home.data.timetable.lessons.is_empty());
    assert!(home
        .cache_error
        .as_deref()
        .unwrap()
        .contains("write failed"));
}

#[tokio::test]
async fn invalidation_discards_a_response_already_in_flight() {
    let api = TestApi::new();
    let account = account();
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    let repo = Repository::new(account.clone(), cache.clone(), api.clone()).unwrap();
    repo.refresh_home().await.unwrap();
    api.mode.store(1, Ordering::SeqCst);
    let mut refresh = std::pin::pin!(repo.refresh_home());
    let mut context = Context::from_waker(Waker::noop());
    assert!(matches!(refresh.as_mut().poll(&mut context), Poll::Pending));
    cache
        .put(
            &format!("account/{}/metadata/invalidation", account.id),
            "write",
            1,
        )
        .unwrap();
    api.gate.notify_waiters();
    assert!(matches!(
        refresh.await,
        Err(RepositoryError::RefreshSuperseded)
    ));
    assert!(repo.offline_view().home().await.is_err());
}

#[tokio::test]
async fn invalidation_prevents_stale_fallback_after_transport_failure() {
    let api = TestApi::new();
    let account = account();
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    let repo = Repository::new(account.clone(), cache.clone(), api.clone()).unwrap();
    repo.refresh_home().await.unwrap();
    let key = format!("account/{}/data-v2/2026-08-31/initial/home", account.id);
    let (cached, _) = cache.get(&key).unwrap();
    cache.put(&key, &cached, 1_700_000_000).unwrap();
    api.mode.store(5, Ordering::SeqCst);
    let mut refresh = std::pin::pin!(repo.home());
    let mut context = Context::from_waker(Waker::noop());
    assert!(matches!(refresh.as_mut().poll(&mut context), Poll::Pending));
    cache
        .put(
            &format!("account/{}/metadata/invalidation", account.id),
            "write",
            1,
        )
        .unwrap();
    api.gate.notify_waiters();
    assert!(matches!(
        refresh.await,
        Err(RepositoryError::RefreshSuperseded)
    ));
}

#[tokio::test]
async fn malformed_snapshot_rebaselines_without_alerting_on_existing_rows() {
    let account = account();
    let cache = Arc::new(SqliteCache::in_memory().unwrap());
    cache
        .put(&format!("account/{}/sync/v3", account.id), "{broken", 1)
        .unwrap();
    let repo = Repository::new(account, cache, TestApi::new()).unwrap();
    let day = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    let outcome = repo.sync(day).await.unwrap();
    assert!(outcome.observed.contains(&"grades".into()));
    assert!(outcome.changes.is_empty());
    assert!(repo.pending_notifications().unwrap().is_empty());
}
