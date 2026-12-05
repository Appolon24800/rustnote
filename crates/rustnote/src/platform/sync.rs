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
    accounts::{Account, AccountManager, Credential},
    api::{PronoteApi, SessionApi},
    model::{
        Discussion, Evaluation, Grade, GradeMark, Homework, Lesson, Reference, SchoolEvent,
        SchoolEventKind, Subject,
    },
    parse,
    repository::{PeriodSelection, Repository, RepositoryError},
    sync::{Change, SyncResult},
};
use pronote_protocol::{
    transport, Error, InstanceParams, Request, Session, SessionConfig, Space, Transport,
};
use pronote_store::Cache;
use serde_json::Value;

use super::{Channel, Notification, Route, Services};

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
    /// Changes handed to [`Services::notify`].
    pub notifications: usize,
    /// Requests sent or refused for lack of budget, sign-ins included.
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
    students: Vec<Student>,
}

/// One student whose data a session refreshes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Student {
    /// Index among the children of a parent account. `None` for a student
    /// account.
    child: Option<usize>,
    name: String,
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
            let transport: Arc<dyn Transport> = Arc::new(
                transport::ReqwestTransportBuilder::new()
                    .user_agent(agent)
                    .accept_language(pronote_i18n::accept_language())
                    .build()?,
            );
            let mut session = Session::open(SessionConfig {
                url: account.mobile_url().map_err(|_| {
                    Error::Protocol("the address of the account cannot be requested".into())
                })?,
                space: account.space,
                mobile: true,
                user_agent: agent.into(),
                accept_language: pronote_i18n::accept_language(),
                transport: transport.clone(),
            })
            .await?;
            let info = session
                .login(&account.protocol_credentials(credential))
                .await?;
            if info.needs_pin {
                return Err(Error::PinRequired);
            }
            let api: Arc<dyn PronoteApi> =
                Arc::new(SessionApi::new(session, account.space).with_transport(transport));
            SignedIn::open(account, api, budget).await
        })
    }
}

impl SignedIn {
    /// Lists the students of a signed-in account and starts counting its
    /// requests.
    async fn open(
        account: &Account,
        api: Arc<dyn PronoteApi>,
        budget: Arc<Budget>,
    ) -> Result<Self, Error> {
        let user = parse::user(&api.user_params().await);
        let students: Vec<Student> = if account.space == Space::Parent {
            user.children
                .iter()
                .enumerate()
                .map(|(index, child)| Student {
                    child: Some(index),
                    name: child.reference.label.trim().to_owned(),
                })
                .collect()
        } else {
            vec![Student {
                child: None,
                name: user.account.as_ref().map_or_else(
                    || account.display_name.clone(),
                    |resource| resource.reference.label.trim().to_owned(),
                ),
            }]
        };
        if students.is_empty() {
            return Err(Error::Protocol(
                "the parent account lists no child to refresh".into(),
            ));
        }
        Ok(Self {
            api: meter(api, budget),
            students,
        })
    }
}

/// Whether a later run can succeed where `error` stopped this one.
fn transient(error: &Error) -> bool {
    match error {
        Error::Transport(_) | Error::RateLimited(_) | Error::SessionExpired | Error::Crypto(_) => {
            true
        }
        Error::Http { status, .. } => matches!(status, 408 | 429 | 500..=599),
        Error::Server { .. }
        | Error::AuthFailed(_)
        | Error::IpSuspended
        | Error::Protocol(_)
        | Error::Unsupported(_)
        | Error::Refused(_)
        | Error::PinRequired
        | Error::InvalidPin => false,
    }
}

/// A signed-in API whose every request takes one from a budget. It also
/// remembers a request that failed for a reason a later run can overcome:
/// the refresh keeps going after such a failure and reports it as text only.
struct Metered {
    api: Arc<dyn PronoteApi>,
    budget: Arc<Budget>,
}

