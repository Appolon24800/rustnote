//! Refreshes the saved accounts in the background and reports what changed.
//!
//! [`run`] is the one entry the Android worker and the app share. It reads
//! the accounts from the app's own stores through [`Services`], signs in
//! once per account, refreshes the student of the account and every child of
//! a parent account through `pronote-core`, and hands one notification per
//! change to [`Services::notify`].
//!
//! A run sends at most [`REQUEST_BUDGET`] requests per account. The sign-in
//! counts for [`SIGN_IN_REQUESTS`] and every data request for one. When a
//! parent account has more children than the budget covers, the children the
//! run did not reach come first in the next run.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime};
use pronote_core::{
    accounts::{Account, AccountError, AccountManager, Credential},
    api::{PronoteApi, SessionApi},
    model::{
        Discussion, Evaluation, Grade, GradeMark, Homework, Lesson, Reference, SchoolEvent,
        SchoolEventKind, Subject, User,
    },
    parse,
    repository::{Repository, RepositoryError},
    sync::{Change, PendingNotification, SyncResult},
};
use pronote_protocol::session::SessionOptions;
use pronote_protocol::{
    transport, Error, InstanceParams, Request, Session, SessionConfig, Space, Transport,
};
use pronote_store::Cache;
use serde_json::Value;

use super::saved_sign_in;
use super::{Channel, Notification, Route, Services};
use crate::app::provider::{NotificationTarget, SchoolRoute, Scope};

/// Requests one account may send in a run, sign-in included.
pub const REQUEST_BUDGET: usize = 40;
/// Requests of a sign-in: the espace page, `FonctionParametres`,
/// `Identification`, `Authentification` and `ParametresUtilisateur`.
const SIGN_IN_REQUESTS: usize = 5;
/// Start of the message that refuses a request once the budget is spent. The
/// resources a refresh could not read reach this module as text, so this is
/// how a refusal is told from a real failure.
const SPENT: &str = "the request budget of the background sync is spent";
/// Characters kept from one line of a description.
const LINE: usize = 120;

/// What the caller should do after a run.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Every account was refreshed, as far as the budget allowed.
    #[default]
    Done,
    /// The network or the server stopped a refresh. A later run can finish it.
    Retry,
    /// A store or a saved account is unusable. A later run fails the same way.
    Failed,
}

impl Outcome {
    /// Merges the outcomes of two parts of a run. A retry covers a failure:
    /// the refused account is reported again at the next attempt, and the
    /// others must not wait for it.
    fn combine(self, other: Self) -> Self {
        if self == Self::Retry || other == Self::Retry {
            Self::Retry
        } else if self == Self::Failed || other == Self::Failed {
            Self::Failed
        } else {
            self
        }
    }

    /// The value the Android worker reads: `0` done, `1` to try again
    /// later, `2` failed.
    pub fn code(self) -> i32 {
        match self {
            Self::Done => 0,
            Self::Retry => 1,
            Self::Failed => 2,
        }
    }
}

/// What a run did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// What the caller should do next.
    pub outcome: Outcome,
    /// Accounts that signed in.
    pub accounts: usize,
    /// Students refreshed: the student of each account and every child.
    pub students: usize,
    /// Notifications the platform accepted.
    pub notifications: usize,
    /// Requests charged to the budget, including sign-ins.
    pub requests: usize,
    /// Accounts the instance refused to sign in. The user has to sign in to
    /// them again; a notification told them so.
    pub rejected: Vec<String>,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?}, {} accounts, {} students, {} notifications, {} requests",
            self.outcome, self.accounts, self.students, self.notifications, self.requests
        )?;
        if !self.rejected.is_empty() {
            write!(f, ", refused: {}", self.rejected.join(", "))?;
        }
        Ok(())
    }
}

/// Counts the requests sent for one account.
struct Budget {
    limit: usize,
    left: AtomicUsize,
    /// A request failed for a reason a later run can overcome.
    interrupted: AtomicBool,
}

impl Budget {
    fn new(limit: usize) -> Self {
        Self {
            limit,
            left: AtomicUsize::new(limit),
            interrupted: AtomicBool::new(false),
        }
    }

    /// Takes `count` requests. `false` leaves them unsent.
    fn take(&self, count: usize) -> bool {
        let mut left = self.left.load(Ordering::Acquire);
        loop {
            let Some(after) = left.checked_sub(count) else {
                return false;
            };
            match self
                .left
                .compare_exchange_weak(left, after, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => return true,
                Err(current) => left = current,
            }
        }
    }

    fn left(&self) -> usize {
        self.left.load(Ordering::Acquire)
    }

    fn spent(&self) -> usize {
        self.limit - self.left()
    }
}

/// The session of an account that signed in, with the students it refreshes.
struct SignedIn {
    api: Arc<dyn PronoteApi>,
    user: User,
    rotated: Option<Credential>,
}

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Opens a session for an account.
trait SignIn: Send + Sync {
    /// Signs in with the saved credential. Every request the session sends
    /// later takes one from `budget`.
    fn sign_in<'a>(
        &'a self,
        account: &'a Account,
        credential: &'a Credential,
        budget: Arc<Budget>,
    ) -> BoxFuture<'a, Result<SignedIn, Error>>;
}

/// Opens the session of an account over the network: the information file of
/// the instance and its espace page.
pub(crate) async fn open_session(
    account: &Account,
    credential: &Credential,
    transport: Arc<dyn Transport>,
) -> Result<Session, Error> {
    let url = account
        .mobile_url()
        .map_err(|_| Error::Protocol("the address of the account cannot be requested".into()))?;
    // An account with a mobile token opens its page with the flag of a direct
    // sign-in, as the sign-in of the interface does. An instance that
    // delegates its login to an ENT would otherwise send the session away.
    let options = SessionOptions {
        bypass_cas: matches!(credential, Credential::MobileToken { .. }),
        ..SessionOptions::default()
    };
    Session::open_with(
        SessionConfig {
            url,
            space: account.space,
            mobile: true,
            user_agent: transport::DEFAULT_USER_AGENT.into(),
            accept_language: pronote_i18n::accept_language(),
            transport,
        },
        &options,
    )
    .await
}

/// Signs in to the instance of each account over the network.
struct Network;

impl SignIn for Network {
    fn sign_in<'a>(
        &'a self,
        account: &'a Account,
        credential: &'a Credential,
        budget: Arc<Budget>,
    ) -> BoxFuture<'a, Result<SignedIn, Error>> {
        Box::pin(async move {
            // No browser opened this session, so it sends the agent of a
            // current browser and not the one of the in-app browser.
            let agent = transport::DEFAULT_USER_AGENT;
            let transport = Arc::new(
                transport::ReqwestTransportBuilder::new()
                    .user_agent(agent)
                    .accept_language(pronote_i18n::accept_language())
                    .build()?,
            );
            let mut session = open_session(account, credential, transport).await?;
            let info = session
                .login(&account.protocol_credentials(credential))
                .await?;
            if info.needs_pin {
                return Err(Error::PinRequired);
            }
            let rotated = saved_sign_in::rotated_token(&session, credential);
            let api = Arc::new(SessionApi::new(session, account.space).without_reconnect());
            let mut signed = SignedIn::open(api, budget).await;
            signed.rotated = rotated;
            Ok(signed)
        })
    }
}

