//! Account-scoped resource reads, explicit refreshes and server writes.

use std::{
    any::Any,
    collections::HashMap,
    future::Future,
    sync::{Arc, LazyLock, Mutex as StdMutex, Weak},
};

use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
use pronote_protocol::{api, InstanceParams, Request, Space};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Mutex;

use crate::{
    accounts::{cache_prefix, removed_key, Account, AccountError},
    api::PronoteApi,
    model::*,
    parse,
};
use pronote_store::{Cache, StoreError};

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const RETENTION: i64 = 90 * DAY;

type SharedRead = std::result::Result<Box<dyn Any + Send + Sync>, Arc<RepositoryError>>;
type RefreshState = Mutex<Option<SharedRead>>;
type Refresh = Arc<RefreshState>;
type RefreshKey = (usize, String, u64, String);
type RefreshMap = HashMap<RefreshKey, Weak<RefreshState>>;
static REFRESHES: LazyLock<StdMutex<RefreshMap>> = LazyLock::new(StdMutex::default);
type SessionIds = Vec<(Weak<dyn PronoteApi>, String)>;
static SESSION_IDS: LazyLock<StdMutex<SessionIds>> = LazyLock::new(StdMutex::default);

#[derive(Serialize, Deserialize, PartialEq)]
struct SchoolCalendar {
    first_monday: NaiveDate,
    last_date: Option<NaiveDate>,
    demo_date: Option<NaiveDate>,
}

/// How recently a resource was retrieved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Freshness {
    /// The resource is within its normal cache lifetime.
    Fresh,
    /// The resource needs a refresh. The time is the last successful retrieval.
    Stale(DateTime<Utc>),
}

/// Data returned together with its cache freshness.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fetched<T> {
    /// Data returned by the repository.
    pub data: T,
    /// Whether a new fetch is due.
    pub freshness: Freshness,
    /// Time of the last successful fetch, including for fresh results.
    pub fetched_at: DateTime<Utc>,
    /// Why an attempted refresh failed when stale data could still be shown.
    pub refresh_error: Option<String>,
    /// Why valid live data could not be cached.
    pub cache_error: Option<String>,
}

impl<T> Fetched<T> {
    fn map<U>(self, read: impl FnOnce(T) -> U) -> Fetched<U> {
        Fetched {
            data: read(self.data),
            fetched_at: self.fetched_at,
            freshness: self.freshness,
            refresh_error: self.refresh_error,
            cache_error: self.cache_error,
        }
    }
}

/// Selects a school period using the current tab's period list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PeriodSelection {
    /// Use the default period reported for the tab.
    #[default]
    Default,
    /// Use the period at the given zero-based index in the tab's list.
    Index(usize),
    /// Resolve a logical period against the current tab rather than storing its index.
    Identity(PeriodIdentity),
}

/// Period identity relative to one school year and tab. Contains no session reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeriodIdentity {
    kind: Option<i64>,
    notation: Option<i64>,
    dates: Option<(NaiveDate, NaiveDate)>,
    label: Option<String>,
}

impl PeriodIdentity {
    /// Uses the period's dates when available; otherwise uses its exact label.
    pub fn from_period(period: &Period) -> Self {
        let dates = period.start.zip(period.end);
        Self {
            kind: period.reference.kind,
            notation: period.grading_kind,
            dates,
            label: dates
                .is_none()
                .then(|| period.reference.label.trim().to_owned()),
        }
    }

    fn key(&self) -> String {
        serde_json::to_string(self).expect("period identity is serializable")
    }
}

impl std::fmt::Display for PeriodSelection {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Default => formatter.write_str("default"),
            Self::Index(index) => write!(formatter, "{index}"),
            Self::Identity(identity) => formatter.write_str(&identity.key()),
        }
    }
}

/// Errors from loading and updating account resources.
#[derive(Debug, thiserror::Error)]
pub enum RepositoryError {
    /// The wire request failed or the peer denied access.
    #[error(transparent)]
    Protocol(#[from] pronote_protocol::Error),
    /// A cache operation failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// The cached data was unreadable or could not be serialized.
    #[error("invalid cached data: {0}")]
    Data(#[from] serde_json::Error),
    /// The account address was invalid.
    #[error(transparent)]
    Account(#[from] AccountError),
    /// No API is attached to this repository.
    #[error("this account is offline")]
    Offline,
    /// A required user, child, period or server reference was unavailable.
    #[error("missing or invalid {0}")]
    Missing(&'static str),
    /// The account and API disagree about the space.
    #[error("account and API spaces differ")]
    Space,
    /// The requested date range was reversed or outside the supported school calendar.
    #[error("invalid school date range")]
    Dates,
    /// A write or document generation was refused with a server message.
    #[error("{0}")]
    Refused(String),
    /// The server accepted a write before cache invalidation failed.
    #[error("server accepted the write, but cache invalidation failed: {0}")]
    WriteCommitted(StoreError),
    /// Another caller requested the same resource and its refresh failed.
    #[error(transparent)]
    Shared(Arc<RepositoryError>),
    /// The account was removed while this repository was active.
    #[error("account was removed")]
    Removed,
    /// The current account does not expose this page.
    #[error("tab {0} is not available for this account")]
    UnavailableTab(u32),
    /// A successful RPC was missing required data for this resource.
    #[error("incomplete response: {0}")]
    Partial(&'static str),
    /// The action target was not issued by this session for this account and child.
    #[error("select the item again after refreshing its source")]
    StaleSelection,
    /// An interrupted write may have reached the server; verify by reading.
    #[error("write outcome is uncertain: {0}")]
    WriteUncertain(pronote_protocol::Error),
    /// Another worker changed the observation or notification queue during polling.
    #[error("another worker updated sync state; retry the poll")]
    ConcurrentSync,
    /// The session belongs to a school year older than the saved observation.
    #[error("the live session predates the saved school year")]
    ObsoleteSchoolYear,
    /// A mutation invalidated the data while a refresh was reading it.
    #[error("refresh was superseded by a write; refresh again")]
    RefreshSuperseded,
}

/// Result of an account resource operation.
pub type Result<T> = std::result::Result<T, RepositoryError>;

/// Provides typed, cached reads and writes for one account and selected child.
pub struct Repository {
    account: Account,
    api: Option<Arc<dyn PronoteApi>>,
    pub(crate) cache: Arc<dyn Cache>,
    pub(crate) prefix: String,
    update_lock: Mutex<()>,
    pub(crate) sync_lock: Mutex<()>,
    session_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ActionHandle {
    session: String,
    scope: String,
    generation: u64,
    tab: u32,
    pub(crate) mode: Option<i64>,
    raw: Value,
}

impl ActionHandle {
    pub(crate) fn unbound(raw: &Value) -> Self {
        Self {
            session: String::new(),
            scope: String::new(),
            generation: 0,
            tab: 0,
            mode: None,
            raw: raw.clone(),
        }
    }
}

/// Server result of an action that can require a verification read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WriteOutcome {
    /// The server accepted the request. An empty acknowledgment does not prove persistence.
    Accepted {
        /// Display notice when supplied.
        notice: Option<String>,
    },
    /// The server reported that messaging was disabled.
    DeliveryBlocked(Vec<WriteNotice>),
    /// The server refused at least one recipient and may have delivered to others.
    RecipientRefused(WriteNotice),
}

/// Message returned for a refused delivery or a disabled recipient.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WriteNotice {
    /// Title of the notice.
    pub title: Option<String>,
    /// User-facing message.
    pub message: Option<String>,
}

/// A permission-filtered communication recipient from the current session.
#[derive(Debug, Clone)]
pub struct MessageRecipient {
    /// Recipient name and display identity.
    pub reference: Reference,
    action: ActionHandle,
}

/// Number of messages requested from the selected conversation window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MessageHistory {
    /// Number of messages to show, unless the server has fewer.
    pub viewed: u32,
}

impl Default for MessageHistory {
    fn default() -> Self {
        Self { viewed: 20 }
    }
}

/// Answer value for one question of a survey.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurveyAnswer {
    /// Leave or clear the question as unanswered.
    NotAnswered,
    /// Free-text answer for a text question (`genreReponse == 1`).
    Text(String),
    /// One-based option ranks for a single-choice (`genreReponse == 2`)
    /// or multiple-choice (`genreReponse == 3`) question.
    Choice(Vec<i64>),
}

/// One changed survey answer addressed to a question by its stable reference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuestionAnswer {
    /// Question reference from [`NewsComponent::reference`].
    pub question: Reference,
    /// New answer to record for this question.
    pub answer: SurveyAnswer,
}

struct Context {
    member: Option<Reference>,
    resource: Option<Reference>,
    class: Option<Reference>,
    resource_periods: Vec<TabPeriods>,
    capabilities: Capabilities,
    generation: u64,
}

/// Navigation and action rights reported for the current login.
#[derive(Debug, Clone)]
pub struct Capabilities {
    tabs: std::collections::BTreeSet<u32>,
    messaging: bool,
    parent: bool,
}

impl Capabilities {
    /// Includes only tabs exposed by the space and account rights.
    pub fn allows(&self, tab: u32) -> bool {
        self.tabs.contains(&tab)
            && match tab {
                22 => self.parent,
                131 => self.messaging,
                _ => true,
            }
    }

    fn new(user: &User, space: Space) -> Self {
        fn collect(tabs: &mut std::collections::BTreeSet<u32>, tree: &[Tab]) {
            for tab in tree {
                if tab.children.is_empty() {
                    tabs.insert(tab.number);
                } else {
                    collect(tabs, &tab.children);
                }
            }
        }
        let mut tabs = std::collections::BTreeSet::new();
        collect(&mut tabs, &user.tabs);
        for hidden in &user.hidden_tabs {
            tabs.remove(hidden);
        }
        Self {
            tabs,
            messaging: user.permissions["AvecDiscussion"].as_bool() == Some(true),
            parent: space == Space::Parent,
        }
    }
}

impl Context {
    fn resource_wire(&self) -> Result<Value> {
        self.resource
            .as_ref()
            .map(wire)
            .filter(|value| !value["N"].is_null())
            .ok_or(RepositoryError::Missing("student resource"))
    }