fn meter(api: Arc<dyn PronoteApi>, budget: Arc<Budget>) -> Arc<dyn PronoteApi> {
    Arc::new(Metered { api, budget })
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
        Box::pin(async move {
            if !self.budget.take(1) {
                return Err(Error::Transport(SPENT.to_owned()));
            }
            let result = PronoteApi::call(self.api.as_ref(), request, member).await;
            if result.as_ref().is_err_and(|error| transient(error)) {
                self.budget.interrupted.store(true, Ordering::Release);
            }
            result
        })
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
    let credential = match stores.manager.credential(&account.id) {
        Ok(credential) => credential,
        Err(error) => {
            log::error!("background sync: {}: {error}", account.display_name);
            report.outcome = report.outcome.combine(Outcome::Failed);
            return;
        }
    };
    let budget = Arc::new(Budget::new(budget));
    budget.take(SIGN_IN_REQUESTS);
    let signed = match sign_in.sign_in(account, &credential, budget.clone()).await {
        Ok(signed) => signed,
        Err(error) => {
            report.requests += budget.spent();
            if transient(&error) {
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
                sign_in_again(stores.services, account, report);
            }
            return;
        }
    };
    report.accounts += 1;

    // The child the user looks at comes first. The others start at the one
    // the previous run did not reach, so each of them is refreshed in turn
    // when the budget is too small for all.
    let students = &signed.students;
    let first = students
        .iter()
        .position(|student| student.child == account.selected_child)
        .or_else(|| (!students.is_empty()).then_some(0));
    let others: Vec<usize> = (0..students.len())
        .filter(|index| Some(*index) != first)
        .collect();
    let cursor_key = format!("account/{}/sync/next-student", account.id);
    let cursor = stores
        .cache
        .get(&cursor_key)
        .and_then(|(value, _)| value.parse::<usize>().ok())
        .unwrap_or(0);
    let order: Vec<usize> = first
        .into_iter()
        .chain((0..others.len()).map(|offset| others[(cursor + offset) % others.len()]))
        .collect();

    let mut reached = 0;
    for index in order {
        if budget.left() == 0 {
            break;
        }
        if Some(index) != first {
            reached += 1;
        }
        refresh_student(
            stores,
            account,
            &students[index],
            &signed.api,
            &budget,
            today,
            report,
        )
        .await;
    }
    report.requests += budget.spent();
    if !others.is_empty() {
        let next = ((cursor + reached) % others.len()).to_string();
        if let Err(error) = stores
            .cache
            .put(&cursor_key, &next, Local::now().timestamp())
        {
            log::warn!("background sync: the order of the children was not saved: {error}");
        }
    }
}

