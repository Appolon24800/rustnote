//! Scoped, object-safe boundary between the controller and the repository.

use std::{
    future::Future,
    path::PathBuf,
    pin::Pin,
    time::{Duration, Instant},
};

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

/// The spaces an instance offers for a sign-in by address.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignInSpaces {
    /// Spaces that take a PRONOTE password: student, then parent.
    pub direct: Vec<bool>,
    /// Spaces whose sign-in goes through the school portal, in a browser:
    /// student, then parent.
    pub delegated: Vec<bool>,
}

impl SignInSpaces {
    /// Whether the instance offers no space this client can sign in to.
    pub fn is_empty(&self) -> bool {
        self.direct.is_empty() && self.delegated.is_empty()
    }
}

/// Failure classes that the controller can distinguish from valid empty data.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ProviderError {
    #[error("network unavailable")]
    Offline,
    #[error("credentials rejected")]
    WrongCredentials,
    #[error("saved account needs a new sign-in")]
    SignInRequired,
    #[error("PRONOTE suspended this IP address")]
    Suspended,
    #[error("PRONOTE is limiting requests")]
    RateLimited,
    #[error("resource unavailable")]
    Unavailable,
    #[error("access denied")]
    Forbidden,
    #[error("operation unsupported")]
    Unsupported,
    #[error("no stored copy")]
    CacheMiss,
    #[error("instance cannot be reached")]
    InstanceUnavailable,
    #[error("instance version unsupported")]
    InstanceVersion,
    #[error("instance delegates sign-in to a portal Rustnote cannot run")]
    DelegatedSignIn,
    /// The user closed the school portal before it handed over a sign-in.
    #[error("portal sign-in cancelled")]
    PortalCancelled,
    /// The school portal did not hand over a sign-in in the time given.
    #[error("portal sign-in timed out")]
    PortalTimedOut,
    /// The sign-in ended on a page that is not the espace of the instance.
    #[error("portal sign-in ended away from the espace")]
    PortalPage,
    /// The portal or the instance refused the sign-in.
    #[error("portal sign-in refused")]
    PortalRefused,
    /// The instance gave no mobile token for this application.
    #[error("portal sign-in gave no mobile token")]
    PortalNoToken,
    /// The platform has no in-app browser to sign in with.
    #[error("portal sign-in unavailable")]
    PortalUnavailable,
    /// The browser could not run the transaction: a cookie it did not
    /// store, a page renderer that ended, a portal that left HTTPS, or a
    /// report that did not stand its check.
    #[error("portal sign-in failed")]
    PortalFailed,
    #[error("QR code or confirmation code invalid")]
    InvalidCode,
    #[error("request timed out")]
    Timeout,
    #[error("request task failed")]
    TaskFailed,
}

/// Time the interface gives a sign-in by password or by QR code before it
/// reports a timeout and stops waiting for it. Every request of the protocol
/// has a shorter time of its own, so a sign-in that needs this long is one
/// the network is failing. The sign-in goes on, and its outcome follows
/// when it has one.
pub const SIGN_IN_TIME: Duration = Duration::from_secs(60);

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

    pub(super) fn restored(local: NaiveDateTime, observed_at: DateTime<Utc>) -> Self {
        let age = Utc::now()
            .signed_duration_since(observed_at)
            .max(chrono::Duration::zero());
        Self {
            local: local.checked_add_signed(age).unwrap_or(local),
            observed_at: Instant::now(),
        }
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
    Home,
    Identity,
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
    ContentsResources { first: NaiveDate, last: NaiveDate },
    Documents,
    DigitalTextbooks,
    PedagogicalForums,
    Detail(DetailKey),
}

/// A durable record ID for content loaded separately from its parent list.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum DetailKey {
    Lesson(String),
    Discussion(String),
    Forum(String),
    Report(String),
}

/// Identifies the kinds of detail read a provider implements.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DetailResource {
    Lesson,
    Discussion,
    Forum,
    Report,
}

impl DetailKey {
    /// Returns the capability needed to load this detail.
    pub fn resource(&self) -> DetailResource {
        match self {
            Self::Lesson(_) => DetailResource::Lesson,
            Self::Discussion(_) => DetailResource::Discussion,
            Self::Forum(_) => DetailResource::Forum,
            Self::Report(_) => DetailResource::Report,
        }
    }
}