    fn class_wire(&self) -> Value {
        self.class.as_ref().map(wire).unwrap_or_else(|| json!({}))
    }

    fn period_map(&self, tab: u32) -> Result<&TabPeriods> {
        self.resource_periods
            .iter()
            .find(|map| map.tab == tab)
            .ok_or(RepositoryError::Missing("period list for tab"))
    }

    fn selected_period(&self, tab: u32, selection: &PeriodSelection) -> Result<&Period> {
        let map = self.period_map(tab)?;
        let period = match selection {
            PeriodSelection::Index(index) => map.periods.get(*index),
            PeriodSelection::Identity(identity) => {
                let mut matches = map
                    .periods
                    .iter()
                    .filter(|period| &PeriodIdentity::from_period(period) == identity);
                matches.next().filter(|_| matches.next().is_none())
            }
            PeriodSelection::Default => {
                let mut matches = map.periods.iter().filter(|period| {
                    let reference = &period.reference;
                    match &map.default_period {
                        Some(current) if !current.id.is_empty() => {
                            current.id == reference.id
                                && current.kind.is_none_or(|kind| reference.kind == Some(kind))
                        }
                        Some(current) => {
                            current
                                .kind
                                .is_some_and(|kind| reference.kind == Some(kind))
                                && reference.id.is_empty()
                        }
                        None => period.active == Some(true),
                    }
                });
                matches.next().filter(|_| matches.next().is_none())
            }
        }
        .ok_or(RepositoryError::Missing("school period"))?;
        Ok(period)
    }

    fn period(&self, tab: u32, selection: &PeriodSelection) -> Result<Value> {
        let period = self.selected_period(tab, selection)?;
        let value = wire(&period.reference);
        if value["N"].is_null() && value["G"].is_null() {
            return Err(RepositoryError::Missing("period reference"));
        }
        Ok(value)
    }

    fn period_identity(&self, tab: u32, selection: &PeriodSelection) -> Result<PeriodIdentity> {
        let identity = PeriodIdentity::from_period(self.selected_period(tab, selection)?);
        if self
            .period_map(tab)?
            .periods
            .iter()
            .filter(|period| PeriodIdentity::from_period(period) == identity)
            .count()
            != 1
        {
            return Err(RepositoryError::Missing("unambiguous logical period"));
        }
        Ok(identity)
    }

    fn student_and_class(&self) -> Result<Value> {
        Ok(json!({ "eleve": self.resource_wire()?, "classe": self.class_wire() }))
    }
}

fn wire(reference: &Reference) -> Value {
    let mut value = json!({});
    if !reference.id.is_empty() {
        value["N"] = if reference.numeric {
            reference
                .id
                .parse::<i64>()
                .map_or_else(|_| json!(reference.id), |id| json!(id))
        } else {
            json!(reference.id)
        };
    }
    if let Some(kind) = reference.kind {
        value["G"] = json!(kind);
    }
    value
}

fn typed_date(date: NaiveDate) -> Value {
    json!({ "_T": 7, "V": date.format("%d/%m/%Y").to_string() })
}

fn reference_identity(value: &Value) -> Value {
    let value = parse::typed(value);
    Value::Object(
        ["N", "G"]
            .into_iter()
            .filter_map(|key| value.get(key).map(|value| (key.into(), value.clone())))
            .collect(),
    )
}

fn element(value: &Value) -> Value {
    let mut entry = reference_identity(value);
    if let Some(label) = parse::typed(value).get("L") {
        entry["L"] = label.clone();
    }
    entry
}

fn live_result<T>(data: T) -> Fetched<T> {
    Fetched {
        data,
        fetched_at: Utc::now(),
        freshness: Freshness::Fresh,
        refresh_error: None,
        cache_error: None,
    }
}

fn checked_range(from: NaiveDate, to: NaiveDate) -> Result<()> {
    if from > to {
        Err(RepositoryError::Dates)
    } else {
        Ok(())
    }
}

fn lesson_detail_key(lesson: &Lesson, tab: u32) -> Option<String> {
    fn labels<'a>(rows: impl Iterator<Item = &'a Reference>) -> Vec<&'a str> {
        let mut labels: Vec<_> = rows
            .map(|row| row.label.trim())
            .filter(|label| !label.is_empty())
            .collect();
        labels.sort_unstable();
        labels
    }
    let subject = labels(lesson.subjects.iter().map(|row| &row.reference));
    let groups = labels(lesson.groups.iter().map(|row| &row.reference));
    let teachers = labels(lesson.teachers.iter().map(|row| &row.reference));
    let identity = json!([lesson.starts_at?, lesson.slot, subject, groups, teachers]);
    (lesson.log.is_some() && !subject.is_empty() && (!groups.is_empty() || !teachers.is_empty()))
        .then(|| format!("lesson-detail/{tab}/{identity}"))
}

impl Repository {
    /// Creates a repository with an authenticated API and a shared cache.
    pub fn new(account: Account, cache: Arc<dyn Cache>, api: Arc<dyn PronoteApi>) -> Result<Self> {
        if account.space != api.space() {
            return Err(RepositoryError::Space);
        }
        let mut repository = Self::cached_only(account, cache);
        let mut ids = SESSION_IDS
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        ids.retain(|(api, _)| api.strong_count() > 0);
        let source = Arc::downgrade(&api);
        if let Some((_, id)) = ids.iter().find(|(known, _)| known.ptr_eq(&source)) {
            repository.session_id.clone_from(id);
        } else {
            ids.push((source, repository.session_id.clone()));
        }
        repository.api = Some(api);
        Ok(repository)
    }

    /// Creates a repository that can display cached data before a session opens.
    pub fn cached_only(account: Account, cache: Arc<dyn Cache>) -> Self {
        let mut prefix = cache_prefix(&account.id);
        if account.space == Space::Parent {
            prefix.push_str(&format!(
                "child-id/{}/",
                account
                    .child_identity
                    .as_ref()
                    .map_or_else(|| "unselected".into(), |child| child.id().to_string(),)
            ));
        }
        Self {
            account,
            api: None,
            cache,
            prefix,
            update_lock: Mutex::new(()),
            sync_lock: Mutex::new(()),
            session_id: uuid::Uuid::new_v4().to_string(),
        }
    }

    /// Creates a cache-only view without taking the attached session's network lock.
    pub fn offline_view(&self) -> Self {
        Self::cached_only(self.account.clone(), self.cache.clone())
    }

    /// Returns the account and child this repository serves.
    pub fn account(&self) -> &Account {
        &self.account
    }

    fn api(&self) -> Result<&dyn PronoteApi> {
        self.api.as_deref().ok_or(RepositoryError::Offline)
    }

    /// Reads instance settings from the current session.
    pub async fn instance_params(&self) -> Result<InstanceParams> {
        Ok(self.api()?.params().await)
    }

    async fn calendar(&self) -> Result<SchoolCalendar> {
        let key = format!("{}metadata/calendar-v1", cache_prefix(&self.account.id));
        if self.api.is_none() {
            return self
                .cache
                .try_get(&key)?
                .and_then(|(raw, _)| serde_json::from_str(&raw).ok())
                .ok_or(RepositoryError::Missing("cached school calendar"));
        }
        let params = self.instance_params().await?;
        let calendar = SchoolCalendar {
            first_monday: first_monday(&params)
                .ok_or(RepositoryError::Missing("school calendar start"))?,
            last_date: params.last_date,
            demo_date: params
                .demo_date
                .map(|date| date.date())
                .or_else(|| parse::date(&params.raw["DateDemo"]))
                .or_else(|| parse::date(&params.raw["General"]["DateDemo"])),
        };
        let raw = serde_json::to_string(&calendar)?;
        let is_current = |entry: Option<(String, i64)>| {
            entry
                .and_then(|(raw, _)| serde_json::from_str::<SchoolCalendar>(&raw).ok())
                .is_some_and(|known| {
                    known == calendar || known.first_monday > calendar.first_monday
                })
        };
        if is_current(self.cache.get(&key)) {
            return Ok(calendar);
        }
        self.cache
            .transaction(&mut |tx| {
                if tx.get(&removed_key(&self.account.id))?.is_none() && !is_current(tx.get(&key)?) {
                    tx.put(&key, &raw, Utc::now().timestamp())?;
                }
                Ok(true)
            })
            .unwrap_or_else(|error| log::warn!("could not cache school calendar: {error}"));
        Ok(calendar)
    }

    pub(crate) async fn school_year(&self) -> Result<(NaiveDate, Option<NaiveDate>)> {
        let calendar = self.calendar().await?;
        Ok((calendar.first_monday, calendar.last_date))
    }

    /// Returns the school-cycle week of `date` using current or cached settings.
    pub async fn week_of(&self, date: NaiveDate) -> Result<i64> {
        let calendar = self.calendar().await?;
        school_week(
            &InstanceParams {
                first_monday: Some(calendar.first_monday),
                last_date: calendar.last_date,
                ..InstanceParams::default()
            },
            date,
        )
    }

    /// Returns the demo's date if the instance publishes one.
    pub async fn demo_date(&self) -> Option<NaiveDate> {
        self.calendar().await.ok()?.demo_date
    }

    /// Returns the current session's enabled pages.
    pub async fn capabilities(&self) -> Result<Capabilities> {
        Ok(Capabilities::new(
            &parse::user(&self.api()?.user_params().await),
            self.account.space,
        ))
    }

    pub(crate) async fn sync_capabilities(&self) -> Result<Capabilities> {
        Ok(self.context().await?.capabilities)
    }

    pub(crate) fn observation_session(&self) -> Result<String> {
        Ok(format!("{}/{}", self.session_id, self.api()?.generation()))
    }