async fn refresh_student(
    stores: &Stores<'_>,
    account: &Account,
    student: &Student,
    api: &Arc<dyn PronoteApi>,
    budget: &Budget,
    today: NaiveDate,
    report: &mut Report,
) {
    let mut per_student = account.clone();
    per_student.selected_child = student.child;
    let name = if account.space == Space::Parent {
        format!("{} ({})", account.display_name, student.name)
    } else {
        account.display_name.clone()
    };
    let repository = match Repository::new(per_student.clone(), stores.cache.clone(), api.clone()) {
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
    announce(
        stores,
        &repository,
        &per_student,
        student,
        &result,
        budget,
        report,
    )
    .await;
}

async fn announce(
    stores: &Stores<'_>,
    repository: &Repository,
    per_student: &Account,
    student: &Student,
    result: &SyncResult,
    budget: &Budget,
    report: &mut Report,
) {
    let name = &per_student.display_name;
    let unread = result
        .failures
        .iter()
        .filter(|failure| !failure.message.contains(SPENT))
        .count();
    if unread == 0 {
        if let Err(error) = stores.manager.record_sync(per_student, result.finished_at) {
            log::warn!("background sync: the time of the sync was not saved: {error}");
        }
    } else {
        log::debug!("background sync: {name}: {unread} resources did not refresh");
        if budget.interrupted.load(Ordering::Acquire) {
            report.outcome = report.outcome.combine(Outcome::Retry);
        }
    }

    let parent = per_student.space == Space::Parent;
    let target = Target {
        account: per_student,
        child: student.child,
        parent,
        subtext: parent.then_some(student.name.as_str()),
    };
    for change in &result.changes {
        let period = match change {
            Change::ReportPublished(selection) => period_label(repository, *selection).await,
            _ => None,
        };
        let Some(notification) = describe(change, &target, period.as_deref()) else {
            continue;
        };
        report.notifications += 1;
        if let Err(error) = stores.services.notify(notification) {
            log::info!("background sync: a change could not be shown: {error}");
        }
    }
}

/// Name of the school period a published report is for, from the resource
/// data the refresh saved just before.
async fn period_label(repository: &Repository, selection: PeriodSelection) -> Option<String> {
    let user = repository.user().await.ok()?.data;
    let resource = if repository.account().space == Space::Parent {
        user.children
            .get(repository.account().selected_child.unwrap_or_default())?
    } else {
        user.account.as_ref()?
    };
    let periods = resource.periods.iter().find(|map| map.tab == 13)?;
    let period = match selection {
        PeriodSelection::Index(index) => periods.periods.get(index)?,
        PeriodSelection::Default => periods
            .default_period
            .as_ref()
            .and_then(|default| {
                periods
                    .periods
                    .iter()
                    .find(|period| period.reference.id == default.id)
            })
            .or_else(|| {
                periods
                    .periods
                    .iter()
                    .find(|period| period.active == Some(true))
            })
            .or_else(|| periods.periods.first())?,
    };
    Some(period.reference.label.trim().to_owned())
}

/// Tells the user that an account needs them.
fn sign_in_again(services: &Arc<dyn Services>, account: &Account, report: &mut Report) {
    report.rejected.push(account.display_name.clone());
    let notification = Notification {
        id: notification_id(&format!("{}/sign-in", account.id)),
        title: pronote_i18n::tr("notify-sign-in"),
        body: message(
            "notify-sign-in-body",
            &[("account", account.display_name.trim())],
        ),
        subtext: None,
        channel: Channel::Sync,
        route: Route::Settings,
    };
    report.notifications += 1;
    if let Err(error) = services.notify(notification) {
        log::info!("background sync: the refused sign-in could not be shown: {error}");
    }
}

/// What a change concerns, for its text and its identifier.
struct Target<'a> {
    account: &'a Account,
    /// Index of the child in a parent account.
    child: Option<usize>,
    /// Whether the account is a parent's, whose children act on their own.
    parent: bool,
    /// Line above the title: the child of a parent account.
    subtext: Option<&'a str>,
}