/// Data returned for one key. A provider must never substitute another scope.
#[derive(Debug)]
pub enum SchoolResource {
    Home(Box<SchoolData>),
    Identity(Identity),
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
    ContentsResources(Vec<LessonLogEntry>),
    Documents(Vec<SchoolDocument>),
    DigitalTextbooks(Vec<SchoolDocument>),
    PedagogicalForums(Vec<SchoolDocument>),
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
/// Row of the cache that holds the [`Startup`] record. The background sync
/// reads the categories of notifications the family kept there.
pub(crate) const STARTUP_KEY: &str = "ui/startup-v1";

#[derive(Clone, Default, Deserialize, Serialize)]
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
    pub notification_categories: Option<std::collections::BTreeSet<String>>,
    pub sync_minutes: Option<u64>,
    /// School destinations the user chose to hide from navigation.
    pub hidden_destinations: std::collections::HashSet<String>,
    /// Vertical offset in logical pixels for the restored destination.
    pub scroll_offset: f32,
}

impl Startup {
    pub(crate) fn sync_interval(&self) -> std::time::Duration {
        let minutes = self.sync_minutes.unwrap_or(60).clamp(15, 24 * 60);
        std::time::Duration::from_secs(minutes * 60)
    }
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
    ContentsResources(Option<String>),
    Documents(Option<String>),
    DigitalTextbooks(Option<String>),
    PedagogicalForums(Option<String>),
}

/// A cold or warm tap must be validated against the roster and permitted tab.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct NotificationTarget {
    pub scope: Scope,
    pub route: SchoolRoute,
}

impl NotificationTarget {
    /// Encodes this target as the page payload of a platform link.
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

    /// Removes an account from this device with its credential, its saved
    /// data and its session, and stops the periodic sync when no account is
    /// left. A session the user chose not to keep is only dropped.
    fn remove_account(&self, _id: String) -> Request<'_, ()> {
        Box::pin(async { Err(ProviderError::Unsupported) })
    }

    /// Revalidates one remembered account and its parent roster online.
    fn refresh_account(&self, _id: String) -> Request<'_, Option<ClientInfo>> {
        Box::pin(async { Ok(None) })
    }

    /// Reads the server's home resource as a single snapshot.
    fn reads_home(&self) -> bool {
        false
    }

    /// Loads contact details separately from cached account metadata.
    fn needs_identity(&self) -> bool {
        false
    }

    /// Indicates that account restoration and initial reads use only local storage.
    fn primes_cache(&self) -> bool {
        false
    }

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

    /// Whether a sent message may answer an existing discussion. A provider
    /// without a repository command for replies leaves the reply action out.
    fn can_reply(&self) -> bool {
        true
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

    /// Whether this platform can scan an enrollment code.
    fn can_scan(&self) -> bool {
        false
    }

    /// Lists the spaces at a manually entered address, with how each one
    /// takes a sign-in.
    fn login_spaces(&self, _address: String) -> Request<'_, SignInSpaces> {
        Box::pin(async {
            Ok(SignInSpaces {
                direct: vec![false, true],
                delegated: Vec::new(),
            })
        })
    }

    /// Whether this platform can run the browser of a portal sign-in.
    fn can_connect_portal(&self) -> bool {
        false
    }

    /// Time the interface gives a sign-in by password or by QR code before
    /// it reports a timeout. See [`SIGN_IN_TIME`].
    fn sign_in_time(&self) -> Duration {
        SIGN_IN_TIME
    }

    /// Time the interface gives a sign-in through the school portal before
    /// it reports a timeout. The browser ends the transaction itself at the
    /// time of the enrollment; this ends the wait of the interface.
    fn portal_time(&self) -> Duration {
        SIGN_IN_TIME
    }

    /// Signs in to the space `parent` selects at `address` through the
    /// school portal, in the platform's browser, and enrolls this
    /// application with the mobile token the instance hands over.
    fn connect_portal(
        &self,
        _address: String,
        _parent: bool,
        _remember: bool,
    ) -> Request<'_, Resource<ClientInfo>> {
        Box::pin(async { Err(ProviderError::Unsupported) })
    }

    /// Enrolls a scanned code using the separate four-digit confirmation code.
    fn connect_qr(
        &self,
        _text: String,
        _pin: String,
        _remember: bool,
    ) -> Request<'_, Resource<ClientInfo>> {
        Box::pin(async { Err(ProviderError::Unsupported) })
    }

    /// Verifies credentials. Persist secrets only through the platform's secret store.
    fn connect(&self, _credentials: Credentials) -> Request<'_, Resource<ClientInfo>> {
        Box::pin(async { Err(ProviderError::Unsupported) })
    }
}