    async fn context(&self) -> Result<Context> {
        let api = self.api()?;
        let generation = api.generation();
        let user = parse::user(&api.user_params().await);
        if api.generation() != generation {
            return Err(pronote_protocol::Error::SessionExpired.into());
        }
        let capabilities = Capabilities::new(&user, self.account.space);
        let resource = if self.account.space == Space::Parent {
            Some(
                self.account
                    .child_identity
                    .as_ref()
                    .ok_or(AccountError::ReselectChild)?
                    .resolve(&user)?
                    .clone(),
            )
        } else {
            user.account
        };
        let member = resource
            .as_ref()
            .filter(|_| self.account.space == Space::Parent)
            .map(|child| child.reference.clone());
        let mut resource = resource.unwrap_or_default();
        let instance = api.params().await;
        if api.generation() != generation {
            return Err(pronote_protocol::Error::SessionExpired.into());
        }
        let publication_dates = resource
            .periods
            .iter()
            .find(|map| map.tab == 111)
            .into_iter()
            .flat_map(|map| &map.periods)
            .filter_map(|period| Some((period.reference.id.clone(), period.publication_date?)))
            .collect::<HashMap<_, _>>();
        for period in resource.periods.iter_mut().flat_map(|map| &mut map.periods) {
            if !period.reference.id.is_empty() {
                let id = wire(&period.reference)["N"].clone();
                if let Some(bounds) = instance.periods.iter().find(|known| known.id_value() == id) {
                    period.start.get_or_insert(bounds.start);
                    period.end.get_or_insert(bounds.end);
                }
                period.publication_date = period
                    .publication_date
                    .or_else(|| publication_dates.get(&period.reference.id).copied());
            }
        }
        Ok(Context {
            member,
            resource: Some(resource.reference),
            class: resource.class.map(|class| class.reference),
            resource_periods: resource.periods,
            capabilities,
            generation,
        })
    }

    fn bind(&self, action: &mut Option<ActionHandle>, tab: u32, context: &Context) {
        if let Some(action) = action {
            action.session.clone_from(&self.session_id);
            action.scope.clone_from(&self.prefix);
            action.generation = context.generation;
            action.tab = tab;
        }
    }

    fn bind_homework(&self, task: &mut Homework, tab: u32, context: &Context) {
        self.bind(&mut task.action, tab, context);
        for file in &mut task.attachments {
            self.bind(&mut file.action, tab, context);
        }
    }

    fn bind_news(&self, item: &mut NewsItem, tab: u32, context: &Context) {
        self.bind(&mut item.action, tab, context);
        if let Some(details) = &mut item.details {
            for file in details
                .components
                .iter_mut()
                .flat_map(|component| &mut component.attachments)
            {
                self.bind(&mut file.action, tab, context);
            }
        }
    }

    fn bind_lesson_log(&self, log: &mut LessonLog, tab: u32, context: &Context) {
        for task in &mut log.homework {
            self.bind_homework(task, tab, context);
        }
        for lesson in &mut log.entries {
            for entry in &mut lesson.entries {
                for file in &mut entry.attachments {
                    self.bind(&mut file.action, tab, context);
                }
            }
        }
    }

    fn bind_document_inbox(&self, inbox: &mut DocumentInbox, tab: u32, context: &Context) {
        let bind = |file: &mut Attachment| self.bind(&mut file.action, tab, context);
        for document in inbox
            .reports
            .iter_mut()
            .chain(inbox.competencies.iter_mut())
            .chain(inbox.school.iter_mut())
            .chain(inbox.member.iter_mut())
            .chain(inbox.inbox.iter_mut())
            .chain(inbox.deposited.iter_mut())
            .chain(inbox.pending_signatures.iter_mut())
        {
            for file in &mut document.attachments {
                bind(file);
            }
        }
        if let Some(document) = &mut inbox.diploma {
            for file in &mut document.attachments {
                bind(file);
            }
        }
        for request in &mut inbox.requested {
            for file in &mut request.attachments {
                bind(file);
            }
        }
    }