/// The notification of one change. A student's own homework ticks give
/// `None`: the user just did it, usually in this app.
fn describe(change: &Change, target: &Target<'_>, period: Option<&str>) -> Option<Notification> {
    // Channel, page, title and text of the notification.
    let (channel, route, title, body): (Channel, Route, String, String) = match change {
        Change::NewGrade(grade) => (
            Channel::Grades,
            Route::Grades,
            pronote_i18n::tr("notify-grade"),
            grade_body(grade),
        ),
        Change::NewHomework(homework) => (
            Channel::Homework,
            Route::Homework,
            pronote_i18n::tr("notify-homework"),
            homework_body(homework),
        ),
        Change::HomeworkDone(homework) if target.parent => (
            Channel::Homework,
            Route::Homework,
            pronote_i18n::tr("homework-done"),
            subject_of(homework),
        ),
        Change::HomeworkUndone(homework) if target.parent => (
            Channel::Homework,
            Route::Homework,
            pronote_i18n::tr("homework-undone"),
            subject_of(homework),
        ),
        Change::HomeworkDone(_) | Change::HomeworkUndone(_) => return None,
        Change::NewAbsence(event) => (
            Channel::Attendance,
            Route::Attendance,
            pronote_i18n::tr("absence"),
            event_body(event),
        ),
        Change::NewDelay(event) => (
            Channel::Attendance,
            Route::Attendance,
            pronote_i18n::tr("delay"),
            event_body(event),
        ),
        Change::NewPunishment(event) => (
            Channel::Attendance,
            Route::Attendance,
            pronote_i18n::tr("punishment"),
            event_body(event),
        ),
        Change::LessonCancelled(lesson) => (
            Channel::Timetable,
            Route::Timetable,
            pronote_i18n::tr("notify-lesson-cancelled"),
            lesson_body(lesson),
        ),
        Change::LessonModified(lesson) => (
            Channel::Timetable,
            Route::Timetable,
            pronote_i18n::tr("notify-lesson-changed"),
            lesson_body(lesson),
        ),
        Change::NewNews(item) => (
            Channel::News,
            Route::News,
            pronote_i18n::tr("notify-news"),
            first_line(&item.body.plain_text()),
        ),
        Change::NewMessage(discussion) => (
            Channel::Messages,
            Route::Messages,
            pronote_i18n::tr("new-message"),
            message_body(discussion),
        ),
        Change::NewDiscussion(discussion) => (
            Channel::Messages,
            Route::Messages,
            pronote_i18n::tr("notify-discussion"),
            message_body(discussion),
        ),
        Change::ReportPublished(_) => (
            Channel::Grades,
            Route::Reports,
            pronote_i18n::tr("published"),
            period.unwrap_or_default().to_owned(),
        ),
        Change::EvaluationAdded(evaluation) => (
            Channel::Grades,
            Route::Skills,
            pronote_i18n::tr("notify-evaluation"),
            evaluation_body(evaluation),
        ),
    };
    let child = target
        .child
        .map_or_else(|| "-".to_owned(), |child| child.to_string());
    Some(Notification {
        id: notification_id(&format!(
            "{}/{}/{}",
            target.account.id,
            child,
            identity(change)
        )),
        title,
        body,
        subtext: target.subtext.map(str::to_owned),
        channel,
        route,
    })
}

/// Names what a change is about without the references that change at each
/// login, so that the same change keeps the same notification.
fn identity(change: &Change) -> String {
    match change {
        Change::NewGrade(grade) => {
            format!("grade/{}/{}", day(grade.date), label(&grade.subject))
        }
        Change::NewHomework(homework)
        | Change::HomeworkDone(homework)
        | Change::HomeworkUndone(homework) => format!(
            "homework/{}/{}",
            day(homework.due),
            first_line(&homework.description.plain_text())
        ),
        Change::NewAbsence(event) | Change::NewDelay(event) | Change::NewPunishment(event) => {
            format!("event/{:?}/{}", event.kind, moment(event.starts_at))
        }
        Change::LessonCancelled(lesson) | Change::LessonModified(lesson) => {
            format!("lesson/{}", moment(lesson.starts_at))
        }
        Change::NewNews(item) => format!(
            "news/{}/{}",
            moment(item.published_at),
            first_line(&item.body.plain_text())
        ),
        Change::NewMessage(discussion) | Change::NewDiscussion(discussion) => {
            format!("discussion/{}", discussion.subject.trim())
        }
        Change::ReportPublished(selection) => format!("report/{selection}"),
        Change::EvaluationAdded(evaluation) => format!(
            "evaluation/{}/{}",
            day(evaluation.date),
            first_line(&evaluation.description.plain_text())
        ),
    }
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
    let mark = match &grade.mark {
        Some(mark) => match &mark.value {
            GradeMark::Number(number) => Some(match scale {
                Some(scale) => format!("{}/{}", decimal(*number, pronote_i18n::locale().id), scale),
                None => decimal(*number, pronote_i18n::locale().id),
            }),
            _ => Some(mark.raw.trim().to_owned()).filter(|raw| !raw.is_empty()),
        },
        None => None,
    };
    match mark {
        Some(mark) if !subject.is_empty() => message(
            "notify-grade-body",
            &[("subject", &subject), ("mark", &mark)],
        ),
        Some(mark) => mark,
        None => subject,
    }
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
    let subject = label(&homework.subject);
    let detail = first_line(&homework.description.plain_text());
    if subject.is_empty() {
        detail
    } else if detail.is_empty() {
        subject
    } else {
        message(
            "notify-homework-body",
            &[("subject", &subject), ("detail", &detail)],
        )
    }
}