impl SignedIn {
    /// Lists the students of a signed-in account and starts counting its
    /// requests.
    async fn open(api: Arc<dyn PronoteApi>, budget: Arc<Budget>) -> Self {
        let user = parse::user(&api.user_params().await);
        Self {
            api: Arc::new(Metered { api, budget }),
            user,
            rotated: None,
        }
    }
}

/// Whether a later run can succeed where `error` stopped this one.
fn transient(error: &Error) -> bool {
    match error {
        // A session that the instance ended, or whose numbering and keys
        // stopped matching, is left as it is: the next run signs in again
        // and builds its references from that session. A reply that cannot
        // be read is often a transfer that stopped short, so it is read
        // again; the background sync sends reads only.
        Error::Transport(_)
        | Error::RateLimited(_)
        | Error::SessionExpired
        | Error::ServerSessionExpired { .. }
        | Error::Crypto(_)
        | Error::Desynchronized { .. }
        | Error::StaleReference
        | Error::StaleReferenceOnServer { .. }
        | Error::MalformedReply { .. } => true,
        Error::Http { status, .. } => matches!(status, 408 | 429 | 500..=599),
        // A destination the transport refuses and a reply over its budget
        // come back the same way on a later run. So does a write whose
        // outcome the server did not confirm: a later run never sends it
        // again.
        Error::Server { .. }
        | Error::AuthFailed(_)
        | Error::IpSuspended
        | Error::Protocol(_)
        | Error::Unsupported(_)
        | Error::Refused(_)
        | Error::PinRequired
        | Error::InvalidPin
        | Error::UnsafeDestination
        | Error::RedirectLimit
        | Error::ResponseTooLarge { .. }
        | Error::WriteOutcomeUnknown { .. }
        | Error::WriteCancelled { .. }
        | Error::DeviceRegistrationRequired
        | Error::ReEnrollmentRequired => false,
    }
}

/// A signed-in API whose every request takes one from a budget. It also
/// remembers a request that failed for a reason a later run can overcome:
/// the refresh keeps going after such a failure and reports it as text only.
struct Metered {
    api: Arc<dyn PronoteApi>,
    budget: Arc<Budget>,
}

impl Metered {
    async fn send(
        &self,
        request: impl Future<Output = Result<Value, Error>>,
    ) -> Result<Value, Error> {
        if !self.budget.take(1) {
            return Err(Error::Transport(SPENT.to_owned()));
        }
        let result = request.await;
        if result.as_ref().is_err_and(transient) {
            self.budget.interrupted.store(true, Ordering::Release);
        }
        result
    }
}

// The signatures are the ones `#[async_trait]` gave `PronoteApi`.
impl PronoteApi for Metered {
    fn call<'life0, 'life1, 'async_trait>(
        &'life0 self,
        request: Request,
        member: Option<&'life1 Reference>,
    ) -> Pin<Box<dyn Future<Output = Result<Value, Error>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
    {
        Box::pin(self.send(self.api.call(request, member)))
    }

    fn generation(&self) -> u64 {
        self.api.generation()
    }

    fn call_at_generation<'life0, 'life1, 'async_trait>(
        &'life0 self,
        generation: u64,
        request: Request,
        member: Option<&'life1 Reference>,
    ) -> Pin<Box<dyn Future<Output = Result<Value, Error>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
    {
        Box::pin(self.send(self.api.call_at_generation(generation, request, member)))
    }

    fn call_once_at_generation<'life0, 'life1, 'async_trait>(
        &'life0 self,
        generation: u64,
        request: Request,
        member: Option<&'life1 Reference>,
    ) -> Pin<Box<dyn Future<Output = Result<Value, Error>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        'life1: 'async_trait,
    {
        Box::pin(
            self.send(
                self.api
                    .call_once_at_generation(generation, request, member),
            ),
        )
    }

    fn params<'life0, 'async_trait>(
        &'life0 self,
    ) -> Pin<Box<dyn Future<Output = InstanceParams> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
    {
        Box::pin(async move { self.api.params().await })
    }

    fn user_params<'life0, 'async_trait>(
        &'life0 self,
    ) -> Pin<Box<dyn Future<Output = Value> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
    {
        Box::pin(async move { self.api.user_params().await })
    }

    fn space(&self) -> Space {
        self.api.space()
    }
}

/// Refreshes every saved account now, as the background worker does.
///
/// Calls wait for each other: two runs at once would read the same snapshots
/// and report every change twice.
pub async fn run(services: &Arc<dyn Services>) -> Report {
    refresh_all(
        services,
        &Network,
        Local::now().date_naive(),
        REQUEST_BUDGET,
    )
    .await
}

static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn refresh_all(
    services: &Arc<dyn Services>,
    sign_in: &dyn SignIn,
    today: NaiveDate,
    budget: usize,
) -> Report {
    let _one_at_a_time = RUNNING.lock().await;
    let mut report = Report::default();
    let cache = match services.cache() {
        Ok(cache) => cache,
        Err(error) => {
            log::error!("background sync: the cache cannot be opened: {error}");
            report.outcome = Outcome::Failed;
            return report;
        }
    };
    let manager = AccountManager::new(cache.clone(), services.secret_store());
    let accounts = match manager.list() {
        Ok(accounts) => accounts,
        Err(error) => {
            log::error!("background sync: the accounts cannot be read: {error}");
            report.outcome = Outcome::Failed;
            return report;
        }
    };
    let stores = Stores {
        services,
        manager: &manager,
        cache: &cache,
    };
    for account in &accounts {
        refresh_account(&stores, sign_in, account, today, budget, &mut report).await;
    }
    report
}

/// What a run reads and writes besides the instances.
struct Stores<'a> {
    services: &'a Arc<dyn Services>,
    manager: &'a AccountManager,
    cache: &'a Arc<dyn Cache>,
}