    fn check_action<'a>(
        &self,
        action: Option<&'a ActionHandle>,
        context: &Context,
    ) -> Result<&'a ActionHandle> {
        action
            .filter(|action| {
                action.session == self.session_id
                    && action.scope == self.prefix
                    && action.generation == context.generation
            })
            .ok_or(RepositoryError::StaleSelection)
    }

    async fn call(&self, request: Request, context: &Context) -> Result<Value> {
        self.preflight(&request, context)?;
        Ok(self
            .api()?
            .call_at_generation(context.generation, request, context.member.as_ref())
            .await?)
    }

    async fn call_once(&self, request: Request, context: &Context) -> Result<Value> {
        self.preflight(&request, context)?;
        Ok(self
            .api()?
            .call_once_at_generation(context.generation, request, context.member.as_ref())
            .await?)
    }

    fn preflight(&self, request: &Request, context: &Context) -> Result<()> {
        self.ensure_active()?;
        if let Some(tab) = request.onglet {
            if !context.capabilities.allows(tab) {
                return Err(RepositoryError::UnavailableTab(tab));
            }
        }
        Ok(())
    }

    async fn period_cache_key(&self, tab: u32, selection: &PeriodSelection) -> Result<String> {
        let year = self.calendar().await?.first_monday;
        let key = format!("{}metadata/period-v1/{year}/{tab}/{selection}", self.prefix);
        if self.api.is_none() {
            return self
                .cache
                .try_get(&key)?
                .map(|(value, _)| value)
                .ok_or(RepositoryError::Missing("cached period selection"));
        }
        let context = self.context().await?;
        if !context.capabilities.allows(tab) {
            return Err(RepositoryError::UnavailableTab(tab));
        }
        let identity = context.period_identity(tab, selection)?;
        let cache_id =
            json!([identity, context.class.as_ref().map(|class| &class.label)]).to_string();
        self.cache
            .transaction(&mut |tx| {
                if tx.get(&removed_key(&self.account.id))?.is_none() {
                    tx.put(&key, &cache_id, Utc::now().timestamp())?;
                    tx.retain_recent(
                        &format!("{}metadata/period-v1/", self.prefix),
                        Utc::now().timestamp().saturating_sub(RETENTION),
                        128,
                    )?;
                }
                Ok(true)
            })
            .unwrap_or_else(|error| log::warn!("could not cache period selection: {error}"));
        Ok(cache_id)
    }

    pub(crate) async fn period_choices(
        &self,
        tab: u32,
    ) -> Result<Vec<(String, PeriodSelection, Period)>> {
        let context = self.context().await?;
        Ok(context
            .period_map(tab)
            .ok()
            .into_iter()
            .flat_map(|map| &map.periods)
            .enumerate()
            .filter(|(_, period)| period.reference.kind == Some(2))
            .filter_map(|(index, period)| {
                let selection = PeriodSelection::Index(index);
                let identity = context.period_identity(tab, &selection).ok()?;
                Some((
                    identity.key(),
                    PeriodSelection::Identity(identity),
                    period.clone(),
                ))
            })
            .collect())
    }

    /// Lists the periods published for the given page and current child.
    pub async fn periods(&self, tab: u32) -> Result<TabPeriods> {
        let context = self.context().await?;
        if !context.capabilities.allows(tab) {
            return Err(RepositoryError::UnavailableTab(tab));
        }
        Ok(context.period_map(tab)?.clone())
    }

    async fn simple(&self, function: &'static str, tab: u32, data: Value) -> Result<Value> {
        let context = self.context().await?;
        self.call(Request::new(function, tab, data), &context).await
    }

    pub(crate) fn ensure_active(&self) -> Result<()> {
        if self
            .cache
            .try_get(&removed_key(&self.account.id))?
            .is_some()
        {
            return Err(RepositoryError::Removed);
        }
        Ok(())
    }

    async fn resource_prefix(&self, key: &str) -> Result<String> {
        if matches!(key, "user/params" | "establishments") {
            return Ok(format!(
                "{}data-v2/account/",
                cache_prefix(&self.account.id)
            ));
        }
        if self.account.space == Space::Parent && self.account.child_identity.is_none() {
            return Err(AccountError::ReselectChild.into());
        }
        if self.api.is_some() {
            let context = self.context().await?;
            if let Some(tab) = resource_tab(key) {
                if !context.capabilities.allows(tab) {
                    return Err(RepositoryError::UnavailableTab(tab));
                }
            }
        }
        Ok(format!(
            "{}data-v2/{}/",
            self.prefix,
            self.calendar().await?.first_monday
        ))
    }

    async fn load<T, F>(
        &self,
        key: impl AsRef<str> + Send,
        ttl: i64,
        force: bool,
        fetch: F,
    ) -> Result<Fetched<T>>
    where
        T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static,
        F: Future<Output = Result<T>> + Send,
    {
        self.ensure_active()?;
        let prefix = self.resource_prefix(key.as_ref()).await?;
        let generation_key = if matches!(key.as_ref(), "user/params" | "establishments") {
            format!("{}metadata/invalidation", cache_prefix(&self.account.id))
        } else {
            format!("{}metadata/invalidation", self.prefix)
        };
        let generation = self.cache.try_get(&generation_key);
        let expected_generation = generation.as_ref().ok().cloned();
        let suffix = generation
            .as_ref()
            .ok()
            .and_then(|entry| entry.as_ref())
            .map_or("initial", |(value, _)| value);
        let key = format!("{prefix}{suffix}/{}", key.as_ref());
        let cache_lookup = self.cache.try_get(&key);
        let cached = cache_lookup
            .as_ref()
            .ok()
            .and_then(|row| row.as_ref())
            .and_then(|(raw, stamp)| {
                let fetched_at = DateTime::from_timestamp(*stamp, 0)?;
                let age = Utc::now().timestamp().saturating_sub(*stamp);
                Some(Fetched {
                    data: serde_json::from_str(raw).ok()?,
                    fetched_at,
                    freshness: if (0..ttl).contains(&age) {
                        Freshness::Fresh
                    } else {
                        Freshness::Stale(fetched_at)
                    },
                    refresh_error: None,
                    cache_error: None,
                })
            });
        if !force
            && cached
                .as_ref()
                .is_some_and(|row| row.freshness == Freshness::Fresh)
        {
            return Ok(cached.expect("fresh cache entry was checked"));
        }
        if self.api.is_none() {
            generation?;
            cache_lookup?;
            return if force {
                Err(RepositoryError::Offline)
            } else {
                cached.ok_or(RepositoryError::Offline)
            };
        }

        let refresh: Refresh = {
            let mut flights = REFRESHES.lock().unwrap_or_else(|error| error.into_inner());
            flights.retain(|_, flight| flight.strong_count() > 0);
            let cache = Arc::as_ptr(&self.cache).cast::<()>() as usize;
            let entry = flights
                .entry((
                    cache,
                    self.session_id.clone(),
                    self.api()?.generation(),
                    key.clone(),
                ))
                .or_default();
            entry.upgrade().unwrap_or_else(|| {
                let refresh = Arc::new(Mutex::new(None));
                *entry = Arc::downgrade(&refresh);
                refresh
            })
        };
        let mut current = refresh.lock().await;
        if matches!(self.ensure_active(), Err(RepositoryError::Removed)) {
            return Err(RepositoryError::Removed);
        }
        if current.is_none() {
            let result = match fetch.await {
                Ok(data) => {
                    let fetched_at = Utc::now();
                    if matches!(self.ensure_active(), Err(RepositoryError::Removed)) {
                        return Err(RepositoryError::Removed);
                    }
                    let mut superseded = None;
                    let persisted = generation.and_then(|generation| {
                        let raw = serde_json::to_string(&data)
                            .map_err(|error| StoreError::Corrupted(error.to_string()))?;
                        self.cache.transaction(&mut |tx| {
                            if tx.get(&removed_key(&self.account.id))?.is_some() {
                                superseded = Some(RepositoryError::Removed);
                                return Ok(false);
                            }
                            if tx.get(&generation_key)? != generation {
                                superseded = Some(RepositoryError::RefreshSuperseded);
                                return Ok(false);
                            }
                            tx.put(&key, &raw, fetched_at.timestamp())?;
                            tx.retain_recent(
                                &format!("{}data-v2/", self.prefix),
                                fetched_at.timestamp().saturating_sub(RETENTION),
                                256,
                            )?;
                            Ok(true)
                        })
                    });
                    if let Some(error) = superseded {
                        return Err(error);
                    }
                    Ok(Box::new(Fetched {
                        data,
                        fetched_at,
                        freshness: Freshness::Fresh,
                        refresh_error: None,
                        cache_error: persisted.err().map(|error| error.to_string()),
                    }) as Box<dyn Any + Send + Sync>)
                }
                Err(error) => Err(Arc::new(error)),
            };
            *current = Some(result);
        }
        if matches!(self.ensure_active(), Err(RepositoryError::Removed)) {
            return Err(RepositoryError::Removed);
        }
        if expected_generation
            .zip(self.cache.try_get(&generation_key).ok())
            .is_some_and(|(expected, current)| expected != current)
        {
            return Err(RepositoryError::RefreshSuperseded);
        }
        match current.as_ref().expect("refresh result initialized") {
            Ok(value) => value
                .downcast_ref::<Fetched<T>>()
                .cloned()
                .ok_or(RepositoryError::Missing("matching cache payload type")),
            Err(error) => {
                if !force
                    && matches!(
                        error.as_ref(),
                        RepositoryError::Protocol(pronote_protocol::Error::Transport(_))
                            | RepositoryError::Protocol(pronote_protocol::Error::Http {
                                status: 500..=599,
                                ..
                            })
                            | RepositoryError::Partial(_)
                            | RepositoryError::Offline
                    )
                {
                    if let Some(mut cached) = cached {
                        cached.refresh_error = Some(error.to_string());
                        return Ok(cached);
                    }
                }
                Err(RepositoryError::Shared(error.clone()))
            }
        }
    }

    async fn fetch_timetable_week(&self, week: i64) -> Result<Timetable> {
        if week < 1 {
            return Err(RepositoryError::Dates);
        }
        let context = self.context().await?;
        let mut request = api::timetable(&json!({"ressource": context.resource_wire()?}), week);
        request.data["avecRetenuesEleve"] = json!(true);
        if let Some(data) = request.data.as_object_mut() {
            data.remove("avecDisponibilites");
        }
        let payload = self.call(request, &context).await?;
        required_rows(&payload, "ListeCours")?;
        let mut timetable = parse::timetable(&payload);
        self.prepare_timetable(&mut timetable, 16, &context).await?;
        Ok(timetable)
    }

    async fn fetch_timetable_range(&self, from: NaiveDate, to: NaiveDate) -> Result<Timetable> {
        checked_range(from, to)?;
        let context = self.context().await?;
        let mut request = api::timetable(&json!({"ressource": context.resource_wire()?}), 1);
        if let Some(data) = request.data.as_object_mut() {
            data.remove("numeroSemaine");
            data.remove("NumeroSemaine");
        }
        for key in ["dateDebut", "DateDebut"] {
            request.data[key] = typed_date(from);
        }
        if to != from {
            for key in ["dateFin", "DateFin"] {
                request.data[key] = typed_date(to);
            }
        }
        request.data["avecRetenuesEleve"] = json!(true);
        request.data["avecCoursSortiePeda"] = json!(true);
        request.data["avecDisponibilites"] = json!(false);
        let payload = self.call(request, &context).await?;
        required_rows(&payload, "ListeCours")?;
        let mut timetable = parse::timetable(&payload);
        timetable.lessons.retain(|lesson| {
            lesson
                .starts_at
                .is_none_or(|date| (from..=to).contains(&date.date()))
        });
        self.prepare_timetable(&mut timetable, 16, &context).await?;
        Ok(timetable)
    }

    async fn prepare_timetable(
        &self,
        timetable: &mut Timetable,
        tab: u32,
        context: &Context,
    ) -> Result<()> {
        let params = self.instance_params().await?;
        let width = parse::typed(&params.raw["General"]["PlacesParJour"]).as_i64();
        parse::apply_slot_boundaries(timetable, parse::slot_boundaries(&params.raw), width);
        let keys: Vec<_> = timetable
            .lessons
            .iter()
            .map(|lesson| lesson_detail_key(lesson, tab))
            .collect();
        let mut occurrences = HashMap::new();
        for key in keys.iter().flatten() {
            *occurrences.entry(key.as_str()).or_insert(0) += 1;
        }
        for (lesson, key) in timetable.lessons.iter_mut().zip(&keys) {
            lesson.detail_key = key
                .as_ref()
                .filter(|key| occurrences[key.as_str()] == 1)
                .cloned();
            self.bind(&mut lesson.action, tab, context);
        }
        Ok(())
    }

    async fn fetch_home(&self, date: Option<NaiveDate>) -> Result<Home> {
        let context = self.context().await?;
        let request = match date {
            Some(date) => api::home_on(date, self.week_of(date).await?),
            None => api::home(),
        };
        let payload = self.call(request, &context).await?;
        let mut home = parse::home(&payload);
        home.requested_date = date;
        home.child = self
            .account
            .child_identity
            .as_ref()
            .map(|child| child.id().to_string());
        self.prepare_timetable(&mut home.timetable, 7, &context)
            .await?;
        for task in &mut home.homework {
            self.bind_homework(task, 7, &context);
        }
        for news in &mut home.news {
            self.bind_news(news, 7, &context);
        }
        for discussion in &mut home.discussions {
            self.bind(&mut discussion.action, 7, &context);
        }
        Ok(home)
    }

    async fn fetch_log(
        &self,
        tab: u32,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<(Value, Context)> {
        checked_range(from, to)?;
        let params = self.instance_params().await?;
        let first =
            first_monday(&params).ok_or(RepositoryError::Missing("school calendar start"))?;
        let from_week = 1 + (from - first).num_days().div_euclid(7);
        let to_week = 1 + (to - first).num_days().div_euclid(7);
        if to_week < 1 {
            return Err(RepositoryError::Dates);
        }
        let context = self.context().await?;
        let mut request = api::homework(from_week.max(1), to_week);
        request.onglet = Some(tab);
        request.data["date"] = typed_date(from.max(first));
        request.data["eleve"] = context.resource_wire()?;
        Ok((self.call(request, &context).await?, context))
    }

    async fn fetch_homework_page(&self, from: NaiveDate, to: NaiveDate) -> Result<HomeworkPage> {
        let (payload, context) = self.fetch_log(88, from, to).await?;
        required_rows(&payload, "ListeTravauxAFaire")?;
        let mut page = parse::homework_page(&payload);
        page.items
            .retain(|task| task.due.is_none_or(|date| (from..=to).contains(&date)));
        page.items.sort_by_key(|task| (task.due, task.order));
        for task in &mut page.items {
            self.bind_homework(task, 88, &context);
        }
        Ok(page)
    }

    async fn fetch_lesson_log(&self, from: NaiveDate, to: NaiveDate) -> Result<LessonLog> {
        let (payload, context) = self.fetch_log(89, from, to).await?;
        let mut log = parse::lesson_log(&payload);
        log.entries.retain(|entry| {
            entry
                .starts_at
                .is_none_or(|date| (from..=to).contains(&date.date()))
        });
        log.entries.sort_by_key(|entry| entry.starts_at);
        self.bind_lesson_log(&mut log, 89, &context);
        Ok(log)
    }

    async fn fetch_period(
        &self,
        function: &'static str,
        tab: u32,
        selection: PeriodSelection,
        with_student: bool,
    ) -> Result<Value> {
        let context = self.context().await?;
        let mut data = if with_student {
            context.student_and_class()?
        } else {
            json!({})
        };
        let key = if function == "DernieresNotes" {
            "Periode"
        } else {
            "periode"
        };
        data[key] = context.period(tab, &selection)?;
        let payload = self
            .call(Request::new(function, tab, data), &context)
            .await?;
        match function {
            "DernieresNotes" => {
                required_rows(&payload, "listeDevoirs")?;
            }
            "DernieresEvaluations" => {
                required_rows(&payload, "listeEvaluations")?;
            }
            "PagePresence" => {
                check_attendance(&payload)?;
            }
            _ => {}
        }
        Ok(payload)
    }

    async fn fetch_attendance_year(&self) -> Result<Attendance> {
        let params = self.instance_params().await?;
        let start =
            parse::date(&params.raw["General"]["PremiereDate"]).or_else(|| first_monday(&params));
        let end = params
            .last_date
            .or_else(|| parse::date(&params.raw["General"]["DerniereDate"]));
        let data = match start.zip(end) {
            Some((start, end)) => {
                json!({"DateDebut": typed_date(start), "DateFin": typed_date(end)})
            }
            None => return Err(RepositoryError::Missing("school-year attendance bounds")),
        };
        let payload = self.simple("PagePresence", 19, data).await?;
        check_attendance(&payload)?;
        Ok(parse::attendance(&payload))
    }

    async fn fetch_discussions(&self, unread_only: bool) -> Result<Discussions> {
        let context = self.context().await?;
        let value = self.call(api::discussions(unread_only), &context).await?;
        // `messagerieDesactivee` forbids sending for this account. Reading
        // the inbox stays allowed: the demonstration parent lists sixteen
        // discussions under that flag.
        required_rows(&value, "listeMessagerie")?;
        let mut discussions = parse::discussions(&value);
        for discussion in &mut discussions.rows {
            self.bind(&mut discussion.action, 131, &context);
        }
        Ok(discussions)
    }

    async fn fetch_forum_topics(&self) -> Result<Vec<ForumTopic>> {
        let context = self.context().await?;
        let value = self.call(api::forum(), &context).await?;
        required_rows(&value, "listeSujets")?;
        let mut topics = parse::forum_topics(&value);
        for topic in &mut topics {
            self.bind(&mut topic.action, 275, &context);
        }
        Ok(topics)
    }

    async fn fetch_forum_conversation(&self, topic: &ForumTopic) -> Result<ForumConversation> {
        let context = self.context().await?;
        let action = self.check_action(topic.action.as_ref(), &context)?;
        let value = self
            .call_once(api::forum_posts(element(&action.raw)), &context)
            .await?;
        let mut conversation = parse::forum_conversation(&value, topic.clone());
        for post in &mut conversation.posts {
            for file in &mut post.attachments {
                self.bind(&mut file.action, 275, &context);
            }
        }
        Ok(conversation)
    }

    /// Opens a topic with its current posts.
    pub async fn forum_conversation(
        &self,
        topic: &ForumTopic,
    ) -> Result<Fetched<ForumConversation>> {
        Ok(live_result(self.fetch_forum_conversation(topic).await?))
    }

    async fn fetch_messages(
        &self,
        action: &ActionHandle,
        history: MessageHistory,
        context: &Context,
    ) -> Result<Messages> {
        let row = &action.raw;
        let possessions = valid_possessions(row)?;
        let mut message = element(row);
        if message["N"] == "0" {
            message["N"] = json!(0);
        }
        if message["N"].is_null() {
            return Err(RepositoryError::Missing("message identity"));
        }
        let mut data = json!({
            "message": message,
            "marquerCommeLu": false,
            "nbMessagesVus": history.viewed,
            "listePossessionsMessages": possessions,
        });
        if let Some(non_owned) = row.get("estNonPossede") {
            data["estNonPossede"] = non_owned.clone();
        }
        if row["estUneDiscussion"].as_bool() == Some(true)
            && row["profondeur"].as_i64().is_some_and(|depth| depth > 0)
        {
            data["estSousDiscussion"] = json!(true);
        }
        let value = self
            .call_once(Request::new("ListeMessages", 131, data), context)
            .await?;
        let mut result = parse::messages(&value);
        if result
            .refresh_error
            .as_ref()
            .is_some_and(|message| !message.is_empty())
        {
            return Err(RepositoryError::StaleSelection);
        }
        required_rows(&value, "listeMessages")?;
        for reply in &mut result.reply_actions {
            self.bind(&mut reply.action, 131, context);
        }
        if let Some(reply) = &mut result.reply_context {
            self.bind(&mut reply.action, 131, context);
        }
        for item in &mut result.items {
            for file in &mut item.attachments {
                self.bind(&mut file.action, 131, context);
            }
        }
        Ok(result)
    }

    /// Opens a current discussion read-only with the standard message window.
    pub async fn messages(&self, discussion: &Discussion) -> Result<Fetched<Messages>> {
        self.messages_with_history(discussion, MessageHistory::default())
            .await
    }

    /// Opens a current discussion read-only with a caller-supplied history window.
    pub async fn messages_with_history(
        &self,
        discussion: &Discussion,
        history: MessageHistory,
    ) -> Result<Fetched<Messages>> {
        let context = self.context().await?;
        let handle = self.check_action(discussion.action.as_ref(), &context)?;
        let data = match self.fetch_messages(handle, history, &context).await {
            Err(
                RepositoryError::StaleSelection
                | RepositoryError::Protocol(
                    pronote_protocol::Error::Server { code: 22, .. }
                    | pronote_protocol::Error::StaleReferenceOnServer { .. },
                ),
            ) => {
                let refreshed = self.fetch_discussions(false).await?;
                let mut matches = refreshed.rows.iter().filter(|row| {
                    row.possessions.iter().any(|new| {
                        discussion
                            .possessions
                            .iter()
                            .any(|old| !old.id.is_empty() && old.id == new.id)
                    }) && row.depth == discussion.depth
                        && row.is_discussion == discussion.is_discussion
                });
                let row = matches
                    .next()
                    .filter(|_| matches.next().is_none())
                    .ok_or(RepositoryError::StaleSelection)?;
                let context = self.context().await?;
                if context.generation != handle.generation {
                    return Err(RepositoryError::StaleSelection);
                }
                self.fetch_messages(
                    self.check_action(row.action.as_ref(), &context)?,
                    history,
                    &context,
                )
                .await?
            }
            other => other?,
        };
        Ok(live_result(data))
    }

    /// Fetches the messages again instead of using a cached message detail.
    pub async fn refresh_messages(&self, discussion: &Discussion) -> Result<Fetched<Messages>> {
        self.messages(discussion).await
    }

    async fn fetch_staff(&self) -> Result<Vec<StaffMember>> {
        let context = self.context().await?;
        let mut request = api::teaching_staff();
        request.data = context.student_and_class()?;
        Ok(parse::teaching_staff(&self.call(request, &context).await?))
    }

    async fn fetch_news(&self) -> Result<News> {
        let context = self.context().await?;
        let payload = self
            .call(
                Request::new(
                    "PageActualites",
                    8,
                    json!({"genreRequeteActualite": 0, "modesAffActus": {"_T": 26, "V": "[0]"}}),
                ),
                &context,
            )
            .await?;
        let mut received = required_rows(&payload, "listeModesAff")?
            .iter()
            .map(parse::typed)
            .filter(|mode| mode["G"].as_i64() == Some(0));
        let mode = received
            .next()
            .filter(|_| received.next().is_none())
            .ok_or(RepositoryError::Partial("received news mode"))?;
        required_rows(mode, "listeActualites")?;
        let mut news = parse::news(&payload);
        for mode in &mut news.modes {
            for item in &mut mode.items {
                self.bind_news(item, 8, &context);
            }
        }
        Ok(news)
    }

    /// Loads a selected live news item's components and merges them into the summary.
    pub async fn news_detail(&self, item: &NewsItem) -> Result<NewsItem> {
        let context = self.context().await?;
        let handle = self.check_action(item.action.as_ref(), &context)?;
        let mode = handle.mode.ok_or(RepositoryError::Missing("news mode"))?;
        let data =
            json!({"genreRequeteActualite": 1, "modeAffActu": mode, "actualite": handle.raw});
        let value = self
            .call_once(Request::new("PageActualites", 8, data), &context)
            .await?;
        let details = parse::typed(&value["detailsActualite"])
            .as_object()
            .ok_or(RepositoryError::Partial("detailsActualite"))?;
        let mut merged = handle.raw.clone();
        merged
            .as_object_mut()
            .ok_or(RepositoryError::StaleSelection)?
            .extend(details.clone());
        let mut selected = parse::news_item(&merged);
        self.bind_news(&mut selected, 8, &context);
        if let Some(action) = &mut selected.action {
            action.tab = handle.tab;
            action.mode = Some(mode);
        }
        Ok(selected)
    }

    async fn fetch_menus(&self, date: NaiveDate) -> Result<Menus> {
        let context = self.context().await?;
        let mut request = api::menus(&date.format("%d/%m/%Y").to_string());
        request.data["date"] = typed_date(date);
        Ok(parse::menus(&self.call(request, &context).await?))
    }

    /// Marks an assignment done or undone using its current session reference.
    pub async fn set_homework_done(&self, task: &Homework, done: bool) -> Result<WriteOutcome> {
        let _guard = self.update_lock.lock().await;
        let context = self.context().await?;
        let handle = self.check_action(task.action.as_ref(), &context)?;
        if self.account.space != Space::Student
            || handle.raw["TAFFait"].as_bool().is_none()
            || handle.raw["genreRendu"]
                .as_i64()
                .is_some_and(|kind| matches!(kind, 2 | 3))
            || !handle.raw["executionQCM"].is_null()
        {
            return Err(RepositoryError::UnavailableTab(handle.tab));
        }
        let mut entry = reference_identity(&handle.raw);
        if entry["N"].is_null() {
            return Err(RepositoryError::Missing("homework reference"));
        }
        entry["E"] = json!(2);
        entry["TAFFait"] = json!(done);
        self.write(
            Request::new(
                "SaisieTAFFaitEleve",
                handle.tab,
                json!({"listeTAF": [entry]}),
            ),
            &context,
        )
        .await
    }

    /// Marks a news item read using its current session reference and audience.
    pub async fn mark_news_read(&self, item: &NewsItem) -> Result<WriteOutcome> {
        let _guard = self.update_lock.lock().await;
        let context = self.context().await?;
        let handle = self.check_action(item.action.as_ref(), &context)?;
        let raw = &handle.raw;
        if handle.mode != Some(0) || raw["estSondage"].as_bool() == Some(true) {
            return Err(RepositoryError::Refused(
                "this action requires an ordinary received news item".into(),
            ));
        }
        if reference_identity(raw)["N"].is_null()
            || raw["public"].is_null()
            || raw["genrePublic"].is_null()
        {
            return Err(RepositoryError::Missing("news audience or reference"));
        }
        if parse::typed(&raw["listeQuestions"])
            .as_array()
            .is_some_and(|rows| {
                rows.iter().any(|row| {
                    parse::typed(row)["genreReponse"]
                        .as_i64()
                        .is_some_and(|kind| matches!(kind, 1..=3))
                })
            })
        {
            return Err(RepositoryError::Refused(
                "survey answers require a separate action".into(),
            ));
        }
        self.write(api::mark_news_read(std::slice::from_ref(raw)), &context)
            .await
    }

    /// Loads staff who can receive messages through the current account and child.
    pub async fn message_recipients(&self) -> Result<Vec<MessageRecipient>> {
        let context = self.context().await?;
        if !context.capabilities.allows(131) {
            return Err(RepositoryError::UnavailableTab(131));
        }
        let user = parse::user(&self.api()?.user_params().await);
        let mut recipients = Vec::new();
        for (kind, right) in [
            (3, "AvecDiscussionProfesseurs"),
            (34, "AvecDiscussionPersonnels"),
        ] {
            if user.permissions[right].as_bool() != Some(true) {
                continue;
            }
            let data =
                json!({"onglet": {"N": 0, "G": kind}, "filtreElement": context.resource_wire()?});
            let value = self
                .call(
                    Request::new("ListeRessourcesPourCommunication", 131, data),
                    &context,
                )
                .await?;
            for row in required_rows(&value, "listeRessourcesPourCommunication")?
                .iter()
                .map(parse::typed)
            {
                if row["avecDiscussion"].as_bool() == Some(true) && !row["N"].is_null() {
                    let mut action = Some(ActionHandle::unbound(row));
                    self.bind(&mut action, 131, &context);
                    recipients.push(MessageRecipient {
                        reference: parse::reference(row),
                        action: action.expect("recipient action was bound"),
                    });
                }
            }
        }
        Ok(recipients)
    }

    /// Sends a plain-text message to current permission-filtered recipients.
    pub async fn send_message(
        &self,
        subject: &str,
        body: &str,
        recipients: &[MessageRecipient],
    ) -> Result<WriteOutcome> {
        if recipients.is_empty() {
            return Err(RepositoryError::Missing("message recipient"));
        }
        let _guard = self.update_lock.lock().await;
        let context = self.context().await?;
        let recipients = recipients
            .iter()
            .map(|recipient| {
                self.check_action(Some(&recipient.action), &context)
                    .map(|handle| element(&handle.raw))
            })
            .collect::<Result<Vec<_>>>()?;
        let data = json!({"objet": subject, "contenu": body, "listeDestinataires": recipients});
        self.write(Request::new("SaisieMessage", 131, data), &context)
            .await
    }

    /// Sends a plain-text reply using the reply context and optional reply action from `messages()`.
    pub async fn reply_to_discussion(
        &self,
        reply: &ReplyContext,
        action: Option<&ReplyAction>,
        body: &str,
    ) -> Result<WriteOutcome> {
        if body.trim().is_empty() {
            return Err(RepositoryError::Missing("message body"));
        }
        let _guard = self.update_lock.lock().await;
        let context = self.context().await?;
        let reply_handle = self.check_action(reply.action.as_ref(), &context)?;
        let target = element(&reply_handle.raw);
        if target["N"].is_null() {
            return Err(RepositoryError::Missing("reply target reference"));
        }
        let mut data = json!({
            "contenu": body,
            "messagePourReponse": target,
        });
        if let Some(button) = action {
            let button_handle = self.check_action(button.action.as_ref(), &context)?;
            let button_element = element(&button_handle.raw);
            if button_element["N"].is_null() && button_element["G"].is_null() {
                return Err(RepositoryError::Missing("reply action reference"));
            }
            data["bouton"] = button_element;
        }
        self.write(
            Request::new("SaisieMessage", reply_handle.tab, data),
            &context,
        )
        .await
    }

    /// Marks a discussion read or unread using its current session possessions.
    pub async fn set_discussion_read(
        &self,
        discussion: &Discussion,
        read: bool,
    ) -> Result<WriteOutcome> {
        let _guard = self.update_lock.lock().await;
        let context = self.context().await?;
        let handle = self.check_action(discussion.action.as_ref(), &context)?;
        let possessions = valid_possessions(&handle.raw)?;
        let data = json!({
            "commande": "pourLu",
            "lu": read,
            "listePossessionsMessages": possessions,
        });
        self.write(Request::new("SaisieMessage", 131, data), &context)
            .await
    }

    /// Submits only the changed answers for one received survey, matching each
    /// question by its stable reference and never resending untouched snapshot answers.
    pub async fn answer_survey(
        &self,
        item: &NewsItem,
        answers: &[QuestionAnswer],
    ) -> Result<WriteOutcome> {
        if answers.is_empty() {
            return Err(RepositoryError::Missing("survey answer"));
        }
        let _guard = self.update_lock.lock().await;
        let context = self.context().await?;
        let handle = self.check_action(item.action.as_ref(), &context)?;
        let raw = &handle.raw;
        if handle.mode != Some(0) || raw["estSondage"].as_bool() != Some(true) {
            return Err(RepositoryError::Refused(
                "this action requires a received survey".into(),
            ));
        }
        if reference_identity(raw)["N"].is_null()
            || raw["public"].is_null()
            || raw["genrePublic"].is_null()
        {
            return Err(RepositoryError::Missing("survey audience or reference"));
        }
        let snapshot_questions = parse::typed(&raw["listeQuestions"])
            .as_array()
            .filter(|questions| !questions.is_empty())
            .ok_or(RepositoryError::Missing("survey questions"))?;

        let mut seen_questions = std::collections::HashSet::new();
        let mut wire_answers = Vec::with_capacity(answers.len());
        for entry in answers {
            if entry.question.id.is_empty() {
                return Err(RepositoryError::Missing("survey question reference"));
            }
            let mut matches = snapshot_questions
                .iter()
                .enumerate()
                .map(|(index, question)| (index, parse::typed(question)))
                .filter(|(_, question)| {
                    let reference = parse::reference(question);
                    reference.id == entry.question.id
                        && (entry.question.kind.is_none() || reference.kind == entry.question.kind)
                });
            let (index, question) = matches
                .next()
                .filter(|_| matches.next().is_none())
                .ok_or(RepositoryError::Missing("survey question"))?;
            if !seen_questions.insert(index) {
                return Err(RepositoryError::Refused(
                    "duplicate survey question answer".into(),
                ));
            }
            let genre = parse::typed(&question["genreReponse"])
                .as_i64()
                .ok_or_else(|| {
                    RepositoryError::Refused("question does not declare a response mode".into())
                })?;
            let choice_count = parse::typed(&question["listeChoix"])
                .as_array()
                .map(Vec::len)
                .filter(|len| *len > 0);
            let valid_rank = |rank: &i64| {
                *rank >= 1
                    && choice_count
                        .is_none_or(|count| usize::try_from(*rank).is_ok_and(|r| r <= count))
            };
            match (genre, &entry.answer) {
                (1, SurveyAnswer::Text(_) | SurveyAnswer::NotAnswered) => {}
                (1, SurveyAnswer::Choice(_)) => {
                    return Err(RepositoryError::Refused(
                        "question expects a text answer".into(),
                    ));
                }
                (2, SurveyAnswer::Choice(choices))
                    if choices.len() == 1 && choices.iter().all(valid_rank) => {}
                (2, SurveyAnswer::NotAnswered) => {}
                (2, _) => {
                    return Err(RepositoryError::Refused(
                        "question expects a single valid choice".into(),
                    ));
                }
                (3, SurveyAnswer::Choice(choices))
                    if !choices.is_empty() && choices.iter().all(valid_rank) => {}
                (3, SurveyAnswer::NotAnswered) => {}
                (3, _) => {
                    return Err(RepositoryError::Refused(
                        "question expects one or more valid choices".into(),
                    ));
                }
                _ => {
                    return Err(RepositoryError::Refused(
                        "question does not accept survey answers".into(),
                    ));
                }
            }
            let protocol_answer = match &entry.answer {
                SurveyAnswer::NotAnswered => api::SurveyAnswer::NotAnswered,
                SurveyAnswer::Text(text) => api::SurveyAnswer::Text(text.clone()),
                SurveyAnswer::Choice(choices) => api::SurveyAnswer::Choice(choices.clone()),
            };
            wire_answers.push((question["N"].clone(), protocol_answer));
        }

        let request = api::answer_survey(raw, &wire_answers)?;
        self.write(request, &context).await
    }

    async fn write(&self, request: Request, context: &Context) -> Result<WriteOutcome> {
        let message = request.function == "SaisieMessage";
        let result = match self.call_once(request, context).await {
            Err(RepositoryError::Protocol(
                error @ (pronote_protocol::Error::Transport(_)
                | pronote_protocol::Error::WriteOutcomeUnknown { .. }
                | pronote_protocol::Error::MalformedReply { .. }
                | pronote_protocol::Error::Desynchronized { .. }
                | pronote_protocol::Error::ResponseTooLarge { .. }
                | pronote_protocol::Error::Crypto(_)
                | pronote_protocol::Error::Protocol(_)
                | pronote_protocol::Error::Http {
                    status: 500..=599, ..
                }),
            )) => {
                let _ = self.invalidate();
                return Err(RepositoryError::WriteUncertain(error));
            }
            Err(RepositoryError::Protocol(pronote_protocol::Error::WriteCancelled { .. })) => {
                return Err(RepositoryError::Refused(
                    "the server cancelled the write".into(),
                ));
            }
            other => other?,
        };
        let report = result.get("RapportSaisie").unwrap_or(&result);
        write_report(report)?;
        let outcome = if message {
            message_outcome(report)
        } else {
            accepted(report)
        };
        if !matches!(outcome, WriteOutcome::DeliveryBlocked(_)) {
            self.invalidate()?;
        }
        Ok(outcome)
    }

    fn invalidate(&self) -> Result<()> {
        // A generation change atomically invalidates all child-scoped derivatives
        // and prevents any in-flight refresh from restoring an older value.
        self.cache
            .transaction(&mut |tx| {
                if tx.get(&removed_key(&self.account.id))?.is_none() {
                    tx.put(
                        &format!("{}metadata/invalidation", self.prefix),
                        &uuid::Uuid::new_v4().to_string(),
                        Utc::now().timestamp(),
                    )?;
                }
                Ok(true)
            })
            .map_err(RepositoryError::WriteCommitted)
    }

    /// Generates the report PDF and downloads it over the authenticated transport.
    pub async fn report_pdf(&self, period: PeriodSelection) -> Result<Vec<u8>> {
        let context = self.context().await?;
        let data = json!({
            "genreGenerationPDF": 2, "periode": context.period(13, &period)?,
            "avecCodeCompetences": false,
            // The instance refuses the request without the layout options.
            "options": api::report_options(),
        });
        let result = self
            .call(Request::new("GenerationPDF", 13, data), &context)
            .await?;
        write_report(&result)?;
        if let Some(message) = parse::typed(&result["message"])
            .as_str()
            .filter(|message| !message.is_empty())
        {
            return Err(RepositoryError::Refused(message.into()));
        }
        let path = parse::typed(&result["url"])
            .as_str()
            .ok_or(RepositoryError::Missing("PDF URL"))?;
        let root = self.account.root_url()?;
        let url = root
            .join(path)
            .map_err(|_| RepositoryError::Missing("valid PDF URL"))?;
        if url.origin() != root.origin() {
            return Err(RepositoryError::Missing("same-origin PDF URL"));
        }
        let bytes = self.api()?.download(url).await?;
        if !bytes.starts_with(b"%PDF-") {
            return Err(
                pronote_protocol::Error::Protocol("invalid report PDF response".into()).into(),
            );
        }
        Ok(bytes)
    }

    /// Downloads a file from a current homework, lesson, news item or message.
    pub async fn download_attachment(&self, attachment: &Attachment) -> Result<Vec<u8>> {
        self.ensure_active()?;
        let context = self.context().await?;
        let action = self.check_action(attachment.action.as_ref(), &context)?;
        if !context.capabilities.allows(action.tab) {
            return Err(RepositoryError::UnavailableTab(action.tab));
        }
        let file = parse::reference(&action.raw);
        if file.kind != Some(1) || file.id.is_empty() || file.label.is_empty() {
            return Err(RepositoryError::Missing("downloadable file reference"));
        }
        Ok(self
            .api()?
            .download_attachment(context.generation, &file)
            .await?)
    }

    /// Fetches the private calendar link on demand. Neither its parameters nor
    /// the generated URL is persisted.
    pub async fn ical_link(&self) -> Result<Option<String>> {
        let context = self.context().await?;
        let payload = self
            .call(Request::new("PageInfosPerso", 49, Value::Null), &context)
            .await?;
        let mut articles = parse::list(&parse::typed(&payload["iCal"])["liste"])
            .map(parse::typed)
            .filter(|article| match context.member.as_ref() {
                Some(member) => {
                    article["G"] == 0 && article["N"].as_str() == Some(member.id.as_str())
                }
                None => article["G"] == 2,
            });
        let Some(export) = articles.next().filter(|_| articles.next().is_none()) else {
            return Ok(None);
        };
        let Some(secret) = parse::typed(&export["paramICal"])
            .as_str()
            .filter(|secret| !secret.is_empty())
        else {
            return Ok(None);
        };
        let mut url = self.account.root_url()?;
        let label = export["L"]
            .as_str()
            .ok_or(RepositoryError::Missing("calendar label"))?;
        let name = calendar_filename(label, context.member.is_some())
            .ok_or(RepositoryError::Missing("valid calendar label"))?;
        url.path_segments_mut()
            .map_err(|_| AccountError::Address)?
            .pop_if_empty()
            .push("ical")
            .push(&name);
        let version = self
            .instance_params()
            .await?
            .version
            .ok_or(RepositoryError::Missing("instance version"))?;
        let mut query = url.query_pairs_mut();
        query
            .append_pair("icalsecurise", secret)
            .append_pair("version", &version);
        if let Some(extra) = parse::typed(&export["paramSuppl"])
            .as_str()
            .filter(|extra| !extra.is_empty())
        {
            query.append_pair("param", extra);
        }
        drop(query);
        Ok(Some(url.to_string()))
    }

    /// Opens a current lesson-log link or reads its saved detail in cache-only mode.
    pub async fn lesson_content(&self, lesson: &Lesson) -> Result<Fetched<LessonLog>> {
        let fetch = async {
            let context = self.context().await?;
            let action = self.check_action(lesson.action.as_ref(), &context)?;
            self.lesson_detail(action, &context, action.raw.clone(), false)
                .await
        };
        match lesson.detail_key.as_ref() {
            Some(key) => self.load(key, HOUR, self.api.is_some(), fetch).await,
            None => fetch.await.map(live_result),
        }
    }

    /// Reads the lesson log again from the supplied current lesson.
    pub async fn refresh_lesson_content(&self, lesson: &Lesson) -> Result<Fetched<LessonLog>> {
        self.lesson_content(lesson).await
    }

    /// Opens the linked log or course from the assignment's originating tab.
    pub async fn homework_lesson_content(
        &self,
        task: &Homework,
        for_homework: bool,
    ) -> Result<Fetched<LessonLog>> {
        let context = self.context().await?;
        let action = self.check_action(task.action.as_ref(), &context)?;
        let target = if for_homework {
            reference_identity(&action.raw["cours"])
        } else {
            parse::typed(&action.raw["cahierDeTextes"]).clone()
        };
        self.lesson_detail(action, &context, target, for_homework)
            .await
            .map(live_result)
    }

    async fn lesson_detail(
        &self,
        action: &ActionHandle,
        context: &Context,
        target: Value,
        for_homework: bool,
    ) -> Result<LessonLog> {
        if target["N"].is_null() {
            return Err(RepositoryError::Missing("lesson log reference"));
        }
        let mut data = json!({"cahierDeTextes": target});
        if for_homework {
            data["pourTAF"] = json!(true);
        }
        let value = self
            .call_once(
                Request::new("donneesContenusCDT", action.tab, data),
                context,
            )
            .await?;
        required_rows(&value, "ListeCahierDeTextes")?;
        let mut log = parse::lesson_log(&value);
        self.bind_lesson_log(&mut log, action.tab, context);
        Ok(log)
    }
}

