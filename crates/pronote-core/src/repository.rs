//! Account-scoped resource reads, explicit refreshes and server writes.

use std::{future::Future, sync::Arc};

use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
use pronote_protocol::{api, InstanceParams, Request, Space};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Mutex;

use crate::{
    accounts::{cache_prefix, Account, AccountError},
    api::PronoteApi,
    model::*,
    parse,
};
use pronote_store::{Cache, StoreError};

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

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
}

/// Selects a school period using the current tab's period list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PeriodSelection {
    /// Use the default period reported for the tab.
    #[default]
    Default,
    /// Use the period at the given zero-based index in the tab's list.
    Index(usize),
}

impl std::fmt::Display for PeriodSelection {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Default => formatter.write_str("default"),
            Self::Index(index) => write!(formatter, "{index}"),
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
}

struct Context {
    member: Option<Reference>,
    resource: Option<Reference>,
    class: Option<Reference>,
    periods: Vec<TabPeriods>,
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

    fn period(&self, tab: u32, selection: PeriodSelection) -> Result<Value> {
        let map = self
            .periods
            .iter()
            .find(|map| map.tab == tab)
            .ok_or(RepositoryError::Missing("period list for tab"))?;
        let period = match selection {
            PeriodSelection::Index(index) => map.periods.get(index),
            PeriodSelection::Default => map
                .default_period
                .as_ref()
                .and_then(|current| {
                    map.periods
                        .iter()
                        .find(|period| period.reference.id == current.id)
                })
                .or_else(|| {
                    map.periods
                        .iter()
                        .find(|period| period.active == Some(true))
                })
                .or_else(|| map.periods.first()),
        }
        .ok_or(RepositoryError::Missing("school period"))?;
        let value = wire(&period.reference);
        if value["N"].is_null() && value["G"].is_null() {
            return Err(RepositoryError::Missing("period reference"));
        }
        Ok(value)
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

fn typed_list(value: Value) -> Value {
    json!({ "_T": 24, "V": value })
}

fn checked_range(from: NaiveDate, to: NaiveDate) -> Result<()> {
    if from > to {
        Err(RepositoryError::Dates)
    } else {
        Ok(())
    }
}

impl Repository {
    /// Creates a repository with an authenticated API and a shared cache.
    pub fn new(account: Account, cache: Arc<dyn Cache>, api: Arc<dyn PronoteApi>) -> Result<Self> {
        if account.space != api.space() {
            return Err(RepositoryError::Space);
        }
        let mut repository = Self::cached_only(account, cache);
        repository.api = Some(api);
        Ok(repository)
    }

    /// Creates a repository that can display cached data before a session opens.
    pub fn cached_only(account: Account, cache: Arc<dyn Cache>) -> Self {
        let mut prefix = cache_prefix(&account.id);
        if account.space == Space::Parent {
            prefix.push_str(&format!(
                "child/{}/",
                account.selected_child.unwrap_or_default()
            ));
        }
        Self {
            account,
            api: None,
            cache,
            prefix,
            update_lock: Mutex::new(()),
            sync_lock: Mutex::new(()),
        }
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

    async fn context(&self) -> Result<Context> {
        let user = parse::user(&self.api()?.user_params().await);
        let resource = if self.account.space == Space::Parent {
            let child = user
                .children
                .into_iter()
                .nth(self.account.selected_child.unwrap_or_default())
                .ok_or(RepositoryError::Missing("selected child"))?;
            if child.reference.id.is_empty() {
                return Err(RepositoryError::Missing("child reference"));
            }
            Some(child)
        } else {
            user.account
        };
        let member = resource
            .as_ref()
            .filter(|_| self.account.space == Space::Parent)
            .map(|child| child.reference.clone());
        let resource = resource.unwrap_or_default();
        Ok(Context {
            member,
            resource: Some(resource.reference),
            class: resource.class.map(|class| class.reference),
            periods: resource.periods,
        })
    }

    async fn call(&self, request: Request, context: &Context) -> Result<Value> {
        Ok(self.api()?.call(request, context.member.as_ref()).await?)
    }

    async fn simple(&self, function: &'static str, tab: u32, data: Value) -> Result<Value> {
        let context = self.context().await?;
        self.call(Request::new(function, tab, data), &context).await
    }

    async fn load<T, F>(
        &self,
        key: impl AsRef<str> + Send,
        ttl: i64,
        force: bool,
        fetch: F,
    ) -> Result<Fetched<T>>
    where
        T: Serialize + DeserializeOwned + Send,
        F: Future<Output = Result<T>> + Send,
    {
        let key = format!("{}{}", self.prefix, key.as_ref());
        let _guard = self.update_lock.lock().await;
        let cached = self.cache.try_get(&key)?;
        if let Some((raw, written_at)) = &cached {
            let age = Utc::now().timestamp().saturating_sub(*written_at);
            if !force && (0..ttl).contains(&age) {
                if let Ok(data) = serde_json::from_str(raw) {
                    if let Some(fetched_at) = DateTime::from_timestamp(*written_at, 0) {
                        return Ok(Fetched {
                            data,
                            fetched_at,
                            freshness: Freshness::Fresh,
                        });
                    }
                }
            }
        }
        match fetch.await {
            Ok(data) => {
                let fetched_at = Utc::now();
                self.cache
                    .put(&key, &serde_json::to_string(&data)?, fetched_at.timestamp())?;
                Ok(Fetched {
                    data,
                    fetched_at,
                    freshness: Freshness::Fresh,
                })
            }
            Err(error)
                if !force
                    && matches!(
                        &error,
                        RepositoryError::Protocol(_)
                            | RepositoryError::Offline
                            | RepositoryError::Refused(_)
                    ) =>
            {
                let Some((raw, written_at)) = cached else {
                    return Err(error);
                };
                let Some(fetched_at) = DateTime::from_timestamp(written_at, 0) else {
                    return Err(error);
                };
                let Ok(data) = serde_json::from_str(&raw) else {
                    return Err(error);
                };
                log::debug!("using stale cached data for {key}");
                Ok(Fetched {
                    data,
                    fetched_at,
                    freshness: Freshness::Stale(fetched_at),
                })
            }
            Err(error) => Err(error),
        }
    }

    async fn fetch_timetable_week(&self, week: i64) -> Result<Timetable> {
        if week < 1 {
            return Err(RepositoryError::Dates);
        }
        let context = self.context().await?;
        let mut request = api::timetable(&json!({"ressource": context.resource_wire()?}), week);
        request.data["avecRetenuesEleve"] = json!(true);
        request.data["avecDisponibilites"] = json!(false);
        Ok(parse::timetable(&self.call(request, &context).await?))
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
        let mut timetable = parse::timetable(&self.call(request, &context).await?);
        timetable.lessons.retain(|lesson| {
            lesson
                .starts_at
                .is_none_or(|date| (from..=to).contains(&date.date()))
        });
        Ok(timetable)
    }

    async fn fetch_log(&self, tab: u32, from: NaiveDate, to: NaiveDate) -> Result<Value> {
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
        self.call(request, &context).await
    }

    async fn fetch_homework(&self, from: NaiveDate, to: NaiveDate) -> Result<Vec<Homework>> {
        let mut homework = parse::homework(&self.fetch_log(88, from, to).await?);
        homework.retain(|task| task.due.is_none_or(|date| (from..=to).contains(&date)));
        homework.sort_by_key(|task| (task.due, task.order));
        Ok(homework)
    }

    async fn fetch_lesson_log(&self, from: NaiveDate, to: NaiveDate) -> Result<LessonLog> {
        let mut log = parse::lesson_log(&self.fetch_log(89, from, to).await?);
        log.entries.retain(|entry| {
            entry
                .starts_at
                .is_none_or(|date| (from..=to).contains(&date.date()))
        });
        log.entries.sort_by_key(|entry| entry.starts_at);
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
        data[key] = context.period(tab, selection)?;
        self.call(Request::new(function, tab, data), &context).await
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
            None => json!({"periode": {"G": 1}}),
        };
        Ok(parse::attendance(
            &self.simple("PagePresence", 19, data).await?,
        ))
    }

    async fn fetch_messages(&self, discussion: &Discussion) -> Result<Messages> {
        let context = self.context().await?;
        let possessions = typed_list(json!(discussion
            .possessions
            .iter()
            .map(wire)
            .collect::<Vec<_>>()));
        let mut row = wire(&discussion.reference);
        row["estUneDiscussion"] = json!(discussion.is_discussion);
        row["objet"] = json!(discussion.subject);
        row["nombreMessages"] = json!(discussion.message_count);
        row["avecReponse"] = json!(discussion.can_reply);
        row["listePossessionsMessages"] = possessions.clone();
        row["lu"] = json!(discussion.read);
        row["estNonPossede"] = json!(discussion.non_owned);
        row["profondeur"] = json!(discussion.depth);
        for (key, reference) in [
            ("messagePourParticipants", &discussion.participant_message),
            ("dernierPossessionMessage", &discussion.latest_possession),
            ("messageFenetre", &discussion.window_message),
        ] {
            if let Some(reference) = reference {
                row[key] = json!({"_T": 24, "V": wire(reference)});
            }
        }
        if let Some(initiator) = &discussion.initiator {
            row["initiateur"] = json!(initiator.label);
        }
        if let Some(date) = &discussion.date_label {
            row["libelleDate"] = json!(date);
        }
        if let Some(count) = discussion.audience_count {
            row["nbPublic"] = json!(count);
        }
        let request = Request::new(
            "ListeMessages",
            131,
            json!({
                "message": row, "listePossessionsMessages": possessions,
                "marquerCommeLu": false, "estNonPossede": discussion.non_owned,
                "estSousDiscussion": discussion.depth.unwrap_or_default() > 0,
            }),
        );
        let result = parse::messages(&self.call(request, &context).await?);
        if let Some(message) = result
            .refresh_error
            .as_ref()
            .filter(|message| !message.is_empty())
        {
            return Err(RepositoryError::Refused(message.clone()));
        }
        Ok(result)
    }

    async fn fetch_staff(&self) -> Result<Vec<StaffMember>> {
        let context = self.context().await?;
        let mut request = api::teaching_staff();
        request.data = context.student_and_class()?;
        Ok(parse::teaching_staff(&self.call(request, &context).await?))
    }

    async fn fetch_news(&self) -> Result<News> {
        let context = self.context().await?;
        let mut request = api::news();
        request.data["genreRequeteActualite"] = json!(0);
        Ok(parse::news(&self.call(request, &context).await?))
    }

    async fn fetch_menus(&self, date: NaiveDate) -> Result<Menus> {
        let context = self.context().await?;
        let monday = date
            .checked_sub_days(Days::new(u64::from(date.weekday().num_days_from_monday())))
            .ok_or(RepositoryError::Dates)?;
        let mut request = api::menus(&monday.format("%d/%m/%Y").to_string());
        request.data["date"] = typed_date(monday);
        Ok(parse::menus(&self.call(request, &context).await?))
    }

    /// Marks an assignment done or undone using its current session reference.
    pub async fn set_homework_done(&self, task: &Homework, done: bool) -> Result<()> {
        if task.reference.id.is_empty() {
            return Err(RepositoryError::Missing("homework reference"));
        }
        let _guard = self.update_lock.lock().await;
        let mut entry = wire(&task.reference);
        entry["E"] = json!(2);
        entry["TAFFait"] = json!(done);
        let result = self
            .simple(
                "SaisieTAFFaitEleve",
                88,
                json!({
                    "listeTAF": typed_list(json!([entry]))
                }),
            )
            .await?;
        write_report(&result)?;
        self.invalidate(&["homework/", "home"])?;
        Ok(())
    }

    /// Marks a news item read using its current session reference and audience.
    pub async fn mark_news_read(&self, item: &NewsItem) -> Result<()> {
        if item.reference.id.is_empty() {
            return Err(RepositoryError::Missing("news reference"));
        }
        let _guard = self.update_lock.lock().await;
        let mut row = wire(&item.reference);
        row["E"] = json!(2);
        row["lue"] = json!(true);
        if let Some(kind) = item.audience_kind {
            row["genrePublic"] = json!(kind);
        }
        if !item.audience.is_null() {
            row["public"] = item.audience.clone();
        }
        let result = self
            .simple(
                "SaisieAccueil",
                7,
                json!({
                    "listeActualites": typed_list(json!([row]))
                }),
            )
            .await?;
        write_report(&result)?;
        self.invalidate(&["news", "home", "notifications"])?;
        Ok(())
    }

    /// Sends a message or reply to recipients from the current session.
    pub async fn send_message(&self, draft: &MessageDraft) -> Result<()> {
        if draft.recipients.is_empty() && draft.reply_to.is_none() {
            return Err(RepositoryError::Missing("message recipient"));
        }
        let _guard = self.update_lock.lock().await;
        let mut data = json!({
            "objet": draft.subject, "contenu": draft.body,
            "listeDestinataires": typed_list(json!(draft.recipients.iter().map(wire).collect::<Vec<_>>())),
        });
        if let Some(reply) = &draft.reply_to {
            data["messagePourReponse"] = wire(reply);
        }
        if let Some(action) = &draft.reply_action {
            data["bouton"] = wire(action);
        }
        let result = self.simple("SaisieMessage", 131, data).await?;
        write_report(&result)?;
        self.invalidate(&["discussions", "messages/"])?;
        Ok(())
    }

    fn invalidate(&self, keys: &[&str]) -> Result<()> {
        for key in keys {
            self.cache
                .try_remove_prefix(&format!("{}{key}", self.prefix))
                .map_err(RepositoryError::WriteCommitted)?;
        }
        Ok(())
    }

    /// Generates the report PDF and downloads it over the authenticated transport.
    pub async fn report_pdf(&self, period: PeriodSelection) -> Result<Vec<u8>> {
        let context = self.context().await?;
        let data = json!({
            "genreGenerationPDF": 2, "periode": context.period(13, period)?,
            "avecCodeCompetences": false, "options": {},
        });
        let result = self
            .call(Request::new("GenerationPDF", 13, data), &context)
            .await?;
        write_report(&result)?;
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

    async fn fetch_calendar_link(&self) -> Result<Option<String>> {
        let context = self.context().await?;
        let information = parse::user_information(
            &self
                .call(Request::new("PageInfosPerso", 49, Value::Null), &context)
                .await?,
        );
        let export = match context.member {
            Some(member) => information
                .calendar_exports
                .iter()
                .find(|entry| entry.reference.id == member.id),
            None => information.calendar_exports.first(),
        };
        let Some(export) = export else {
            return Ok(None);
        };
        let Some(secret) = export.secret.as_deref().filter(|secret| !secret.is_empty()) else {
            return Ok(None);
        };
        let mut url = self.account.root_url()?;
        let name = export.name.as_deref().unwrap_or("mesinformations");
        url.path_segments_mut()
            .map_err(|_| AccountError::Address)?
            .pop_if_empty()
            .push("ical")
            .push(&format!("{name}.ics"));
        let version = self
            .instance_params()
            .await?
            .version
            .ok_or(RepositoryError::Missing("instance version"))?;
        let mut query = url.query_pairs_mut();
        query
            .append_pair("icalsecurise", secret)
            .append_pair("version", &version);
        if let Some(extra) = export
            .supplement
            .as_deref()
            .filter(|extra| !extra.is_empty())
        {
            query.append_pair("param", extra);
        }
        drop(query);
        Ok(Some(url.to_string()))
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
    for key in ["messageRefusDest", "messageErreur", "message"] {
        if let Some(error) = parse::typed(&value[key])
            .as_str()
            .filter(|text| !text.is_empty())
        {
            return Err(RepositoryError::Refused(error.into()));
        }
    }
    Ok(())
}

pub(crate) fn discussion_key(discussion: &Discussion) -> String {
    // The list can give every root N:"0". This cache key is scoped to the current
    // session reference. Sync uses a separate identity that survives reconnection.
    let id = discussion.possessions.first().map_or_else(
        || discussion.reference.id.as_str(),
        |reference| reference.id.as_str(),
    );
    format!("{id}/{}", discussion.depth.unwrap_or_default())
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
    resource!(home, refresh_home, Home, (), "home", 5 * MINUTE, |repo| Ok(
        parse::home(
            &repo
                .simple("PageAccueil", 7, json!({"avecConseilDeClasse": true}))
                .await?
        )
    ));
    resource!(timetable_week, refresh_timetable_week, Timetable, (week: i64),
        format!("timetable/week/{week}"), 15 * MINUTE, |repo| repo.fetch_timetable_week(week).await);
    resource!(timetable_range, refresh_timetable_range, Timetable, (from: NaiveDate, to: NaiveDate),
        format!("timetable/range/{from}/{to}"), 15 * MINUTE, |repo| repo.fetch_timetable_range(from, to).await);
    resource!(lesson_content, refresh_lesson_content, LessonLog, (log: &Reference),
    format!("lesson/{}", log.id), HOUR, |repo| {
        if log.id.is_empty() { return Err(RepositoryError::Missing("lesson log reference")); }
        let mut log_ref = wire(log);
        log_ref["originesCategorie"] = typed_list(json!([]));
        Ok(parse::lesson_log(&repo.simple("donneesContenusCDT", 16, json!({"cahierDeTextes": log_ref})).await?))
    });
    resource!(lesson_log, refresh_lesson_log, LessonLog, (from: NaiveDate, to: NaiveDate),
        format!("lesson-log/{from}/{to}"), HOUR, |repo| repo.fetch_lesson_log(from, to).await);
    resource!(homework, refresh_homework, Vec<Homework>, (from: NaiveDate, to: NaiveDate),
        format!("homework/{from}/{to}"), 15 * MINUTE, |repo| repo.fetch_homework(from, to).await);
    resource!(grades, refresh_grades, Grades, (period: PeriodSelection), format!("grades/{period}"),
        30 * MINUTE, |repo| Ok(parse::grades(&repo.fetch_period("DernieresNotes", 198, period, false).await?)));
    resource!(evaluations, refresh_evaluations, Vec<Evaluation>, (period: PeriodSelection), format!("evaluations/{period}"),
        30 * MINUTE, |repo| Ok(parse::evaluations(&repo.fetch_period("DernieresEvaluations", 201, period, false).await?)));
    resource!(report_card, refresh_report_card, ReportCard, (period: PeriodSelection), format!("report/{period}"),
        4 * HOUR, |repo| Ok(parse::report_card(&repo.fetch_period("PageBulletins", 13, period, true).await?)));
    resource!(competency_report, refresh_competency_report, CompetencyReport, (period: PeriodSelection),
        format!("competency-report/{period}"), 4 * HOUR, |repo|
        Ok(parse::competency_report(&repo.fetch_period("BulletinCompetences", 100, period, true).await?)));
    resource!(absences, refresh_absences, Attendance, (period: PeriodSelection), format!("attendance/period/{period}"),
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
    format!("discussions/{unread_only}"), 5 * MINUTE, |repo| {
        let context = repo.context().await?;
        Ok(parse::discussions(&repo.call(api::discussions(unread_only), &context).await?))
    });
    resource!(messages, refresh_messages, Messages, (discussion: &Discussion),
        format!("messages/{}", discussion_key(discussion)), 5 * MINUTE, |repo| repo.fetch_messages(discussion).await);
    resource!(menus, refresh_menus, Menus, (date: NaiveDate), format!("menus/{}/{}", date.iso_week().year(), date.iso_week().week()),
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
    resource!(
        ical_link,
        refresh_ical_link,
        Option<String>,
        (),
        "ical",
        DAY,
        |repo| repo.fetch_calendar_link().await
    );
    resource!(appointments, refresh_appointments, Appointments, (include_past: bool),
        format!("appointments/{include_past}"), HOUR, |repo|
        Ok(parse::appointments(&repo.simple("RDV", 284, json!({"type": "rdvcr_RDV", "avecRdvPasses": include_past})).await?)));
}