async fn refresh_account(
    stores: &Stores<'_>,
    sign_in: &dyn SignIn,
    account: &Account,
    today: NaiveDate,
    budget: usize,
    report: &mut Report,
) {
    let guard = saved_sign_in::LOCK.lock().await;
    match saved_sign_in::paused(stores.cache.as_ref(), account) {
        Ok(Some(_)) => return,
        Ok(None) => {}
        Err(error) => {
            log::error!("background sync: the sign-in pause could not be read: {error}");
            report.outcome = report.outcome.combine(Outcome::Failed);
            return;
        }
    }
    let credential = match stores.manager.credential(&account.id) {
        Ok(credential) => credential,
        Err(error) => {
            log::error!("background sync: {}: {error}", account.display_name);
            report.outcome = report.outcome.combine(Outcome::Failed);
            return;
        }
    };
    let budget = Arc::new(Budget::new(budget));
    if !budget.take(SIGN_IN_REQUESTS) {
        return;
    }
    let signed = match sign_in.sign_in(account, &credential, budget.clone()).await {
        Ok(signed) => signed,
        Err(error) => {
            report.requests += budget.spent();
            if let Err(storage) =
                saved_sign_in::record_failure(stores.cache.as_ref(), account, &error)
            {
                log::warn!("background sync: the sign-in pause could not be saved: {storage}");
            }
            if matches!(error, Error::IpSuspended) {
                report.outcome = report.outcome.combine(Outcome::Failed);
                account_notification(stores.services, account, "suspended-address", report);
            } else if transient(&error) {
                log::warn!(
                    "background sync: {} on {}: {error}; a later run tries again",
                    account.display_name,
                    account.instance_url
                );
                report.outcome = report.outcome.combine(Outcome::Retry);
            } else {
                log::error!(
                    "background sync: {} on {}: {error}",
                    account.display_name,
                    account.instance_url
                );
                report.outcome = report.outcome.combine(Outcome::Failed);
                report.rejected.push(account.display_name.clone());
                account_notification(stores.services, account, "sign-in-required", report);
            }
            return;
        }
    };
    if let Err(error) = saved_sign_in::finish(
        stores.manager,
        stores.cache.as_ref(),
        account,
        signed.rotated.as_ref(),
    ) {
        log::error!("background sync: the sign-in could not be saved: {error}");
        report.outcome = report.outcome.combine(Outcome::Failed);
        report.requests += budget.spent();
        return;
    }
    drop(guard);
    if account.space == Space::Parent && signed.user.children.is_empty() {
        log::error!(
            "background sync: {}: the parent account lists no children",
            account.display_name
        );
        report.outcome = report.outcome.combine(Outcome::Failed);
        report.requests += budget.spent();
        return;
    }
    report.accounts += 1;
    if budget.left() == 0 {
        report.requests += budget.spent();
        return;
    }

    if account.space != Space::Parent {
        refresh_student(
            stores,
            account.clone(),
            &signed.api,
            None,
            &budget,
            today,
            report,
        )
        .await;
        report.requests += budget.spent();
        return;
    }

    // Resume an unfinished roster before prioritizing the current selection.
    let students = &signed.user.children;
    let selected = account
        .child_identity
        .as_ref()
        .and_then(|identity| identity.resolve(&signed.user).ok())
        .and_then(|selected| {
            students
                .iter()
                .position(|child| std::ptr::eq(child, selected))
        });
    let cursor_key = format!("account/{}/sync/next-child", account.id);
    let cursor = stores
        .cache
        .get(&cursor_key)
        .and_then(|(value, _)| value.parse::<usize>().ok())
        .filter(|index| *index < students.len())
        .or(selected)
        .unwrap_or(0);

    let mut next = None;
    for offset in 0..students.len() {
        let index = (cursor + offset) % students.len();
        if budget.left() == 0 {
            next = Some(index);
            break;
        }
        let per_student = match stores
            .manager
            .account_for_child(&account.id, &signed.user, index)
        {
            Ok(per_student) => per_student,
            Err(error) => {
                log::warn!("background sync: {}: {error}", account.display_name);
                if !matches!(error, AccountError::ReselectChild) {
                    report.outcome = report.outcome.combine(Outcome::Failed);
                }
                continue;
            }
        };
        refresh_student(
            stores,
            per_student,
            &signed.api,
            Some(students[index].reference.label.trim()),
            &budget,
            today,
            report,
        )
        .await;
    }
    report.requests += budget.spent();
    if let Some(next) = next {
        if let Err(error) =
            stores
                .cache
                .put(&cursor_key, &next.to_string(), Local::now().timestamp())
        {
            log::warn!("background sync: the order of the children was not saved: {error}");
        }
    } else {
        stores.cache.remove(&cursor_key);
    }
}

async fn refresh_student(
    stores: &Stores<'_>,
    account: Account,
    api: &Arc<dyn PronoteApi>,
    child_name: Option<&str>,
    budget: &Budget,
    today: NaiveDate,
    report: &mut Report,
) {
    let name = child_name.map_or_else(
        || account.display_name.clone(),
        |child| format!("{} ({child})", account.display_name),
    );
    let repository = match Repository::new(account, stores.cache.clone(), api.clone()) {
        Ok(repository) => repository,
        Err(error) => {
            log::error!("background sync: {name}: {error}");
            report.outcome = report.outcome.combine(Outcome::Failed);
            return;
        }
    };
    let result = match repository.sync(today).await {
        Ok(result) => result,
        Err(error) => {
            match &error {
                RepositoryError::Protocol(error) if transient(error) => {
                    log::warn!("background sync: {name}: {error}; a later run tries again");
                    report.outcome = report.outcome.combine(Outcome::Retry);
                }
                RepositoryError::ConcurrentSync => {
                    report.outcome = report.outcome.combine(Outcome::Retry);
                }
                RepositoryError::Store(_) | RepositoryError::Data(_) => {
                    log::error!("background sync: {name}: {error}");
                    report.outcome = report.outcome.combine(Outcome::Failed);
                }
                _ => log::warn!("background sync: {name}: {error}"),
            }
            return;
        }
    };
    report.students += 1;
    announce(stores, &repository, child_name, &result, budget, report);
}

fn announce(
    stores: &Stores<'_>,
    repository: &Repository,
    child_name: Option<&str>,
    result: &SyncResult,
    budget: &Budget,
    report: &mut Report,
) {
    let account = repository.account();
    let name = &account.display_name;
    let unread = result
        .failures
        .iter()
        .filter(|failure| !failure.message.contains(SPENT))
        .count();
    if unread == 0 && !result.observed.is_empty() {
        if let Err(error) = stores.manager.record_sync(account, result.finished_at) {
            log::warn!("background sync: the time of the sync was not saved: {error}");
        }
    } else {
        log::debug!("background sync: {name}: {unread} resources did not refresh");
        if budget.interrupted.load(Ordering::Acquire) {
            report.outcome = report.outcome.combine(Outcome::Retry);
        }
    }

    let scope = school_scope(account);
    // A category the family muted in the settings is not announced. The
    // change counts as delivered, so it does not appear when the category
    // is enabled again.
    let enabled = stores
        .cache
        .get(crate::app::provider::STARTUP_KEY)
        .and_then(|(raw, _)| serde_json::from_str::<crate::app::provider::Startup>(&raw).ok())
        .and_then(|startup| startup.notification_categories);
    let mut delivered = Vec::new();
    for pending in &result.pending {
        let notification = describe(pending, &scope, child_name);
        if enabled
            .as_ref()
            .is_some_and(|categories| !categories.contains(notification.channel.id()))
        {
            delivered.push(pending.id.clone());
            continue;
        }
        match stores.services.notify(notification) {
            Ok(()) => {
                report.notifications += 1;
                delivered.push(pending.id.clone());
            }
            Err(error) => log::info!("background sync: a change could not be shown: {error}"),
        }
    }
    if !delivered.is_empty() {
        if let Err(error) = repository.acknowledge_notifications(&delivered) {
            log::warn!("background sync: notification delivery could not be saved: {error}");
            report.outcome = report.outcome.combine(Outcome::Retry);
        }
    }
}