/// Returns the Monday anchoring week numbering from the available instance data.
pub(crate) fn first_monday(params: &InstanceParams) -> Option<NaiveDate> {
    params
        .first_monday
        .or_else(|| parse::date(&params.raw["General"]["PremierLundi"]))
        .or_else(|| {
            let start = parse::date(&params.raw["General"]["PremiereDate"])?;
            start.checked_sub_days(Days::new(u64::from(start.weekday().num_days_from_monday())))
        })
}

/// Calculates the school cycle week containing a date.
pub fn school_week(params: &InstanceParams, date: NaiveDate) -> Result<i64> {
    let first = first_monday(params).ok_or(RepositoryError::Missing("school calendar start"))?;
    let week = 1 + (date - first).num_days().div_euclid(7);
    if week < 1 {
        Err(RepositoryError::Dates)
    } else {
        Ok(week)
    }
}

// A success toast can be present after a write. Only use fields that indicate refusal.
fn write_report(value: &Value) -> Result<()> {
    for key in ["messageErreur", "_erreurSaisie_"] {
        if let Some(error) = parse::typed(&value[key])
            .as_str()
            .filter(|text| !text.is_empty())
        {
            return Err(RepositoryError::Refused(error.into()));
        }
    }
    let failed = parse::typed(&value["_erreurSaisie_"]);
    if failed.as_bool() == Some(true) || failed.as_i64() == Some(1) {
        return Err(RepositoryError::Refused("server rejected the write".into()));
    }
    let errors: Vec<_> = parse::list(&value["_messagesErreur_"])
        .filter_map(Value::as_str)
        .collect();
    if !errors.is_empty() {
        return Err(RepositoryError::Refused(errors.join("\n")));
    }
    Ok(())
}