/// The day of an attendance event and what is known about it: the subject, a
/// reason, the minutes of a late arrival.
fn event_body(event: &SchoolEvent) -> String {
    let date = event
        .starts_at
        .map(|at| date_text(at.date()))
        .unwrap_or_default();
    let minutes = (event.kind == SchoolEventKind::Delay)
        .then(|| event.duration)
        .flatten()
        .filter(|minutes| *minutes > 0)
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
    if detail.is_empty() {
        date
    } else {
        message(
            "notify-date-detail",
            &[("date", &date), ("detail", &detail)],
        )
    }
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
            let clock = lesson.ends_at.map_or_else(
                || clock(start),
                |end| format!("{}–{}", clock(start), clock(end)),
            );
            message(
                "notify-date-time",
                &[("date", &full_date(start.date())), ("clock", &clock)],
            )
        })
        .unwrap_or_default();
    if subject.is_empty() || when.is_empty() {
        format!("{subject}{when}")
    } else {
        message(
            "notify-lesson-body",
            &[("subject", &subject), ("date", &when)],
        )
    }
}

fn message_body(discussion: &Discussion) -> String {
    let subject = discussion.subject.trim();
    let author = reference_label(discussion.initiator.as_ref());
    if subject.is_empty() {
        author
    } else if author.is_empty() {
        subject.to_owned()
    } else {
        message(
            "notify-message-body",
            &[("subject", subject), ("author", &author)],
        )
    }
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
    if subject.is_empty() {
        detail
    } else if detail.is_empty() {
        subject
    } else {
        message(
            "notify-evaluation-body",
            &[("subject", &subject), ("detail", &detail)],
        )
    }
}

fn day(date: Option<NaiveDate>) -> String {
    date.map(date_text).unwrap_or_default()
}

