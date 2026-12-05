//! Scoped, object-safe boundary between the controller and the repository.

use std::{future::Future, path::PathBuf, pin::Pin, time::Instant};

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};

use super::model::*;

/// Durable account and child IDs. A wire reference or child index is not an ID.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct Scope {
    pub account: String,
    pub child: String,
}

/// Whether to read only storage, use the normal repository policy, or force refresh.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadMode {
    CacheOnly,
    Normal,
    Force,
}

/// When the displayed copy was obtained. Connectivity is reported separately.
#[derive(Clone, Copy, Debug)]
pub enum Freshness {
    Fresh,
    Cached {
        fetched_at: DateTime<Utc>,
    },
    Stale {
        fetched_at: DateTime<Utc>,
        cause: Option<ProviderError>,
    },
}

impl Freshness {
    pub(crate) fn fetched_at(self) -> Option<DateTime<Utc>> {
        match self {
            Self::Fresh => None,
            Self::Cached { fetched_at } | Self::Stale { fetched_at, .. } => Some(fetched_at),
        }
    }

    pub(crate) fn supersedes(self, old: Option<Self>) -> bool {
        match (self.fetched_at(), old) {
            (Some(_), Some(Self::Fresh)) => false,
            (Some(new), Some(old)) => old.fetched_at().is_some_and(|at| new >= at),
            _ => true,
        }
    }
}

/// A successful read, which may have fallen back to stored data.
#[derive(Debug)]
pub struct Resource<T> {
    pub data: T,
    pub freshness: Freshness,
}

impl<T> Resource<T> {
    pub(crate) fn fresh(data: T) -> Self {
        Self {
            data,
            freshness: Freshness::Fresh,
        }
    }
}

/// Failure classes that the controller can distinguish from valid empty data.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ProviderError {
    #[error("network unavailable")]
    Offline,
    #[error("credentials rejected")]
    WrongCredentials,
    #[error("establishment suspended")]
    Suspended,
    #[error("resource unavailable")]
    Unavailable,
    #[error("access denied")]
    Forbidden,
    #[error("operation unsupported")]
    Unsupported,
    #[error("no stored copy")]
    CacheMiss,
    #[error("request timed out")]
    Timeout,
    #[error("request task failed")]
    TaskFailed,
}

/// A sendable operation, polled on the application's worker runtime.
pub type Request<'a, T> = Pin<Box<dyn Future<Output = Result<T, ProviderError>> + Send + 'a>>;

/// Advances a school-local server timestamp using elapsed time, independent of
/// the device's time zone and wall-clock changes.
pub struct SchoolClock {
    local: NaiveDateTime,
    observed_at: Instant,
}

impl SchoolClock {
    /// Anchors the clock to the instance response and when it was received.
    /// Demonstration instances can publish a different calendar from the server.
    pub fn from_instance(
        params: &pronote_protocol::session::InstanceParams,
        observed_at: Instant,
    ) -> Option<Self> {
        Some(Self {
            local: params.demo_date.or(params.server_date)?,
            observed_at,
        })
    }

    /// Returns school-local time for an elapsed-time observation.
    pub fn at(&self, instant: Instant) -> NaiveDateTime {
        chrono::Duration::from_std(instant.saturating_duration_since(self.observed_at))
            .ok()
            .and_then(|elapsed| self.local.checked_add_signed(elapsed))
            .unwrap_or(self.local)
    }
}

/// The school tabs with independent period metadata.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PeriodTab {
    Grades,
    Skills,
    Reports,
}

/// A read key includes the inputs that affect the identity of the response.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum ReadKey {
    Timetable { first: NaiveDate, last: NaiveDate },
    Homework { today: NaiveDate },
    Periods(PeriodTab),
    Grades(Option<String>),
    Skills(Option<String>),
    Reports(Option<String>),
    Attendance,
    Messages,
    News,
    Menus(NaiveDate),
    Teachers,
    Agenda { first: NaiveDate, last: NaiveDate },
    LessonLog { first: NaiveDate, last: NaiveDate },
    Documents,
    Detail(DetailKey),
}