fn valid_possessions(row: &Value) -> Result<Vec<Value>> {
    parse::typed(&row["listePossessionsMessages"])
        .as_array()
        .filter(|items| {
            !items.is_empty()
                && items.iter().all(|item| {
                    let id = &parse::typed(item)["N"];
                    id.as_i64().is_some_and(|id| id > 0)
                        || id.as_str().is_some_and(|id| !id.is_empty() && id != "0")
                })
        })
        .map(|items| items.iter().map(element).collect())
        .ok_or(RepositoryError::Missing("message possessions"))
}

fn accepted(value: &Value) -> WriteOutcome {
    WriteOutcome::Accepted {
        notice: parse::typed(&value["messageToast"])
            .as_str()
            .or_else(|| parse::typed(&value["EDTMessage"]).as_str())
            .filter(|text| !text.is_empty())
            .map(str::to_owned),
    }
}

fn write_notice(value: &Value) -> WriteNotice {
    let value = parse::typed(value);
    WriteNotice {
        title: parse::typed(&value["titre"]).as_str().map(str::to_owned),
        message: parse::typed(&value["message"])
            .as_str()
            .or_else(|| value.as_str())
            .map(str::to_owned),
    }
}

fn message_outcome(value: &Value) -> WriteOutcome {
    let blocked: Vec<_> = parse::list(&value["listeMessagesDesactivation"])
        .map(write_notice)
        .collect();
    if !blocked.is_empty() {
        WriteOutcome::DeliveryBlocked(blocked)
    } else if !parse::typed(&value["messageRefusDest"]).is_null() {
        WriteOutcome::RecipientRefused(write_notice(&value["messageRefusDest"]))
    } else {
        accepted(value)
    }
}