fn school_scope(account: &Account) -> Scope {
    Scope {
        account: account.id.clone(),
        child: account
            .child_identity
            .as_ref()
            .map_or_else(|| "student".to_owned(), |child| child.id().to_string()),
    }
}

/// Tells the user why the account could not sign in.
fn account_notification(
    services: &Arc<dyn Services>,
    account: &Account,
    title: &str,
    report: &mut Report,
) {
    let notification = Notification {
        id: notification_id(&format!("{}/sign-in", account.id)),
        title: pronote_i18n::tr(title),
        body: account.display_name.trim().to_owned(),
        subtext: None,
        channel: Channel::Sync,
        route: if account.space != Space::Parent || account.child_identity.is_some() {
            Route::Scoped(NotificationTarget {
                scope: school_scope(account),
                route: SchoolRoute::Settings,
            })
        } else {
            Route::Settings
        },
    };
    match services.notify(notification) {
        Ok(()) => report.notifications += 1,
        Err(error) => {
            log::info!("background sync: the refused sign-in could not be shown: {error}")
        }
    }
}

/// Formats the queued change using the active catalogue and school data.
fn describe(pending: &PendingNotification, scope: &Scope, child: Option<&str>) -> Notification {
    let (channel, route, title, body) = match &pending.change {
        Change::NewGrade(grade) => (
            Channel::Grades,
            SchoolRoute::Grades(None),
            "tab-grades",
            grade_body(grade),
        ),
        Change::NewHomework(homework) => (
            Channel::Homework,
            SchoolRoute::Homework(None),
            "tab-homework",
            homework_body(homework),
        ),
        Change::HomeworkDone(homework) => (
            Channel::Homework,
            SchoolRoute::Homework(None),
            "homework-done",
            subject_of(homework),
        ),
        Change::HomeworkUndone(homework) => (
            Channel::Homework,
            SchoolRoute::Homework(None),
            "homework-undone",
            subject_of(homework),
        ),
        Change::NewAbsence(event) => (
            Channel::Attendance,
            SchoolRoute::Attendance(None),
            "absence",
            event_body(event),
        ),
        Change::NewDelay(event) => (
            Channel::Attendance,
            SchoolRoute::Attendance(None),
            "delay",
            event_body(event),
        ),
        Change::NewPunishment(event) => (
            Channel::Attendance,
            SchoolRoute::Attendance(None),
            "punishment",
            event_body(event),
        ),
        Change::LessonCancelled(lesson) => lesson_notice(lesson, "cancelled"),
        Change::LessonModified(lesson) => lesson_notice(lesson, "modified"),
        Change::LessonMoved { after, .. } => lesson_notice(after, "modified"),
        Change::NewNews(item) => (
            Channel::News,
            SchoolRoute::News(None),
            "tab-news",
            join_details([
                item.reference.label.trim().to_owned(),
                first_line(&item.preview.plain_text()),
            ]),
        ),
        Change::NewMessage(discussion) => (
            Channel::Messages,
            SchoolRoute::Messages(None),
            "new-message",
            message_body(discussion),
        ),
        Change::NewDiscussion(discussion) => (
            Channel::Messages,
            SchoolRoute::Messages(None),
            "tab-messages",
            message_body(discussion),
        ),
        Change::ReportPublished { label, .. } => (
            Channel::Grades,
            SchoolRoute::Reports(None),
            "published",
            label.trim().to_owned(),
        ),
        Change::EvaluationAdded(evaluation) => (
            Channel::Grades,
            SchoolRoute::Skills(None),
            "evaluations",
            evaluation_body(evaluation),
        ),
    };
    Notification {
        id: notification_id(&pending.id),
        title: pronote_i18n::tr(title),
        body,
        subtext: child.map(str::to_owned),
        channel,
        route: Route::Scoped(NotificationTarget {
            scope: scope.clone(),
            route,
        }),
    }
}

fn lesson_notice(
    lesson: &Lesson,
    title: &'static str,
) -> (Channel, SchoolRoute, &'static str, String) {
    (
        Channel::Timetable,
        SchoolRoute::Timetable {
            date: lesson.starts_at.map(|time| time.date()),
            lesson: None,
        },
        title,
        lesson_body(lesson),
    )
}

/// Identifier of a notification, from the text that names its change. FNV-1a
/// over 32 bits, kept clear of the sign bit.
fn notification_id(key: &str) -> i32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in key.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    (hash & 0x7fff_ffff) as i32
}

fn message(key: &str, args: &[(&str, &str)]) -> String {
    pronote_i18n::tr_args(key, args)
}

/// Label of a subject, empty when the record has none.
fn label(subject: &Option<Subject>) -> String {
    subject
        .as_ref()
        .map(|subject| subject.reference.label.trim().to_owned())
        .unwrap_or_default()
}

fn reference_label(reference: Option<&Reference>) -> String {
    reference
        .map(|reference| reference.label.trim().to_owned())
        .unwrap_or_default()
}

/// The first line of a text, on one line, cut to a length a notification
/// shows whole.
fn first_line(text: &str) -> String {
    let line: String = text
        .split(['\n', '\r'])
        .find(|part| !part.trim().is_empty())
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if line.chars().count() <= LINE {
        return line;
    }
    line.chars().take(LINE).chain(['…']).collect()
}

/// A number the way the interface writes grades: two decimals at most, and a
/// decimal comma outside English.
fn decimal(value: f64, locale: &str) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    let written = if rounded.fract() == 0.0 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    if locale == "en" {
        written
    } else {
        written.replace('.', ",")
    }
}