/// A durable record ID for content loaded separately from its parent list.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum DetailKey {
    Lesson(String),
    Discussion(String),
    Report(String),
}

/// Identifies the kinds of detail read a provider implements.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DetailResource {
    Lesson,
    Discussion,
    Report,
}

impl DetailKey {
    /// Returns the capability needed to load this detail.
    pub fn resource(&self) -> DetailResource {
        match self {
            Self::Lesson(_) => DetailResource::Lesson,
            Self::Discussion(_) => DetailResource::Discussion,
            Self::Report(_) => DetailResource::Report,
        }
    }
}

/// Data returned for one key. A provider must never substitute another scope.
#[derive(Debug)]
pub enum SchoolResource {
    Timetable(Timetable),
    Homework(Vec<Homework>),
    Periods(Vec<Period>),
    Grades(Vec<Grades>),
    Skills(Vec<Evaluation>),
    Reports(Vec<Report>),
    Attendance(Attendance),
    Messages(Vec<Discussion>),
    News(Vec<Information>),
    Menus(Vec<Menu>),
    Teachers(Vec<TeachingStaff>),
    Agenda(Vec<AgendaEvent>),
    LessonLog(Vec<LessonLogEntry>),
    Documents(Vec<SchoolDocument>),
    LessonContent(LessonContent),
    Discussion(Discussion),
    Report(Report),
}

/// Capabilities checked both for display and immediately before submitting a write.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WriteKind {
    Homework,
    ReadThread,
    ReadNews,
    Vote,
    Send,
}

/// An action uses durable record IDs; the provider resolves current-session handles.
#[derive(Clone, Debug)]
pub enum Mutation {
    Homework {
        id: String,
        done: bool,
    },
    ReadThread {
        id: String,
    },
    ReadNews {
        id: String,
    },
    Vote {
        id: String,
        option: usize,
    },
    Send {
        target: MessageTarget,
        subject: String,
        body: String,
    },
}

/// A recipient or thread reference from the current scope.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MessageTarget {
    Recipient(String),
    Reply(String),
}

/// A provider-confirmed result. An uncertain result must never be retried automatically.
#[derive(Debug)]
pub enum WriteOutcome {
    Committed { thread: Option<String> },
    CommittedCacheFailed { thread: Option<String> },
    Failed(ProviderError),
    Uncertain,
}

/// File actions resolve an authenticated reference separately from external links.
#[derive(Clone, Debug)]
pub enum FileRequest {
    Attachment(String),
    Report(String),
}

/// A reference the platform can open or share after resolution on the worker.
#[derive(Debug)]
pub enum OpenFile {
    ContentUri(String),
    PrivatePath(PathBuf),
}

/// The account and child can be restored independently of cached school records.
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Startup {
    pub account: Option<String>,
    pub child: Option<String>,
    pub route: Option<SchoolRoute>,
    pub language: Option<String>,
    pub periods: std::collections::HashMap<PeriodTab, String>,
    pub week_offset: i32,
    pub day: usize,
    pub day_list: bool,
    pub filter: usize,
    pub theme_mode: usize,
    pub theme_seed: Option<usize>,
    pub reduced_motion: bool,
    /// Vertical offset in logical pixels for the restored destination.
    pub scroll_offset: f32,
}

/// A stable destination or record link, used by restoration and notification taps.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "page", content = "record", rename_all = "kebab-case")]
pub enum SchoolRoute {
    Home,
    Timetable {
        lesson: Option<String>,
        date: Option<NaiveDate>,
    },
    Homework(Option<String>),
    Grades(Option<String>),
    Skills(Option<String>),
    Reports(Option<String>),
    Attendance(Option<String>),
    Messages(Option<String>),
    News(Option<String>),
    Menus,
    Teachers,
    Identity,
    Settings,
    Agenda(Option<String>),
    LessonLog(Option<String>),
    Documents(Option<String>),
}

/// A cold or warm tap must be validated against the roster and permitted tab.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct NotificationTarget {
    pub scope: Scope,
    pub route: SchoolRoute,
}