fn calendar_filename(label: &str, timetable: bool) -> Option<String> {
    let mut slug = String::new();
    for ch in crate::text::RichText::from_html(label)
        .plain_text()
        .to_lowercase()
        .chars()
    {
        let ch = match ch {
            'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
            'ç' => 'c',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' | 'ì' => 'i',
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ÿ' => 'y',
            'ñ' => 'n',
            ch if ch.is_ascii_alphanumeric() => ch,
            _ => continue,
        };
        slug.push(ch);
    }
    (!slug.is_empty()).then(|| format!("{}{slug}.ics", if timetable { "Edt_" } else { "" }))
}

macro_rules! resource {
    ($get:ident, $refresh:ident, $ty:ty, ($($name:ident: $arg:ty),*), $key:expr, $ttl:expr, |$this:ident| $fetch:expr) => {
        #[doc = concat!("Returns `", stringify!($get), "` from a fresh cache or requests updated data.")]
        pub async fn $get(&self, $($name: $arg),*) -> Result<Fetched<$ty>> {
            let $this = self;
            self.load($key, $ttl, false, async { $fetch }).await
        }

        #[doc = concat!("Requests updated `", stringify!($get), "` and replaces its cache entry.")]
        pub async fn $refresh(&self, $($name: $arg),*) -> Result<Fetched<$ty>> {
            let $this = self;
            self.load($key, $ttl, true, async { $fetch }).await
        }
    };
}