fn grade_body(grade: &Grade) -> String {
    let subject = label(&grade.subject);
    let scale = grade
        .scale
        .as_ref()
        .or(grade.default_scale.as_ref())
        .map(|scale| scale.raw.trim())
        .filter(|scale| !scale.is_empty());
    let mark = grade.mark.as_ref().map_or_else(String::new, |mark| {
        if let GradeMark::Number(number) = mark.value {
            let score = decimal(number, pronote_i18n::locale().id);
            if let Some(scale) = scale {
                return message("grade-mark", &[("score", &score), ("scale", scale)]);
            }
            score
        } else if let Some(key) = mark.value.label_key() {
            // The instance codes a special grade as "|5" and the like. The
            // notification names it in the language of the interface.
            pronote_i18n::tr(key)
        } else if matches!(mark.value, GradeMark::Code(_)) {
            // A code the client does not know is named as the interface names
            // it, never by its code.
            pronote_i18n::tr("grade-ungraded")
        } else {
            mark.raw.trim().to_owned()
        }
    });
    join_details([subject, mark])
}

fn subject_of(homework: &Homework) -> String {
    let subject = label(&homework.subject);
    if subject.is_empty() {
        homework.reference.label.trim().to_owned()
    } else {
        subject
    }
}

fn homework_body(homework: &Homework) -> String {
    join_details([
        label(&homework.subject),
        first_line(&homework.description.plain_text()),
    ])
}

/// The day of an attendance event and what is known about it: the subject, a
/// reason, the minutes of a late arrival.
fn event_body(event: &SchoolEvent) -> String {
    let date = event
        .starts_at
        .map(|at| date_text(at.date()))
        .unwrap_or_default();
    let minutes = (event.kind == SchoolEventKind::Delay)
        .then_some(event.duration)
        .flatten()
        .filter(|minutes| *minutes > 0.0)
        .map(|minutes| message("minutes", &[("count", &minutes.to_string())]));
    let detail = [
        label(&event.subject),
        reference_label(event.reasons.first()),
        reference_label(event.nature.as_ref()),
        minutes.unwrap_or_default(),
    ]
    .into_iter()
    .find(|detail| !detail.is_empty())
    .unwrap_or_default();
    join_details([date, detail])
}