impl NotificationTarget {
    /// The page payload to pass to `Services::notify`. The platform prepends
    /// `rustnote://` and sends the full URL back when the notification is tapped.
    pub fn page(&self) -> Result<String, serde_json::Error> {
        let payload = serde_json::to_string(self)?;
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("target", &payload)
            .finish();
        Ok(format!("notification?{query}"))
    }

    /// Decodes a platform link before the controller validates its scope and rights.
    pub fn from_link(link: &str) -> Option<Self> {
        let url = url::Url::parse(link).ok()?;
        if url.scheme() != "rustnote"
            || url.host_str() != Some("notification")
            || !url.path().is_empty()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
            || url.fragment().is_some()
        {
            return None;
        }
        let mut query = url.query_pairs();
        let (key, payload) = query.next()?;
        if key != "target" || query.next().is_some() {
            return None;
        }
        serde_json::from_str(&payload).ok()
    }
}

/// Provides school resources for a validated scope. Synchronous repository and
/// store calls belong in `spawn_blocking`; reads may be cancelled at any await.
pub trait DataProvider: Send + Sync {
    /// Returns remembered accounts and their currently validated student identities.
    fn accounts(&self) -> Request<'_, Resource<Vec<ClientInfo>>>;

    /// Reads one resource, honoring cache-only and forced-refresh policies.
    fn read(
        &self,
        scope: Scope,
        key: ReadKey,
        mode: ReadMode,
    ) -> Request<'_, Resource<SchoolResource>>;

    /// Specifies which detail reads this provider implements separately.
    /// Embedded detail remains usable for a provider that loads whole records.
    fn reads_detail(&self, _resource: DetailResource) -> bool {
        false
    }

    /// Applies a school action, returning success only after server confirmation.
    fn write(&self, _scope: Scope, _mutation: Mutation) -> Request<'_, WriteOutcome> {
        Box::pin(async { Ok(WriteOutcome::Failed(ProviderError::Unsupported)) })
    }

    /// Resolves an authenticated file for the platform opener.
    fn file(&self, _scope: Scope, _file: FileRequest) -> Request<'_, OpenFile> {
        Box::pin(async { Err(ProviderError::Unsupported) })
    }

    /// Reads non-secret preferences and the preferred account/route from storage.
    fn startup(&self) -> Request<'_, Startup> {
        Box::pin(async { Ok(Startup::default()) })
    }

    /// Persists non-secret preferences and the current validated route.
    fn save_startup(&self, _startup: Startup) -> Request<'_, ()> {
        Box::pin(async { Ok(()) })
    }

    /// Supplies a school-local clock, including the demo instance's clock offset.
    /// This synchronous accessor must not do I/O.
    fn school_now(&self, scope: Option<&Scope>) -> NaiveDateTime;

    /// Whether this provider supports adding an account by address.
    fn can_connect(&self) -> bool {
        false
    }

    /// Whether this provider can look up real establishments.
    fn can_discover(&self) -> bool {
        false
    }

    /// Returns establishments ordered by distance.
    fn establishments(&self) -> Request<'_, Resource<Vec<Establishment>>> {
        Box::pin(async { Err(ProviderError::Unsupported) })
    }

    /// Verifies credentials. Persist secrets only through the platform's secret store.
    fn connect(&self, _credentials: Credentials) -> Request<'_, Resource<ClientInfo>> {
        Box::pin(async { Err(ProviderError::Unsupported) })
    }
}

/// A safe startup until the repository/secret-store adapter is installed.
pub(crate) struct UnconfiguredProvider;

impl DataProvider for UnconfiguredProvider {
    fn accounts(&self) -> Request<'_, Resource<Vec<ClientInfo>>> {
        Box::pin(async { Ok(Resource::fresh(Vec::new())) })
    }

    fn read(&self, _: Scope, _: ReadKey, _: ReadMode) -> Request<'_, Resource<SchoolResource>> {
        Box::pin(async { Err(ProviderError::Unsupported) })
    }

    fn school_now(&self, _: Option<&Scope>) -> NaiveDateTime {
        chrono::Local::now().naive_local()
    }
}