impl Repository {
    resource!(home, refresh_home, Home, (), "home", 5 * MINUTE, |repo| {
        repo.fetch_home(None).await
    });
    resource!(home_on, refresh_home_on, Home, (date: NaiveDate), format!("home/{date}"),
        5 * MINUTE, |repo| repo.fetch_home(Some(date)).await);
    resource!(timetable_week, refresh_timetable_week, Timetable, (week: i64),
        format!("timetable/week/{week}"), 15 * MINUTE, |repo| repo.fetch_timetable_week(week).await);
    resource!(timetable_range, refresh_timetable_range, Timetable, (from: NaiveDate, to: NaiveDate),
        format!("timetable/range/{from}/{to}"), 15 * MINUTE, |repo| repo.fetch_timetable_range(from, to).await);
    resource!(lesson_log, refresh_lesson_log, LessonLog, (from: NaiveDate, to: NaiveDate),
        format!("lesson-log/{from}/{to}"), HOUR, |repo| repo.fetch_lesson_log(from, to).await);
    resource!(homework_page, refresh_homework_page, HomeworkPage, (from: NaiveDate, to: NaiveDate),
        format!("homework/{from}/{to}"), 15 * MINUTE, |repo| repo.fetch_homework_page(from, to).await);
    /// Returns cached or current assignments without the homework page controls.
    pub async fn homework(&self, from: NaiveDate, to: NaiveDate) -> Result<Fetched<Vec<Homework>>> {
        Ok(self.homework_page(from, to).await?.map(|page| page.items))
    }

    /// Requests current assignments and binds their action handles.
    pub async fn refresh_homework(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Fetched<Vec<Homework>>> {
        Ok(self
            .refresh_homework_page(from, to)
            .await?
            .map(|page| page.items))
    }
    resource!(grades, refresh_grades, Grades, (period: PeriodSelection), format!("grades/{}", repo.period_cache_key(198, &period).await?),
        30 * MINUTE, |repo| Ok(parse::grades(&repo.fetch_period("DernieresNotes", 198, period, false).await?)));
    resource!(evaluations, refresh_evaluations, Vec<Evaluation>, (period: PeriodSelection), format!("evaluations/{}", repo.period_cache_key(201, &period).await?),
        30 * MINUTE, |repo| Ok(parse::evaluations(&repo.fetch_period("DernieresEvaluations", 201, period, false).await?)));
    resource!(report_card, refresh_report_card, ReportCard, (period: PeriodSelection), format!("report/{}", repo.period_cache_key(13, &period).await?),
        4 * HOUR, |repo| Ok(parse::report_card(&repo.fetch_period("PageBulletins", 13, period, true).await?)));
    resource!(competency_report, refresh_competency_report, CompetencyReport, (period: PeriodSelection),
        format!("competency-report/{}", repo.period_cache_key(100, &period).await?), 4 * HOUR, |repo|
        Ok(parse::competency_report(&repo.fetch_period("BulletinCompetences", 100, period, true).await?)));
    resource!(absences, refresh_absences, Attendance, (period: PeriodSelection), format!("attendance/period/{}", repo.period_cache_key(19, &period).await?),
        15 * MINUTE, |repo| Ok(parse::attendance(&repo.fetch_period("PagePresence", 19, period, false).await?)));
    resource!(
        absences_for_year,
        refresh_absences_for_year,
        Attendance,
        (),
        "attendance/year",
        15 * MINUTE,
        |repo| repo.fetch_attendance_year().await
    );
    resource!(
        convocations,
        refresh_convocations,
        Vec<Convocation>,
        (),
        "convocations",
        HOUR,
        |repo| {
            let context = repo.context().await?;
            let data = json!({ "eleve": context.resource_wire()? });
            Ok(parse::convocations(
                &repo
                    .call(Request::new("ListeConvocationsEleve", 19, data), &context)
                    .await?,
            ))
        }
    );
    resource!(news, refresh_news, News, (), "news", 15 * MINUTE, |repo| {
        repo.fetch_news().await
    });
    resource!(discussions, refresh_discussions, Discussions, (unread_only: bool),
    format!("discussions/{unread_only}"), 5 * MINUTE, |repo| repo.fetch_discussions(unread_only).await);
    resource!(menus, refresh_menus, Menus, (date: NaiveDate), format!("menus/{date}"),
        6 * HOUR, |repo| repo.fetch_menus(date).await);
    resource!(
        teaching_staff,
        refresh_teaching_staff,
        Vec<StaffMember>,
        (),
        "staff",
        DAY,
        |repo| repo.fetch_staff().await
    );
    resource!(
        document_inbox,
        refresh_document_inbox,
        DocumentInbox,
        (),
        "documents",
        DAY,
        |repo| {
            let value = repo
                .simple("Casier", 148, json!({ "genreRequeteCasier": 0 }))
                .await?;
            let mut inbox = parse::document_inbox(&value);
            repo.bind_document_inbox(&mut inbox, 148, &repo.context().await?);
            Ok(inbox)
        }
    );
    resource!(
        digital_textbooks,
        refresh_digital_textbooks,
        Vec<KioskResource>,
        (),
        "digital-textbooks",
        DAY,
        |repo| {
            let value = repo.simple("ManuelsNumeriques", 250, json!({})).await?;
            Ok(parse::digital_textbooks(&value))
        }
    );
    resource!(
        forum_topics,
        refresh_forum_topics,
        Vec<ForumTopic>,
        (),
        "pedagogical-forums",
        DAY,
        |repo| repo.fetch_forum_topics().await
    );
    resource!(user, refresh_user, User, (), "user/params", DAY, |repo| Ok(
        parse::user(&repo.api()?.user_params().await)
    ));
    resource!(
        user_information,
        refresh_user_information,
        UserInformation,
        (),
        "user/information",
        DAY,
        |repo| Ok(parse::user_information(
            &repo.simple("PageInfosPerso", 49, Value::Null).await?
        ))
    );
    resource!(
        child_information,
        refresh_child_information,
        ChildInformation,
        (),
        "user/child",
        DAY,
        |repo| Ok(parse::child_information(
            &repo.simple("PageMesEnfants", 22, Value::Null).await?
        ))
    );
    resource!(
        establishments,
        refresh_establishments,
        Vec<Establishment>,
        (),
        "establishments",
        DAY,
        |repo| Ok(parse::establishments(&repo.api()?.user_params().await))
    );
    resource!(
        notification_centre,
        refresh_notification_centre,
        NotificationCentre,
        (),
        "notifications",
        2 * MINUTE,
        |repo| Ok(parse::notification_centre(
            &repo.simple("CentraleNotifications", 7, json!({})).await?
        ))
    );
    resource!(agenda, refresh_agenda, Agenda, (week: i64), format!("agenda/{week}"), 30 * MINUTE, |repo| {
        if week < 1 { return Err(RepositoryError::Dates); }
        let data = json!({"NumeroSemaine": week, "avecEventsPasses": true, "uniquementMesEvenements": false,
            "avecRdvPartages": true, "AvecListeClasses": true, "listeFamillesFiltre": null});
        Ok(parse::agenda(&repo.simple("PageAgenda", 9, data).await?))
    });
    resource!(appointments, refresh_appointments, Appointments, (include_past: bool),
        format!("appointments/{include_past}"), HOUR, |repo|
        Ok(parse::appointments(&repo.simple("RDV", 284, json!({"type": "rdvcr_RDV", "avecRdvPasses": include_past})).await?)));
}

fn required_rows<'a>(payload: &'a Value, key: &'static str) -> Result<&'a [Value]> {
    parse::typed(&payload[key])
        .as_array()
        .filter(|rows| {
            rows.iter().all(|row| {
                let row = parse::typed(row);
                let has_id =
                    || row["N"].is_i64() || row["N"].as_str().is_some_and(|id| !id.is_empty());
                match key {
                    "ListeCours" => parse::datetime(&row["DateDuCours"]).is_some(),
                    "ListeTravauxAFaire" => {
                        has_id()
                            && parse::date(row.get("PourLe").unwrap_or(&row["pourLe"])).is_some()
                    }
                    "listeDevoirs" | "listeEvaluations" => {
                        has_id() && parse::date(&row["date"]).is_some()
                    }
                    "listeAbsences" => has_id() && row["G"].as_i64().is_some(),
                    "listeActualites" | "listeMessagerie" | "listeMessages" => has_id(),
                    _ => row.as_object().is_some_and(|row| !row.is_empty()),
                }
            })
        })
        .map(Vec::as_slice)
        .ok_or(RepositoryError::Partial(key))
}

fn check_attendance(payload: &Value) -> Result<()> {
    if let Some(message) = parse::typed(&payload["message"])
        .as_str()
        .filter(|value| !value.trim().is_empty())
    {
        return Err(RepositoryError::Refused(message.into()));
    }
    required_rows(payload, "listeAbsences")?;
    Ok(())
}

fn resource_tab(key: &str) -> Option<u32> {
    match key.split('/').next()? {
        "home" | "notifications" => Some(7),
        "timetable" => Some(16),
        "homework" => Some(88),
        "lesson-log" => Some(89),
        "lesson-detail" => key.split('/').nth(1)?.parse().ok(),
        "grades" => Some(198),
        "evaluations" => Some(201),
        "report" => Some(13),
        "competency-report" => Some(100),
        "attendance" | "convocations" => Some(19),
        "news" => Some(8),
        "discussions" => Some(131),
        "menus" => Some(10),
        "staff" => Some(37),
        "documents" => Some(148),
        "digital-textbooks" => Some(250),
        "pedagogical-forums" => Some(275),
        "user" if key == "user/information" => Some(49),
        "user" if key == "user/child" => Some(22),
        "agenda" => Some(9),
        "appointments" => Some(284),
        _ => None,
    }
}