fn lesson_body(lesson: &Lesson) -> String {
    let subject = lesson
        .subjects
        .iter()
        .map(|subject| subject.reference.label.trim())
        .filter(|subject| !subject.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let when = lesson
        .starts_at
        .map(|start| {
            let start_clock = clock(start);
            let time = lesson.ends_at.map_or_else(
                || message("time-format", &[("clock", &start_clock)]),
                |end| {
                    message(
                        "lesson-time-range",
                        &[("start", &start_clock), ("end", &clock(end))],
                    )
                },
            );
            join_details([full_date(start.date()), time])
        })
        .unwrap_or_default();
    join_details([subject, when])
}

fn message_body(discussion: &Discussion) -> String {
    join_details([
        discussion.subject.trim().to_owned(),
        reference_label(discussion.initiator.as_ref()),
    ])
}

fn evaluation_body(evaluation: &Evaluation) -> String {
    let subject = label(&evaluation.subject);
    let levels = evaluation
        .levels
        .iter()
        .map(|level| {
            level
                .abbreviation
                .as_deref()
                .unwrap_or(&level.reference.label)
                .trim()
        })
        .filter(|level| !level.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let detail = if levels.is_empty() {
        first_line(&evaluation.description.plain_text())
    } else {
        levels
    };
    join_details([subject, detail])
}

fn join_details(parts: [String; 2]) -> String {
    parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The date in the words of the active catalogue.
fn date_text(date: NaiveDate) -> String {
    message(
        "date-format",
        &[
            ("day", &date.day().to_string()),
            (
                "month",
                &pronote_i18n::tr(&format!("month-{}", date.month())),
            ),
        ],
    )
}

fn full_date(date: NaiveDate) -> String {
    message(
        "full-date",
        &[
            (
                "weekday",
                &pronote_i18n::tr(&format!("day-{}", date.weekday().number_from_monday())),
            ),
            ("date", &date_text(date)),
        ],
    )
}

/// The 24-hour clock, as the interface writes times.
fn clock(time: NaiveDateTime) -> String {
    time.format("%H:%M").to_string()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Mutex;

    use pronote_core::{api::PronoteApi, fixtures::FixtureApi};
    use pronote_store::{MemorySecretStore, SecretStore, SqliteCache, StoreError};

    use super::*;

    /// The services of a test, with in-memory stores and a list of the
    /// notifications the run handed over.
    struct Recording {
        secrets: Arc<MemorySecretStore>,
        cache: Arc<SqliteCache>,
        notifications: Mutex<Vec<Notification>>,
        refuse_notifications: AtomicBool,
    }

    impl Recording {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                secrets: Arc::default(),
                cache: Arc::new(SqliteCache::in_memory().unwrap()),
                notifications: Mutex::new(Vec::new()),
                refuse_notifications: AtomicBool::new(false),
            })
        }

        fn add(&self, name: &str, space: Space) -> Account {
            let account = Account::new(
                name,
                space,
                "https://fixtures.invalid/pronote/",
                "demonstration",
            );
            self.accounts()
                .add(account, &Credential::Password("secret".into()))
                .unwrap()
        }

        fn accounts(&self) -> AccountManager {
            AccountManager::new(self.cache.clone(), self.secrets.clone())
        }

        fn notifications(&self) -> Vec<Notification> {
            self.notifications.lock().unwrap().clone()
        }

        fn snapshot(&self, key: &str) -> (Value, i64) {
            let (value, at) = self.cache.get(key).expect("a saved snapshot");
            (serde_json::from_str(&value).unwrap(), at)
        }
    }

    impl Services for Recording {
        fn secret_store(&self) -> Arc<dyn SecretStore> {
            self.secrets.clone()
        }

        fn cache(&self) -> Result<Arc<dyn Cache>, StoreError> {
            Ok(self.cache.clone())
        }

        fn notify(&self, notification: Notification) -> super::super::ServiceResult {
            if self.refuse_notifications.load(Ordering::Acquire) {
                return Err("notifications are disabled".into());
            }
            self.notifications.lock().unwrap().push(notification);
            Ok(())
        }

        fn open_url(&self, _: &str) -> super::super::ServiceResult {
            Ok(())
        }

        fn share_text(&self, _: &str) -> super::super::ServiceResult {
            Ok(())
        }

        fn set_badge(&self, _: u32) -> super::super::ServiceResult {
            Ok(())
        }

        fn accent_color_argb(&self) -> Option<u32> {
            None
        }

        fn is_dark_mode(&self) -> bool {
            false
        }

        fn system_locale(&self) -> String {
            "en".to_owned()
        }

        fn app_version(&self) -> String {
            String::new()
        }
    }

    /// Signs an account in by replaying the captures of the demonstration
    /// instance, as `pronote-core` tests do.
    struct Fixtures(PathBuf);

    impl SignIn for Fixtures {
        fn sign_in<'a>(
            &'a self,
            account: &'a Account,
            _: &'a Credential,
            budget: Arc<Budget>,
        ) -> BoxFuture<'a, Result<SignedIn, Error>> {
            Box::pin(async move {
                let api: Arc<dyn PronoteApi> = Arc::new(FixtureApi::open(&self.0, account.space)?);
                Ok(SignedIn::open(api, budget).await)
            })
        }
    }

    /// Fails every sign-in with the given error.
    struct Refusal(Box<dyn Fn() -> Error + Send + Sync>);

    impl SignIn for Refusal {
        fn sign_in<'a>(
            &'a self,
            _: &'a Account,
            _: &'a Credential,
            _: Arc<Budget>,
        ) -> BoxFuture<'a, Result<SignedIn, Error>> {
            Box::pin(async move { Err((self.0.as_ref())()) })
        }
    }

    fn fixtures() -> Fixtures {
        Fixtures(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures"))
    }

    fn refused(error: impl Fn() -> Error + Send + Sync + 'static) -> Refusal {
        Refusal(Box::new(error))
    }

    /// The fixtures were captured in week 4, which starts on 21 September.
    const CAPTURED: NaiveDate = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();

    async fn refresh(services: &Arc<Recording>, sign_in: &dyn SignIn, budget: usize) -> Report {
        refresh_on(services, sign_in, budget, CAPTURED).await
    }

    async fn refresh_on(
        services: &Arc<Recording>,
        sign_in: &dyn SignIn,
        budget: usize,
        today: NaiveDate,
    ) -> Report {
        let services: Arc<dyn Services> = services.clone();
        refresh_all(&services, sign_in, today, budget).await
    }

    fn snapshot_key(account: &Account) -> String {
        match account.child_identity.as_ref() {
            Some(child) => format!("account/{}/child-id/{}/sync/v3", account.id, child.id()),
            None => format!("account/{}/sync/v3", account.id),
        }
    }

    #[tokio::test]
    async fn a_first_run_reads_the_account_and_shows_nothing() {
        let services = Recording::new();
        let account = services.add("Demo", Space::Student);
        let report = refresh(&services, &fixtures(), REQUEST_BUDGET).await;
        assert_eq!(report.outcome, Outcome::Done, "{report}");
        assert_eq!((report.accounts, report.students), (1, 1));
        // Nothing is new on the first read: it is what later runs compare with.
        assert_eq!(report.notifications, 0);
        assert!(
            report.requests > SIGN_IN_REQUESTS && report.requests <= REQUEST_BUDGET,
            "{report}"
        );
        let (snapshot, _) = services.snapshot(&snapshot_key(&account));
        assert!(snapshot["grades"].is_object());
        assert!(snapshot["evaluations"].is_object());
        assert!(snapshot["homework"].is_object());
        assert!(snapshot["attendance"].is_array());
        assert!(snapshot["seen_news"].is_array());
        // The replay only covers part of the timetable and some other resources.
        assert!(services
            .accounts()
            .get(&account.id)
            .unwrap()
            .last_sync()
            .is_none());
    }

    #[tokio::test]
    async fn changes_since_the_last_run_become_notifications() {
        let services = Recording::new();
        let account = services.add("Demo", Space::Student);
        // The assignments of the fixtures are due on 7 December.
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let first = refresh_on(&services, &fixtures(), REQUEST_BUDGET, today).await;
        assert_eq!(first.notifications, 0, "{first}");

        // Compare with a baseline where one grade was missing and one assignment was done.
        let key = snapshot_key(&account);
        let (mut snapshot, at) = services.snapshot(&key);
        snapshot["grades"]
            .as_object_mut()
            .unwrap()
            .values_mut()
            .find_map(|period| period.as_array_mut()?.pop())
            .expect("a grade to remove from the baseline");
        snapshot["homework"]["items"][0]["done"] = Value::Bool(true);
        services.cache.put(&key, &snapshot.to_string(), at).unwrap();

        services.refuse_notifications.store(true, Ordering::Release);
        let blocked = refresh_on(&services, &fixtures(), REQUEST_BUDGET, today).await;
        assert_eq!(blocked.notifications, 0);
        let (snapshot, _) = services.snapshot(&key);
        assert_eq!(snapshot["pending"].as_array().unwrap().len(), 2);

        services
            .refuse_notifications
            .store(false, Ordering::Release);
        let report = refresh_on(&services, &fixtures(), REQUEST_BUDGET, today).await;
        assert_eq!(report.outcome, Outcome::Done, "{report}");
        assert_eq!(report.notifications, 2, "{report}");
        let posted = services.notifications();
        assert_eq!(
            posted
                .iter()
                .map(|posted| posted.channel)
                .collect::<Vec<_>>(),
            [Channel::Homework, Channel::Grades]
        );
        assert_eq!(
            posted
                .iter()
                .map(|posted| &posted.route)
                .collect::<Vec<_>>(),
            [
                &Route::Scoped(NotificationTarget {
                    scope: school_scope(&account),
                    route: SchoolRoute::Homework(None),
                }),
                &Route::Scoped(NotificationTarget {
                    scope: school_scope(&account),
                    route: SchoolRoute::Grades(None),
                }),
            ]
        );
        for notification in &posted {
            assert!(!notification.title.is_empty());
            assert!(!notification.body.is_empty());
            assert_eq!(notification.subtext, None);
            assert!((0..i32::MAX).contains(&notification.id));
        }
        assert_ne!(posted[0].id, posted[1].id);

        // What was shown once is not shown again.
        let again = refresh_on(&services, &fixtures(), REQUEST_BUDGET, today).await;
        assert_eq!(again.notifications, 0);
    }

    #[tokio::test]
    async fn a_parent_account_refreshes_every_child_after_one_sign_in() {
        let services = Recording::new();
        let account = services.add("Parent", Space::Parent);
        let api = FixtureApi::open(&fixtures().0, Space::Parent).unwrap();
        let roster = parse::user(&api.user_params().await);
        let manager = services.accounts();
        let chosen = manager.select_child(&account.id, &roster, 1).unwrap();
        let other = manager.account_for_child(&account.id, &roster, 0).unwrap();
        let short = refresh(&services, &fixtures(), 8).await;
        assert_eq!((short.accounts, short.students), (1, 1));
        assert!(services.cache.get(&snapshot_key(&chosen)).is_some());
        assert!(services.cache.get(&snapshot_key(&other)).is_none());
        let resumed = refresh(&services, &fixtures(), 8).await;
        assert_eq!((resumed.accounts, resumed.students), (1, 1));
        assert!(services.cache.get(&snapshot_key(&other)).is_some());

        let report = refresh(&services, &fixtures(), REQUEST_BUDGET).await;
        assert_eq!(report.outcome, Outcome::Done, "{report}");
        assert_eq!((report.accounts, report.students), (1, 2));
        assert_eq!(
            manager.get(&account.id).unwrap().child_identity,
            chosen.child_identity
        );
        for child in 0..2 {
            let scoped = manager
                .account_for_child(&account.id, &roster, child)
                .unwrap();
            assert!(
                services.cache.get(&snapshot_key(&scoped)).is_some(),
                "child {child} was not refreshed"
            );
        }
        assert!(report.requests <= REQUEST_BUDGET);
    }

    #[test]
    fn homework_notifications_keep_the_queue_id_and_child_scope() {
        let scope = Scope {
            account: "account".into(),
            child: "child".into(),
        };
        let done = PendingNotification {
            id: "first".into(),
            change: Change::HomeworkDone(Box::default()),
        };
        let told = describe(&done, &scope, Some("Léa Martin"));
        assert_eq!(told.subtext.as_deref(), Some("Léa Martin"));
        assert_eq!(told.channel, Channel::Homework);
        assert_eq!(
            told.route,
            Route::Scoped(NotificationTarget {
                scope: scope.clone(),
                route: SchoolRoute::Homework(None),
            })
        );
        assert_eq!(told.id, describe(&done, &scope, None).id);
        let other = PendingNotification {
            id: "second".into(),
            ..done
        };
        assert_ne!(told.id, describe(&other, &scope, None).id);
    }

    #[tokio::test]
    async fn the_budget_ends_the_requests_and_the_run_still_ends_well() {
        let services = Recording::new();
        let account = services.add("Demo", Space::Student);
        let short = refresh(&services, &fixtures(), 8).await;
        assert_eq!(short.requests, 8);
        assert_eq!(short.outcome, Outcome::Done, "{short}");
        assert_eq!(short.students, 1);
        // What was read before the budget ran out is kept.
        let (snapshot, _) = services.snapshot(&snapshot_key(&account));
        assert!(snapshot["grades"].as_object().unwrap().is_empty());

        let full = refresh(&services, &fixtures(), REQUEST_BUDGET).await;
        assert_eq!(full.outcome, Outcome::Done, "{full}");
        assert!(full.requests <= REQUEST_BUDGET);
        // The rest was read for the first time: nothing to show yet.
        assert_eq!(full.notifications, 0);
        let (snapshot, _) = services.snapshot(&snapshot_key(&account));
        assert!(!snapshot["grades"].as_object().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_network_problem_asks_for_another_run() {
        let services = Recording::new();
        services.add("Demo", Space::Student);
        let offline = refused(|| Error::Transport("connection refused".into()));
        let report = refresh(&services, &offline, REQUEST_BUDGET).await;
        assert_eq!(report.outcome, Outcome::Retry);
        assert_eq!(report.accounts, 0);
        assert_eq!(report.notifications, 0);
        assert!(services.notifications().is_empty());
    }

    #[tokio::test]
    async fn a_refused_sign_in_asks_the_user_to_sign_in_again() {
        let services = Recording::new();
        let account = services.add("Demo", Space::Student);
        let wrong = refused(|| Error::AuthFailed("identifiant ou mot de passe incorrect".into()));
        let report = refresh(&services, &wrong, REQUEST_BUDGET).await;
        assert_eq!(report.outcome, Outcome::Failed);
        assert_eq!(report.rejected, ["Demo"]);
        let posted = services.notifications();
        assert_eq!(posted.len(), 1);
        assert_eq!(posted[0].channel, Channel::Sync);
        assert_eq!(
            posted[0].route,
            Route::Scoped(NotificationTarget {
                scope: school_scope(&account),
                route: SchoolRoute::Settings,
            })
        );
        assert!(!posted[0].title.is_empty());

        let unreachable = refused(|| panic!("do not send the refused credential again"));
        let later = refresh(&services, &unreachable, REQUEST_BUDGET).await;
        assert_eq!(later.requests, 0);
        assert_eq!(services.notifications().len(), 1);
    }

    #[tokio::test]
    async fn an_ip_suspension_pauses_sign_in_without_asking_for_new_credentials() {
        let services = Recording::new();
        services.add("Demo", Space::Student);
        let blocked = refused(|| Error::IpSuspended);
        let report = refresh(&services, &blocked, REQUEST_BUDGET).await;
        assert_eq!(report.outcome, Outcome::Failed);
        assert!(report.rejected.is_empty());
        assert_eq!(
            services.notifications()[0].title,
            pronote_i18n::tr("suspended-address")
        );

        let unreachable = refused(|| panic!("do not sign in while the IP is suspended"));
        let later = refresh(&services, &unreachable, REQUEST_BUDGET).await;
        assert_eq!(later.requests, 0);
        assert_eq!(services.notifications().len(), 1);
    }

    #[tokio::test]
    async fn a_background_sign_in_saves_a_rotated_token() {
        struct Rotate(Fixtures);

        impl SignIn for Rotate {
            fn sign_in<'a>(
                &'a self,
                account: &'a Account,
                credential: &'a Credential,
                budget: Arc<Budget>,
            ) -> BoxFuture<'a, Result<SignedIn, Error>> {
                Box::pin(async move {
                    let mut signed = self.0.sign_in(account, credential, budget).await?;
                    signed.rotated = Some(Credential::MobileToken {
                        token: "new-token".into(),
                        application_uuid: "same-device".into(),
                    });
                    Ok(signed)
                })
            }
        }

        let services = Recording::new();
        let account = services.add("Demo", Space::Student);
        let manager = services.accounts();
        manager
            .replace_credential(
                &account.id,
                &Credential::MobileToken {
                    token: "old-token".into(),
                    application_uuid: "same-device".into(),
                },
            )
            .unwrap();
        let report = refresh(&services, &Rotate(fixtures()), REQUEST_BUDGET).await;
        assert_eq!(report.outcome, Outcome::Done);
        assert_eq!(
            manager.credential(&account.id).unwrap(),
            Credential::MobileToken {
                token: "new-token".into(),
                application_uuid: "same-device".into(),
            }
        );
    }

    #[tokio::test]
    async fn an_ended_session_tries_again_and_a_fixed_refusal_does_not() {
        let ended: [fn() -> Error; 5] = [
            || Error::ServerSessionExpired { code: 8 },
            || Error::Desynchronized { code: 12 },
            || Error::StaleReferenceOnServer { code: 22 },
            || Error::StaleReference,
            || Error::MalformedReply {
                function: "PageMenus",
                status: 502,
            },
        ];
        for build in ended {
            let text = build().to_string();
            let services = Recording::new();
            services.add("Demo", Space::Student);
            let report = refresh(&services, &refused(build), REQUEST_BUDGET).await;
            assert_eq!(report.outcome, Outcome::Retry, "{text}");
            assert!(report.rejected.is_empty(), "{text}");
            assert!(services.notifications().is_empty(), "{text}");
        }

        let fixed: [fn() -> Error; 5] = [
            || Error::UnsafeDestination,
            || Error::RedirectLimit,
            || Error::ResponseTooLarge { limit: 8 },
            || Error::WriteOutcomeUnknown {
                function: "SaisieMessage",
            },
            || Error::WriteCancelled {
                function: "SaisieMessage",
            },
        ];
        for build in fixed {
            let text = build().to_string();
            let services = Recording::new();
            services.add("Demo", Space::Student);
            let report = refresh(&services, &refused(build), REQUEST_BUDGET).await;
            assert_eq!(report.outcome, Outcome::Failed, "{text}");
            assert_eq!(report.rejected, ["Demo"], "{text}");
        }
    }

    #[tokio::test]
    async fn without_an_account_nothing_happens() {
        let services = Recording::new();
        let report = refresh(&services, &fixtures(), REQUEST_BUDGET).await;
        assert_eq!(
            report,
            Report {
                outcome: Outcome::Done,
                ..Report::default()
            }
        );
    }

    #[test]
    fn identifiers_stay_in_range() {
        for key in ["", "a", "Demo/0/grade/2026-09-21/Maths"] {
            assert!((0..i32::MAX).contains(&notification_id(key)));
        }
        assert_eq!(notification_id("x/1"), notification_id("x/1"));
        assert_ne!(notification_id("x/1"), notification_id("x/2"));
    }

    #[test]
    fn a_line_is_cut_whole() {
        assert_eq!(first_line("  Exercice 3\n\nPage 12 "), "Exercice 3");
        assert_eq!(first_line("\n \nD'abord\nEnsuite"), "D'abord");
        assert_eq!(first_line(" \n "), "");
        let long = "é".repeat(LINE + 10);
        assert_eq!(first_line(&long).chars().count(), LINE + 1);
        assert!(first_line(&long).ends_with('…'));
        assert_eq!(first_line("Exercice <b>3</b>"), "Exercice <b>3</b>");
    }

    #[test]
    fn grades_keep_their_decimals() {
        assert_eq!(decimal(15.0, "en"), "15");
        assert_eq!(decimal(15.0, "fr"), "15");
        assert_eq!(decimal(12.5, "fr"), "12,5");
        assert_eq!(decimal(12.5, "en"), "12.5");
        assert_eq!(decimal(13.333_33, "fr"), "13,33");
        assert_eq!(decimal(-1.0, "fr"), "-1");
    }

    #[test]
    fn special_grades_are_named_in_the_language_of_the_interface() {
        let original = pronote_i18n::locale().id.to_owned();
        let grade = |raw: &str| Grade {
            mark: parse::grade_value(&serde_json::json!(raw)),
            ..Grade::default()
        };
        assert!(pronote_i18n::set_locale("fr"));
        assert_eq!(grade_body(&grade("|5")), "Non rendu");
        assert_eq!(grade_body(&grade("|8")), "Félicitations");
        assert_eq!(grade_body(&grade("|1")), "Absent");
        // A code the client does not know is never shown by its code, and
        // a text the school wrote in place of a grade stays as it is.
        assert_eq!(grade_body(&grade("|9")), "Non noté");
        let text = Grade {
            mark: Some(pronote_core::model::GradeValue {
                raw: "Bravo".into(),
                value: GradeMark::Other,
            }),
            ..Grade::default()
        };
        assert_eq!(grade_body(&text), "Bravo");
        assert!(pronote_i18n::set_locale("en"));
        assert_eq!(grade_body(&grade("|5")), "Not returned");
        assert_eq!(grade_body(&grade("|8")), "Congratulations");
        assert_eq!(grade_body(&grade("12,5")), "12.5");
        assert!(pronote_i18n::set_locale(&original));
    }

    /// A category the family muted in the settings is not announced. The
    /// change counts as delivered, so it does not appear when the category is
    /// enabled again.
    #[tokio::test]
    async fn a_muted_category_is_not_announced_and_stays_delivered() {
        let services = Recording::new();
        let account = services.add("Demo", Space::Student);
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let first = refresh_on(&services, &fixtures(), REQUEST_BUDGET, today).await;
        assert_eq!(first.notifications, 0, "{first}");
        // The baseline lacks one grade.
        let key = snapshot_key(&account);
        let (mut snapshot, at) = services.snapshot(&key);
        snapshot["grades"]
            .as_object_mut()
            .unwrap()
            .values_mut()
            .find_map(|period| period.as_array_mut()?.pop())
            .expect("a grade to remove from the baseline");
        services.cache.put(&key, &snapshot.to_string(), at).unwrap();
        let save = |categories: Option<Vec<&str>>| {
            let startup = crate::app::provider::Startup {
                notification_categories: categories
                    .map(|names| names.into_iter().map(str::to_owned).collect()),
                ..Default::default()
            };
            services
                .cache
                .put(
                    crate::app::provider::STARTUP_KEY,
                    &serde_json::to_string(&startup).unwrap(),
                    1,
                )
                .unwrap();
        };

        // Grades are muted: the new grade is not announced.
        save(Some(vec!["homework"]));
        let muted = refresh_on(&services, &fixtures(), REQUEST_BUDGET, today).await;
        assert_eq!(muted.notifications, 0, "{muted}");
        assert!(services.notifications().is_empty());

        // Enabled again, the category does not announce the grade that
        // changed while it was muted.
        save(None);
        let again = refresh_on(&services, &fixtures(), REQUEST_BUDGET, today).await;
        assert_eq!(again.notifications, 0, "{again}");
        let (snapshot, _) = services.snapshot(&key);
        assert!(snapshot["pending"].as_array().is_none_or(Vec::is_empty));
    }

    /// Against the public demonstration instance:
    /// `PRONOTE_DEMO=1 cargo test -p rustnote sync -- --ignored --nocapture`.
    /// One sign-in per run, within the limit of the repository rules.
    #[tokio::test]
    #[ignore = "needs the network and the demonstration instance"]
    async fn the_demonstration_account_refreshes_within_the_budget() {
        let services = Recording::new();
        let mut account = Account::new(
            "Demonstration",
            Space::Student,
            "https://demo.index-education.net/pronote/",
            "demonstration",
        );
        account.instance_url = account.root_url().unwrap().to_string();
        services
            .accounts()
            .add(account, &Credential::Password("pronotevs".into()))
            .unwrap();
        let today = Local::now().date_naive();
        let services: Arc<dyn Services> = services.clone();
        let report = refresh_all(&services, &Network, today, REQUEST_BUDGET).await;
        eprintln!("{report}");
        assert_eq!(report.outcome, Outcome::Done, "{report}");
        assert_eq!((report.accounts, report.students), (1, 1));
        assert_eq!(report.notifications, 0);
        assert!(report.requests <= REQUEST_BUDGET);
    }
}