fn moment(time: Option<NaiveDateTime>) -> String {
    time.map(|time| time.format("%Y-%m-%dT%H:%M").to_string())
        .unwrap_or_default()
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
    }

    impl Recording {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                secrets: Arc::default(),
                cache: Arc::new(SqliteCache::in_memory().unwrap()),
                notifications: Mutex::new(Vec::new()),
            })
        }

        fn add(&self, name: &str, space: Space, child: Option<usize>) -> Account {
            let mut account = Account::new(
                name,
                space,
                "https://fixtures.invalid/pronote/",
                "demonstration",
            );
            account.selected_child = child;
            AccountManager::new(self.cache.clone(), self.secrets.clone())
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
                SignedIn::open(account, api, budget).await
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
        format!("account/{}/sync/v1", account.id)
    }

    #[tokio::test]
    async fn a_first_run_reads_the_account_and_shows_nothing() {
        let services = Recording::new();
        let account = services.add("Demo", Space::Student, None);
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
        for field in ["grades", "homework", "attendance", "news", "evaluations"] {
            assert!(snapshot[field].is_array(), "{field} was not read");
        }
        assert!(services
            .accounts()
            .get(&account.id)
            .unwrap()
            .last_sync
            .is_some());
    }

    #[tokio::test]
    async fn changes_since_the_last_run_become_notifications() {
        let services = Recording::new();
        let account = services.add("Demo", Space::Student, None);
        // The assignments of the fixtures are due on 7 December.
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let first = refresh_on(&services, &fixtures(), REQUEST_BUDGET, today).await;
        assert_eq!(first.notifications, 0, "{first}");

        // Since then the school published a grade and an assignment.
        let key = snapshot_key(&account);
        let (mut snapshot, at) = services.snapshot(&key);
        for field in ["grades", "homework"] {
            assert!(
                snapshot[field]
                    .as_array_mut()
                    .is_some_and(|items| items.pop().is_some()),
                "{field} has nothing to remove"
            );
        }
        services.cache.put(&key, &snapshot.to_string(), at).unwrap();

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
            posted.iter().map(|posted| posted.route).collect::<Vec<_>>(),
            [Route::Homework, Route::Grades]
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
        let account = services.add("Parent", Space::Parent, Some(1));
        let report = refresh(&services, &fixtures(), REQUEST_BUDGET).await;
        assert_eq!(report.outcome, Outcome::Done, "{report}");
        assert_eq!((report.accounts, report.students), (1, 2));
        for child in 0..2 {
            assert!(
                services
                    .cache
                    .get(&format!("account/{}/child/{child}/sync/v1", account.id))
                    .is_some(),
                "child {child} was not refreshed"
            );
        }
        assert!(report.requests <= REQUEST_BUDGET);
    }

    #[test]
    fn a_parent_is_told_about_a_child_and_a_student_is_not() {
        let parent = Target {
            account: &Account::new("Parent", Space::Parent, "https://x.invalid/", "p"),
            child: Some(1),
            parent: true,
            subtext: Some("Léa Martin"),
        };
        let student = Target {
            account: &Account::new("Student", Space::Student, "https://x.invalid/", "s"),
            child: None,
            parent: false,
            subtext: None,
        };
        let homework = Box::new(Homework::default());
        let done = Change::HomeworkDone(homework.clone());
        assert!(describe(&done, &student, None).is_none());
        let told = describe(&done, &parent, None).expect("the parent hears about it");
        assert_eq!(told.subtext.as_deref(), Some("Léa Martin"));
        assert_eq!(told.channel, Channel::Homework);
        // Ticked, then unticked: the same assignment, so the newer
        // notification replaces the older one.
        assert_eq!(
            told.id,
            describe(&Change::HomeworkUndone(homework.clone()), &parent, None)
                .unwrap()
                .id
        );
        // The same change keeps its identifier, and another assignment has
        // its own.
        assert_eq!(told.id, describe(&done, &parent, None).unwrap().id);
        let other = Box::new(Homework {
            description: pronote_core::text::RichText::from_plain("Exercice 4"),
            ..Homework::default()
        });
        assert_ne!(
            told.id,
            describe(&Change::HomeworkDone(other), &parent, None)
                .unwrap()
                .id
        );
    }

    #[tokio::test]
    async fn the_budget_ends_the_requests_and_the_run_still_ends_well() {
        let services = Recording::new();
        let account = services.add("Demo", Space::Student, None);
        let short = refresh(&services, &fixtures(), 8).await;
        assert_eq!(short.requests, 8);
        assert_eq!(short.outcome, Outcome::Done, "{short}");
        assert_eq!(short.students, 1);
        // What was read before the budget ran out is kept.
        let (snapshot, _) = services.snapshot(&snapshot_key(&account));
        assert!(snapshot["lessons"]
            .as_object()
            .is_some_and(|weeks| !weeks.is_empty()));
        assert!(snapshot["grades"].is_null());

        let full = refresh(&services, &fixtures(), REQUEST_BUDGET).await;
        assert_eq!(full.outcome, Outcome::Done, "{full}");
        assert!(full.requests <= REQUEST_BUDGET);
        // The rest was read for the first time: nothing to show yet.
        assert_eq!(full.notifications, 0);
        let (snapshot, _) = services.snapshot(&snapshot_key(&account));
        assert!(snapshot["grades"].is_array());
    }

    #[tokio::test]
    async fn a_network_problem_asks_for_another_run() {
        let services = Recording::new();
        services.add("Demo", Space::Student, None);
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
        services.add("Demo", Space::Student, None);
        let wrong = refused(|| Error::AuthFailed("identifiant ou mot de passe incorrect".into()));
        let report = refresh(&services, &wrong, REQUEST_BUDGET).await;
        assert_eq!(report.outcome, Outcome::Failed);
        assert_eq!(report.rejected, ["Demo"]);
        let posted = services.notifications();
        assert_eq!(posted.len(), 1);
        assert_eq!(posted[0].channel, Channel::Sync);
        assert_eq!(posted[0].route, Route::Settings);
        assert!(!posted[0].title.is_empty());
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
