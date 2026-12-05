//! Refreshes account data and compares it with the last successful observations.

use std::collections::BTreeMap;

use chrono::{DateTime, Days, NaiveDate, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    accounts::removed_key,
    model::*,
    repository::{PeriodIdentity, Repository, RepositoryError, Result},
};

/// A change that may be shown in a local notification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Change {
    /// A grade appeared in the period.
    NewGrade(Box<Grade>),
    /// An assignment appeared in the upcoming homework.
    NewHomework(Box<Homework>),
    /// An assignment was marked done.
    HomeworkDone(Box<Homework>),
    /// An assignment was marked undone.
    HomeworkUndone(Box<Homework>),
    /// The school added an absence.
    NewAbsence(Box<SchoolEvent>),
    /// The school added a late arrival.
    NewDelay(Box<SchoolEvent>),
    /// The school added a punishment or sanction.
    NewPunishment(Box<SchoolEvent>),
    /// A lesson was cancelled.
    LessonCancelled(Box<Lesson>),
    /// A lesson's time, room, teachers, or status changed.
    LessonModified(Box<Lesson>),
    /// A matched lesson changed its start time.
    LessonMoved {
        /// Previous entry, including the former start time.
        before: Box<Lesson>,
        /// Current entry, including the new start time.
        after: Box<Lesson>,
    },
    /// A received news item appeared.
    NewNews(Box<NewsItem>),
    /// A discussion gained messages, with its latest inbox metadata.
    NewMessage(Box<Discussion>),
    /// A discussion appeared in the inbox.
    NewDiscussion(Box<Discussion>),
    /// A report became available for a period.
    ReportPublished {
        /// Identity used to select the report on the current session.
        period: PeriodIdentity,
        /// Display label supplied by the school.
        label: String,
    },
    /// A competency evaluation appeared.
    EvaluationAdded(Box<Evaluation>),
}

/// A resource refresh that failed while other refreshes continued.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncFailure {
    /// Resource that did not refresh.
    pub resource: String,
    /// The error returned by the repository.
    pub message: String,
    /// Whether data was denied, incomplete, or failed to load.
    pub kind: SyncFailureKind,
}

/// Whether a poll observed acceptable data or left the old observation intact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyncFailureKind {
    /// The account does not have this feature or access was refused.
    Denied,
    /// A response was received but could not establish complete coverage.
    Partial,
    /// A request or storage operation failed.
    Failed,
}

/// A durable change waiting for the application to acknowledge delivery.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingNotification {
    /// Stable delivery ID. Use it as the platform notification key before acknowledging.
    pub id: String,
    /// The observed change to deliver.
    pub change: Change,
}

/// Outcome of one synchronization run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncResult {
    /// Time when the snapshot was saved.
    pub finished_at: DateTime<Utc>,
    /// Changes compared with earlier successful refreshes.
    pub changes: Vec<Change>,
    /// Resources that could not be refreshed.
    pub failures: Vec<SyncFailure>,
    /// Resources that returned successful observations, including verified empties.
    pub observed: Vec<String>,
    /// Undelivered changes, including changes from previous syncs.
    pub pending: Vec<PendingNotification>,
}

#[derive(Deserialize, Serialize)]
struct Snapshot {
    year: NaiveDate,
    revision: String,
    grades: BTreeMap<String, Vec<PeriodRecord<Grade>>>,
    homework: Option<HomeworkObservation>,
    attendance: Option<Vec<SchoolEvent>>,
    seen_attendance: Vec<SchoolEvent>,
    lessons: BTreeMap<i64, Vec<Lesson>>,
    lesson_sessions: BTreeMap<i64, String>,
    #[serde(default)]
    seen_news: Option<Vec<PeriodRecord<NewsItem>>>,
    discussions: Option<Vec<ThreadObservation>>,
    inbox_session: String,
    #[serde(default)]
    inbox_observed_on: Option<NaiveDate>,
    reports: BTreeMap<String, bool>,
    reports_observed_on: Option<NaiveDate>,
    evaluations: BTreeMap<String, Vec<PeriodRecord<Evaluation>>>,
    pending: Vec<PendingNotification>,
}

#[derive(Deserialize, Serialize)]
struct HomeworkObservation {
    session: String,
    from: NaiveDate,
    to: NaiveDate,
    items: Vec<Homework>,
}

#[derive(Deserialize, Serialize)]
struct PeriodRecord<T> {
    session: String,
    item: T,
}

#[derive(Deserialize, Serialize)]
struct ThreadObservation {
    root: Discussion,
    fingerprints: Option<Vec<MessageFingerprint>>,
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
struct MessageFingerprint {
    at: Option<NaiveDateTime>,
    content: String,
}

impl Snapshot {
    fn new(year: NaiveDate) -> Self {
        Self {
            year,
            revision: String::new(),
            grades: BTreeMap::new(),
            homework: None,
            attendance: None,
            seen_attendance: Vec::new(),
            lessons: BTreeMap::new(),
            lesson_sessions: BTreeMap::new(),
            seen_news: None,
            discussions: None,
            inbox_session: String::new(),
            inbox_observed_on: None,
            reports: BTreeMap::new(),
            reports_observed_on: None,
            evaluations: BTreeMap::new(),
            pending: Vec::new(),
        }
    }
}

impl Repository {
    fn snapshot_key(&self) -> Result<String> {
        if self.account().space == pronote_protocol::Space::Parent
            && self.account().child_identity.is_none()
        {
            return Err(crate::accounts::AccountError::ReselectChild.into());
        }
        self.ensure_active()?;
        Ok(format!("{}sync/v3", self.prefix))
    }

    /// Returns undelivered changes without contacting the server.
    pub fn pending_notifications(&self) -> Result<Vec<PendingNotification>> {
        let key = self.snapshot_key()?;
        Ok(self
            .cache
            .try_get(&key)?
            .and_then(|(raw, _)| serde_json::from_str::<Snapshot>(&raw).ok())
            .map_or_else(Vec::new, |snapshot| snapshot.pending))
    }

    /// Acknowledges IDs after posting them. Repeated acknowledgments are harmless.
    pub fn acknowledge_notifications(&self, ids: &[String]) -> Result<()> {
        let key = self.snapshot_key()?;
        self.cache.transaction(&mut |tx| {
            let Some((raw, _)) = tx.get(&key)? else {
                return Ok(false);
            };
            let Some(mut snapshot) = serde_json::from_str::<Snapshot>(&raw).ok() else {
                return Ok(false);
            };
            let length = snapshot.pending.len();
            snapshot.pending.retain(|entry| !ids.contains(&entry.id));
            if snapshot.pending.len() == length {
                return Ok(false);
            }
            write_snapshot(tx, &key, &snapshot, Utc::now())?;
            Ok(true)
        })?;
        Ok(())
    }

    /// Refreshes the main resources using one session and records changes since the last run.
    ///
    /// The first successful read of a resource establishes its baseline. A failed
    /// read keeps the previous baseline so a later successful read can be compared.
    pub async fn sync(&self, today: NaiveDate) -> Result<SyncResult> {
        let _guard = self.sync_lock.lock().await;
        // Validate the roster even if every poll later returns incomplete data.
        let capabilities = self.sync_capabilities().await?;
        let (year, last_date) = self.school_year().await?;
        let key = self.snapshot_key()?;
        let previous = self.cache.try_get(&key)?;
        let mut snapshot = previous
            .as_ref()
            .and_then(|(raw, _)| serde_json::from_str::<Snapshot>(raw).ok())
            .unwrap_or_else(|| Snapshot::new(year));
        if snapshot.year > year {
            return Err(RepositoryError::ObsoleteSchoolYear);
        }
        if snapshot.year != year {
            let pending = std::mem::take(&mut snapshot.pending);
            snapshot = Snapshot::new(year);
            snapshot.pending = pending;
        }
        let session = self.observation_session()?;
        let mut changes = Vec::new();
        let mut failures = Vec::new();
        let mut observed_resources = Vec::new();
        let week = self.week_of(today).await?;
        let homework_end = today
            .checked_add_days(Days::new(14))
            .ok_or(crate::repository::RepositoryError::Dates)?;

        macro_rules! refresh {
            ($name:expr, $call:expr) => {
                match $call.await {
                    Ok(result) => {
                        observed_resources.push($name.into());
                        Some(result.data)
                    }
                    Err(error) => {
                        failures.push(SyncFailure {
                            resource: $name.into(),
                            message: error.to_string(),
                            kind: failure_kind(&error),
                        });
                        None
                    }
                }
            };
        }

        if capabilities.allows(16) {
            let mut observed = BTreeMap::new();
            let first_week = (week - 1).max(1);
            let last_week = last_date.map_or(week + 1, |end| {
                (week + 1).min(1 + (end - year).num_days().div_euclid(7))
            });
            for number in first_week..=last_week {
                if let Some(mut timetable) =
                    refresh!("timetable", self.refresh_timetable_week(number))
                {
                    timetable.lessons.retain(|lesson| {
                        lesson.starts_at.is_some_and(|date| {
                            1 + (date.date() - year).num_days().div_euclid(7) == number
                        })
                    });
                    observed.insert(number, timetable.lessons);
                }
            }
            // A course may have moved into a week that failed to load. Keep the
            // last complete bundle until both sides can be compared together.
            if (first_week..=last_week).all(|number| observed.contains_key(&number)) {
                let shared = observed
                    .keys()
                    .filter(|number| snapshot.lessons.contains_key(number))
                    .copied()
                    .collect::<Vec<_>>();
                let before = shared
                    .iter()
                    .flat_map(|number| snapshot.lessons[number].iter())
                    .collect::<Vec<_>>();
                let after = shared
                    .iter()
                    .flat_map(|number| observed[number].iter())
                    .collect::<Vec<_>>();
                let same_session = shared
                    .iter()
                    .all(|number| snapshot.lesson_sessions.get(number) == Some(&session));
                lesson_changes(&before, &after, same_session, &mut changes);
                snapshot.lesson_sessions = observed
                    .keys()
                    .map(|number| (*number, session.clone()))
                    .collect();
                snapshot.lessons = observed;
            }
        }
        if capabilities.allows(88) {
            if let Some(items) = refresh!("homework", self.refresh_homework(today, homework_end)) {
                let current = HomeworkObservation {
                    session: session.clone(),
                    from: today,
                    to: homework_end,
                    items,
                };
                if let Some(previous) = snapshot.homework.as_ref() {
                    homework_changes(
                        previous,
                        &current,
                        previous.session == session,
                        &mut changes,
                    );
                }
                snapshot.homework = Some(current);
            }
        }
        if capabilities.allows(198) {
            for (key, selection, _) in self.period_choices(198).await? {
                if let Some(grades) = refresh!("grades", self.refresh_grades(selection)) {
                    let baseline = snapshot.grades.contains_key(&key);
                    let seen = snapshot.grades.entry(key).or_default();
                    for grade in observe_period(
                        seen,
                        grades.assignments,
                        &session,
                        |grade| &grade.reference,
                        grade_key,
                    ) {
                        if baseline {
                            changes.push(Change::NewGrade(Box::new(grade.clone())));
                        }
                    }
                }
            }
        }
        if capabilities.allows(201) {
            for (key, selection, _) in self.period_choices(201).await? {
                if let Some(items) = refresh!("evaluations", self.refresh_evaluations(selection)) {
                    let baseline = snapshot.evaluations.contains_key(&key);
                    let seen = snapshot.evaluations.entry(key).or_default();
                    for evaluation in
                        observe_period(seen, items, &session, |row| &row.reference, evaluation_key)
                    {
                        if baseline {
                            changes.push(Change::EvaluationAdded(Box::new(evaluation.clone())));
                        }
                    }
                }
            }
        }
        if capabilities.allows(19) {
            if let Some(attendance) = refresh!("attendance", self.refresh_absences_for_year()) {
                if let Some(previous) = snapshot.attendance.replace(attendance.events.clone()) {
                    let (old, new) = unmatched(&previous, &attendance.events, |old, new| {
                        event_key(old) == event_key(new)
                    });
                    let (_, unseen) =
                        unmatched(&snapshot.seen_attendance, &attendance.events, |old, new| {
                            event_key(old) == event_key(new)
                        });
                    for event in new
                        .into_iter()
                        .filter(|event| unseen.iter().any(|row| std::ptr::eq(*event, *row)))
                    {
                        if old.iter().any(|old| old.kind == event.kind) {
                            continue;
                        }
                        let event = Box::new(event.clone());
                        changes.extend(match event.kind {
                            SchoolEventKind::Absence => Some(Change::NewAbsence(event)),
                            SchoolEventKind::Delay => Some(Change::NewDelay(event)),
                            SchoolEventKind::Punishment | SchoolEventKind::Sanction => {
                                Some(Change::NewPunishment(event))
                            }
                            _ => None,
                        });
                    }
                }
                observe_additions(
                    &mut snapshot.seen_attendance,
                    &attendance.events,
                    event_key,
                    |_| {},
                );
            }
        }
        if capabilities.allows(8) {
            if let Some(news) = refresh!("news", self.refresh_news()) {
                let items: Vec<_> = news
                    .modes
                    .into_iter()
                    .filter(|mode| mode.kind == Some(0))
                    .flat_map(|mode| mode.items)
                    .collect();
                let baseline = snapshot.seen_news.is_some();
                let seen = snapshot.seen_news.get_or_insert_with(Vec::new);
                for item in observe_period(seen, items, &session, |item| &item.reference, news_key)
                {
                    if baseline && item.published_at.is_some() && valid_reference(&item.reference) {
                        changes.push(Change::NewNews(Box::new(item.clone())));
                    }
                }
            }
        }
        if capabilities.allows(131) {
            if let Some(discussions) = refresh!("discussions", self.refresh_discussions(false)) {
                if discussions.disabled && discussions.rows.is_empty() {
                    observed_resources.pop();
                    failures.push(SyncFailure {
                        resource: "discussions".into(),
                        message: "messaging is disabled".into(),
                        kind: SyncFailureKind::Denied,
                    });
                } else {
                    let same_session = snapshot.inbox_session == session;
                    let mut threads = Vec::new();
                    for root in discussions
                        .rows
                        .into_iter()
                        .filter(|row| row.depth.unwrap_or_default() == 0)
                    {
                        let previous = snapshot.discussions.as_deref().unwrap_or_default();
                        let unchanged = same_session
                            .then(|| {
                                previous.iter().find(|old| {
                                    !root.possessions.is_empty()
                                        && possessions(&old.root) == possessions(&root)
                                })
                            })
                            .flatten();
                        let fingerprints = unchanged
                            .and_then(|old| old.fingerprints.clone())
                            .or_else(|| root.possessions.is_empty().then(Vec::new));
                        let fingerprints = match fingerprints {
                            Some(value) => Some(value),
                            None => refresh!("message details", self.refresh_messages(&root))
                                .and_then(|messages| {
                                    if messages.items.is_empty() {
                                        observed_resources.pop();
                                        failures.push(SyncFailure {
                                            resource: "message details".into(),
                                            message: "message possessions have no details".into(),
                                            kind: SyncFailureKind::Partial,
                                        });
                                        None
                                    } else {
                                        Some(
                                            messages
                                                .items
                                                .iter()
                                                .map(message_fingerprint)
                                                .collect(),
                                        )
                                    }
                                }),
                        };
                        threads.push(ThreadObservation { root, fingerprints });
                    }
                    if threads.iter().all(|thread| thread.fingerprints.is_some()) {
                        if let Some(previous) = snapshot.discussions.as_ref() {
                            discussion_changes(
                                previous,
                                &threads,
                                same_session,
                                snapshot.inbox_observed_on,
                                &mut changes,
                            );
                        }
                        snapshot.discussions = Some(threads);
                        snapshot.inbox_session.clone_from(&session);
                        snapshot.inbox_observed_on = Some(today);
                    }
                }
            }
        }

        if capabilities.allows(13) {
            let mut observed_report = false;
            for (key, selection, period) in self.period_choices(13).await? {
                if let Some(report) = refresh!("report", self.refresh_report_card(selection)) {
                    if let Some(published) = report.availability.published() {
                        let previous = snapshot.reports.get(&key).copied();
                        snapshot
                            .reports
                            .insert(key, published || previous == Some(true));
                        let newly_advertised = previous.is_none()
                            && snapshot
                                .reports_observed_on
                                .zip(period.publication_date)
                                .is_some_and(|(last, scheduled)| {
                                    last < scheduled && scheduled <= today
                                });
                        if published && (previous == Some(false) || newly_advertised) {
                            changes.push(Change::ReportPublished {
                                period: PeriodIdentity::from_period(&period),
                                label: period.reference.label,
                            });
                        }
                        observed_report = true;
                    } else {
                        observed_resources.pop();
                        let error = RepositoryError::Partial("report publication status");
                        failures.push(SyncFailure {
                            resource: "report".into(),
                            message: error.to_string(),
                            kind: failure_kind(&error),
                        });
                    }
                }
            }
            if observed_report {
                snapshot.reports_observed_on = Some(today);
            }
        }

        let finished_at = Utc::now();
        snapshot.revision = uuid::Uuid::new_v4().to_string();
        if self.observation_session()? != session {
            return Err(pronote_protocol::Error::SessionExpired.into());
        }
        snapshot
            .pending
            .extend(changes.iter().cloned().map(|change| PendingNotification {
                id: uuid::Uuid::new_v4().to_string(),
                change,
            }));
        let mut committed = false;
        self.cache.transaction(&mut |tx| {
            if tx.get(&removed_key(&self.account().id))?.is_some() || tx.get(&key)? != previous {
                return Ok(false);
            }
            write_snapshot(tx, &key, &snapshot, finished_at)?;
            committed = true;
            Ok(true)
        })?;
        if !committed {
            self.ensure_active()?;
            return Err(RepositoryError::ConcurrentSync);
        }
        Ok(SyncResult {
            finished_at,
            changes,
            failures,
            observed: observed_resources,
            pending: snapshot.pending,
        })
    }
}

fn write_snapshot(
    tx: &dyn pronote_store::CacheTransaction,
    key: &str,
    snapshot: &Snapshot,
    now: DateTime<Utc>,
) -> std::result::Result<(), pronote_store::StoreError> {
    let value = serde_json::to_string(snapshot)
        .map_err(|error| pronote_store::StoreError::Corrupted(error.to_string()))?;
    tx.put(key, &value, now.timestamp())
}

fn failure_kind(error: &RepositoryError) -> SyncFailureKind {
    match error {
        RepositoryError::Shared(error) => failure_kind(error),
        RepositoryError::Partial(_) => SyncFailureKind::Partial,
        RepositoryError::UnavailableTab(_)
        | RepositoryError::Refused(_)
        | RepositoryError::Protocol(
            pronote_protocol::Error::Refused(_)
            | pronote_protocol::Error::Http {
                status: 401 | 403, ..
            },
        ) => SyncFailureKind::Denied,
        _ => SyncFailureKind::Failed,
    }
}

fn observe_additions<T, K>(
    seen: &mut Vec<T>,
    current: &[T],
    key: impl Fn(&T) -> K,
    mut add: impl FnMut(&T),
) where
    K: Eq,
    T: Clone,
{
    let (_, added) = unmatched(seen, current, |old, new| key(old) == key(new));
    for row in added {
        add(row);
        seen.push(row.clone());
    }
}

// Current-session references distinguish a correction from a new same-key row.
// Across logins the display key only establishes continuity up to multiplicity.
fn observe_period<'a, T, K: Eq>(
    seen: &'a mut Vec<PeriodRecord<T>>,
    items: Vec<T>,
    session: &str,
    reference: impl Fn(&T) -> &Reference,
    key: impl Fn(&T) -> K,
) -> impl Iterator<Item = &'a T> {
    let previous_count = seen.len();
    let mut matched = vec![false; previous_count];
    let mut items = items.into_iter().map(Some).collect::<Vec<_>>();
    for item in &mut items {
        let current = item.as_ref().expect("unmatched current period row");
        if let Some(index) = seen.iter().enumerate().position(|(index, old)| {
            !matched[index]
                && old.session == session
                && same_reference(reference(&old.item), reference(current))
        }) {
            matched[index] = true;
            seen[index].item = item.take().expect("matched current period row");
        }
    }
    for item in items.into_iter().flatten() {
        let current_key = key(&item);
        let prior = seen[..previous_count]
            .iter()
            .enumerate()
            .position(|(index, old)| {
                !matched[index]
                    && (old.session != session
                        || !valid_reference(reference(&old.item))
                        || !valid_reference(reference(&item)))
                    && key(&old.item) == current_key
            });
        let row = PeriodRecord {
            item,
            session: session.into(),
        };
        if let Some(index) = prior {
            matched[index] = true;
            seen[index] = row;
        } else {
            seen.push(row);
        }
    }
    seen[previous_count..].iter().map(|row| &row.item)
}

fn unmatched<'old, 'new, T>(
    before: &'old [T],
    after: &'new [T],
    equivalent: impl Fn(&T, &T) -> bool,
) -> (Vec<&'old T>, Vec<&'new T>) {
    let mut before: Vec<_> = before.iter().collect();
    let mut added = Vec::new();
    for row in after {
        if let Some(position) = before.iter().position(|old| equivalent(old, row)) {
            before.swap_remove(position);
        } else {
            added.push(row);
        }
    }
    (before, added)
}

fn same_reference(before: &Reference, after: &Reference) -> bool {
    valid_reference(before) && before.id == after.id && before.kind == after.kind
}

fn valid_reference(reference: &Reference) -> bool {
    !reference.id.is_empty() && reference.id != "0"
}

fn homework_changes(
    previous: &HomeworkObservation,
    current: &HomeworkObservation,
    same_session: bool,
    changes: &mut Vec<Change>,
) {
    let unchanged = |old: &Homework, new: &Homework| {
        same_homework_subject(old, new)
            && old.due == new.due
            && old.assigned == new.assigned
            && old.description == new.description
            && old.done == new.done
    };
    let mut before = previous.items.iter().collect::<Vec<_>>();
    let mut after = current.items.iter().collect::<Vec<_>>();
    if same_session {
        let pairs = pair_unique(&mut before, &mut after, |old, new| {
            same_reference(&old.reference, &new.reference)
        });
        for (old, new) in pairs {
            homework_done_change(old, new, changes);
        }
    }
    let (old, new) = unmatched(&before, &after, |old, new| unchanged(old, new));
    let mut old = old.into_iter().copied().collect();
    let mut new = new.into_iter().copied().collect::<Vec<_>>();
    let overlap = previous.from.max(current.from)..=previous.to.min(current.to);
    let in_overlap = |task: &Homework| task.due.is_some_and(|date| overlap.contains(&date));
    for (old, new) in pair_unique(&mut old, &mut new, |old, new| {
        in_overlap(old)
            && in_overlap(new)
            && same_homework_subject(old, new)
            && (old.due == new.due
                || old
                    .assigned
                    .is_some_and(|assigned| Some(assigned) == new.assigned)
                || (!old.description.blocks.is_empty() && old.description == new.description))
    }) {
        homework_done_change(old, new, changes);
    }
    for task in &new {
        if in_overlap(task)
            && task
                .assigned
                .is_some_and(|date| previous.from < date && date <= current.from)
            && !old.iter().any(|other| same_homework_subject(other, task))
        {
            changes.push(Change::NewHomework(Box::new((*task).clone())));
        }
    }
}

fn same_homework_subject(old: &Homework, new: &Homework) -> bool {
    let subject = subject_label(&old.subject);
    subject.is_some_and(|name| !name.is_empty() && Some(name) == subject_label(&new.subject))
        && labels(old.teachers.iter().map(|teacher| &teacher.reference))
            == labels(new.teachers.iter().map(|teacher| &teacher.reference))
}

fn homework_done_change(old: &Homework, new: &Homework, changes: &mut Vec<Change>) {
    match (old.done, new.done) {
        (Some(false), Some(true)) => changes.push(Change::HomeworkDone(Box::new(new.clone()))),
        (Some(true), Some(false)) => changes.push(Change::HomeworkUndone(Box::new(new.clone()))),
        _ => {}
    }
}

// Evaluate all candidates before consuming any pair. Otherwise accepting a
// match can turn an ambiguous candidate into a seemingly unique one.
fn pair_unique<'old, 'new, T>(
    before: &mut Vec<&'old T>,
    after: &mut Vec<&'new T>,
    matches: impl Fn(&T, &T) -> bool,
) -> Vec<(&'old T, &'new T)> {
    let pairs = after
        .iter()
        .filter_map(|&new| {
            let old = unique(before, |old| matches(old, new))?;
            unique(after, |new| matches(old, new)).map(|_| (old, new))
        })
        .collect::<Vec<_>>();
    before.retain(|old| !pairs.iter().any(|(paired, _)| std::ptr::eq(*old, *paired)));
    after.retain(|new| !pairs.iter().any(|(_, paired)| std::ptr::eq(*new, *paired)));
    pairs
}

fn unique<'a, T>(items: &[&'a T], matching: impl Fn(&T) -> bool) -> Option<&'a T> {
    let mut matches = items.iter().copied().filter(|item| matching(item));
    matches.next().filter(|_| matches.next().is_none())
}

fn grade_key(grade: &Grade) -> impl Eq {
    (
        subject_label(&grade.subject),
        grade.date,
        grade.reference.label.clone(),
    )
}

fn evaluation_key(evaluation: &Evaluation) -> impl Eq {
    (
        subject_label(&evaluation.subject),
        evaluation.date,
        evaluation.reference.label.clone(),
        evaluation
            .teacher
            .as_ref()
            .map(|teacher| teacher.reference.label.clone()),
    )
}

fn event_key(event: &SchoolEvent) -> impl Eq {
    (
        event.kind.clone(),
        event.starts_at,
        subject_label(&event.subject),
    )
}

fn news_key(item: &NewsItem) -> impl Eq {
    (
        item.published_at,
        item.author.as_ref().map(|author| author.label.clone()),
    )
}

fn possessions(discussion: &Discussion) -> Vec<&str> {
    let mut ids = discussion
        .possessions
        .iter()
        .chain(&discussion.latest_possession)
        .map(|row| row.id.as_str())
        .filter(|id| !id.is_empty() && *id != "0")
        .collect::<Vec<_>>();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn message_fingerprint(message: &Message) -> MessageFingerprint {
    MessageFingerprint {
        at: message.sent_at,
        content: serde_json::json!([
            message.sent_by_me,
            message.body,
            labels(message.attachments.iter().map(|file| &file.reference))
        ])
        .to_string(),
    }
}

fn discussion_changes(
    before: &[ThreadObservation],
    after: &[ThreadObservation],
    same_session: bool,
    observed_on: Option<NaiveDate>,
    changes: &mut Vec<Change>,
) {
    let matching = |left: &ThreadObservation, right: &ThreadObservation| {
        same_session
            && possessions(&left.root)
                .iter()
                .any(|id| possessions(&right.root).contains(id))
            || left
                .fingerprints
                .as_ref()
                .zip(right.fingerprints.as_ref())
                .is_some_and(|(left, right)| {
                    left.iter().any(|fingerprint| right.contains(fingerprint))
                })
    };
    let old_all = before.iter().collect::<Vec<_>>();
    let new_all = after.iter().collect::<Vec<_>>();
    for thread in after {
        if let Some(old) = unique(&old_all, |old| matching(old, thread))
            .filter(|old| unique(&new_all, |new| matching(old, new)).is_some())
        {
            let new_possession = same_session
                && possessions(&thread.root)
                    .iter()
                    .any(|id| !possessions(&old.root).contains(id));
            let arrival_after_relogin = !same_session
                && old
                    .fingerprints
                    .as_ref()
                    .zip(thread.fingerprints.as_ref())
                    .is_some_and(|(old, current)| {
                        old.iter()
                            .filter_map(|row| row.at)
                            .max()
                            .is_some_and(|latest| {
                                current
                                    .iter()
                                    .any(|row| row.at.is_some_and(|at| at > latest))
                            })
                    });
            if new_possession || arrival_after_relogin {
                changes.push(Change::NewMessage(Box::new(thread.root.clone())));
            }
        } else if !possessions(&thread.root).is_empty()
            && before.iter().all(|old| !matching(old, thread))
            && (same_session
                && before.iter().all(|old| {
                    !possessions(&old.root).is_empty()
                        && (old.root.subject != thread.root.subject
                            || old.root.initiator != thread.root.initiator)
                })
                || observed_on.is_some_and(|date| thread_started_after(thread, date)))
        {
            changes.push(Change::NewDiscussion(Box::new(thread.root.clone())));
        }
    }
}

fn thread_started_after(thread: &ThreadObservation, date: NaiveDate) -> bool {
    let count = thread
        .root
        .message_count
        .and_then(|count| usize::try_from(count).ok());
    thread.fingerprints.as_ref().is_some_and(|messages| {
        !messages.is_empty()
            && Some(messages.len()) == count
            && messages
                .iter()
                .all(|message| message.at.is_some_and(|at| at.date() > date))
    })
}

fn subject_label(subject: &Option<Subject>) -> Option<String> {
    subject
        .as_ref()
        .map(|subject| subject.reference.label.clone())
}

fn labels<'a>(references: impl Iterator<Item = &'a Reference>) -> Vec<&'a str> {
    let mut labels: Vec<_> = references.map(|item| item.label.as_str()).collect();
    labels.sort_unstable();
    labels
}

fn same_class(old: &Lesson, new: &Lesson) -> bool {
    let subjects = labels(old.subjects.iter().map(|row| &row.reference));
    subjects.iter().any(|label| !label.is_empty()) && same_class_resources(old, new)
}

fn same_class_resources(old: &Lesson, new: &Lesson) -> bool {
    labels(old.subjects.iter().map(|row| &row.reference))
        == labels(new.subjects.iter().map(|row| &row.reference))
        && labels(old.groups.iter().map(|row| &row.reference))
            == labels(new.groups.iter().map(|row| &row.reference))
}

fn same_lesson_state(old: &Lesson, new: &Lesson) -> bool {
    old.starts_at == new.starts_at
        && old.ends_at == new.ends_at
        && old.slot == new.slot
        && old.slot_count == new.slot_count
        && old.status == new.status
        && old.status_label == new.status_label
        && old.online == new.online
        && old.meetings.is_empty() == new.meetings.is_empty()
        && old.modified == new.modified
        && old.cancelled == new.cancelled
        && old.replacement == new.replacement
        && same_class_resources(old, new)
        && labels(old.rooms.iter().map(|row| &row.reference))
            == labels(new.rooms.iter().map(|row| &row.reference))
        && labels(old.teachers.iter().map(|row| &row.reference))
            == labels(new.teachers.iter().map(|row| &row.reference))
}

fn lesson_changes(
    previous: &[&Lesson],
    current: &[&Lesson],
    same_session: bool,
    output: &mut Vec<Change>,
) {
    let mut before = previous.to_vec();
    let mut after = current.to_vec();
    let mut pairs = Vec::new();
    if same_session {
        pairs.extend(pair_unique(&mut before, &mut after, |old, new| {
            same_reference(&old.reference, &new.reference)
        }));
        pairs.extend(pair_unique(&mut before, &mut after, |old, new| {
            old.log
                .as_ref()
                .zip(new.log.as_ref())
                .is_some_and(|(old, new)| same_reference(old, new))
        }));
    }
    let (old, new) = unmatched(&before, &after, |old, new| {
        same_class(old, new) && same_lesson_state(old, new)
    });
    let mut old = old.into_iter().copied().collect();
    let mut new = new.into_iter().copied().collect();
    pairs.extend(pair_unique(&mut old, &mut new, |old, new| {
        same_class(old, new) && old.starts_at.is_some() && old.starts_at == new.starts_at
    }));
    pairs.extend(pair_unique(&mut old, &mut new, |old, new| {
        same_class(old, new)
            && old.starts_at.is_some()
            && new.starts_at.is_some()
            && old.groups.iter().any(|row| !row.reference.label.is_empty())
            && old
                .teachers
                .iter()
                .any(|row| !row.reference.label.is_empty())
            && labels(old.teachers.iter().map(|row| &row.reference))
                == labels(new.teachers.iter().map(|row| &row.reference))
    }));
    // Disappearance alone is not evidence of cancellation.
    for (old, lesson) in pairs {
        if lesson.cancelled && !old.cancelled {
            output.push(Change::LessonCancelled(Box::new(lesson.clone())));
        } else if !lesson.cancelled && old.starts_at != lesson.starts_at {
            output.push(Change::LessonMoved {
                before: Box::new(old.clone()),
                after: Box::new(lesson.clone()),
            });
        } else if !lesson.cancelled && !same_lesson_state(old, lesson) {
            output.push(Change::LessonModified(Box::new(lesson.clone())));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;
    use serde_json::json;

    fn date(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 9, day).unwrap()
    }

    #[test]
    fn homework_matches_unchanged_duplicates_and_excludes_rolling_entry() {
        let make = |id, due: u32, done| {
            json!({"N": id, "matiere": {"L": "Music"},
            "pourLe": format!("{due:02}/09/2026"), "donneLe": "01/09/2026",
            "descriptif": "Practice", "TAFFait": done})
        };
        let read = |rows| parse::homework(&json!({"listeTAF": rows}));
        let previous = HomeworkObservation {
            session: "prior".into(),
            from: date(1),
            to: date(15),
            items: read([
                make("a", 9, true),
                make("b", 9, false),
                make("expires", 1, false),
            ]),
        };
        let current = HomeworkObservation {
            session: "current".into(),
            from: date(2),
            to: date(16),
            items: read([
                make("rotated-b", 9, false),
                make("rotated-a", 9, true),
                make("enters", 16, false),
            ]),
        };
        let mut changes = Vec::new();
        homework_changes(&previous, &current, false, &mut changes);
        assert!(changes.is_empty());

        let mut edited = HomeworkObservation {
            session: "next".into(),
            from: date(3),
            to: date(17),
            items: read([
                make("b-new", 9, false),
                make("a-new", 10, false),
                make("enters", 16, false),
            ]),
        };
        edited.items[1].description = crate::text::RichText::from_plain("Updated instructions");
        homework_changes(&current, &edited, false, &mut changes);
        assert!(matches!(changes.as_slice(), [Change::HomeworkUndone(_)]));
    }

    #[test]
    fn homework_reference_wins_when_equal_rows_exchange_done_states() {
        let task = |id, done| {
            parse::homework(&json!({"listeTAF": [{
                "N": id, "matiere": {"L": "Music"}, "pourLe": "09/09/2026",
                "donneLe": "02/09/2026", "descriptif": "Practice", "TAFFait": done
            }]}))
            .remove(0)
        };
        let observation = |items| HomeworkObservation {
            session: "same".into(),
            from: date(2),
            to: date(16),
            items,
        };
        let before = observation(vec![task("first", false), task("second", true)]);
        let after = observation(vec![task("second", false), task("first", true)]);
        let mut changes = Vec::new();
        homework_changes(&before, &after, true, &mut changes);
        assert!(matches!(
            changes.as_slice(),
            [Change::HomeworkUndone(second), Change::HomeworkDone(first)]
                if second.reference.id == "second" && first.reference.id == "first"
        ));
    }

    #[test]
    fn homework_does_not_pair_expiring_and_entering_assignments_across_logins() {
        let task = |id, due: u32, done| {
            parse::homework(&json!({"listeTAF": [{
                "N": id, "matiere": {"L": "Music"}, "descriptif": "Practice",
                "pourLe": format!("{due:02}/09/2026"), "TAFFait": done
            }]}))
            .remove(0)
        };
        let before = HomeworkObservation {
            session: "first".into(),
            from: date(1),
            to: date(15),
            items: vec![task("expires", 1, true)],
        };
        let after = HomeworkObservation {
            session: "second".into(),
            from: date(2),
            to: date(16),
            items: vec![task("enters", 16, false)],
        };
        let mut changes = Vec::new();
        homework_changes(&before, &after, false, &mut changes);
        assert!(changes.is_empty());
    }

    #[test]
    fn news_title_edits_are_silent_but_same_key_replacements_can_notify() {
        let item = |id, title| {
            parse::news_item(&json!({"N": id, "L": title, "elmauteur": {"L": "School"},
                "dateDebut": "05/09/2026 10:15:00"}))
        };
        let mut seen = Vec::new();
        let mut poll = |session, item| {
            observe_period(
                &mut seen,
                vec![item],
                session,
                |item| &item.reference,
                news_key,
            )
            .count()
        };
        assert_eq!(poll("first", item("a", "Original title")), 1);
        assert_eq!(poll("second", item("b", "Edited title")), 0);
        assert_eq!(poll("second", item("c", "Edited title")), 1);
    }

    #[test]
    fn grades_recognize_corrections_and_same_key_replacements() {
        let grade = |id, mark, scale| {
            parse::grades(&json!({"listeDevoirs": [{
                "N": id, "G": 6, "L": "Test", "date": "09/09/2026",
                "note": mark, "bareme": scale
            }]}))
            .assignments
            .remove(0)
        };
        let mut seen = Vec::new();
        fn reference(row: &Grade) -> &Reference {
            &row.reference
        }
        assert_eq!(
            observe_period(
                &mut seen,
                vec![grade("original", "14", "20")],
                "first login",
                reference,
                grade_key,
            )
            .count(),
            1
        );
        assert_eq!(
            observe_period(
                &mut seen,
                vec![grade("rotated", "17", "30")],
                "next login",
                reference,
                grade_key,
            )
            .count(),
            0
        );
        assert_eq!(
            observe_period(
                &mut seen,
                vec![grade("rotated", "18", "30")],
                "next login",
                reference,
                grade_key,
            )
            .count(),
            0
        );
        assert_eq!(
            observe_period(
                &mut seen,
                vec![grade("replacement", "18", "30")],
                "next login",
                reference,
                grade_key,
            )
            .map(|row| row.reference.id.as_str())
            .collect::<Vec<_>>(),
            ["replacement"]
        );
    }

    fn lesson(id: &str, when: &str) -> Lesson {
        parse::timetable(&json!({"ListeCours": [{
            "N": id, "DateDuCours": when, "duree": 2, "place": 0,
            "ListeContenus": [
                {"G": 16, "L": "Music"}, {"G": 16, "L": "Drama"},
                {"G": 3, "L": "Lee"}, {"G": 3, "L": "Kim"},
                {"G": 17, "L": "Room 1"}, {"G": 17, "L": "Room 2"},
                {"G": 1, "L": "Class 1"}
            ]
        }]}))
        .lessons
        .remove(0)
    }

    #[test]
    fn lessons_ignore_reference_rotation_and_order_and_report_high_confidence_moves() {
        let old = lesson("old", "21/09/2026 10:00:00");
        let mut unchanged = lesson("rotated", "21/09/2026 10:00:00");
        unchanged.subjects.reverse();
        unchanged.teachers.reverse();
        unchanged.rooms.reverse();
        let mut changes = Vec::new();
        lesson_changes(&[&old], &[&unchanged], false, &mut changes);
        lesson_changes(&[&old], &[], false, &mut changes);
        assert!(changes.is_empty());
        for time in [
            "21/09/2026 12:00:00",
            "22/09/2026 10:00:00",
            "28/09/2026 10:00:00",
        ] {
            let moved = lesson("new", time);
            lesson_changes(&[&old], &[&moved], false, &mut changes);
            assert!(
                matches!(changes.pop(), Some(Change::LessonMoved {before, after})
                if before.starts_at == old.starts_at && after.starts_at == moved.starts_at)
            );
        }
        let mut changed = unchanged.clone();
        changed.slot = Some(2);
        changed.online = true;
        lesson_changes(&[&old], &[&changed], false, &mut changes);
        assert!(matches!(changes.pop(), Some(Change::LessonModified(_))));
        let mut reassigned = old.clone();
        reassigned.groups[0].reference.label = "Class 2".into();
        lesson_changes(&[&old], &[&reassigned], true, &mut changes);
        assert!(matches!(changes.pop(), Some(Change::LessonModified(_))));
        let moved = lesson("new", "22/09/2026 10:00:00");
        let other = lesson("other", "23/09/2026 10:00:00");
        lesson_changes(&[&old], &[&moved, &other], false, &mut changes);
        assert!(changes.is_empty());

        let exact = lesson("old", "24/09/2026 10:00:00");
        lesson_changes(&[&old], &[&moved, &exact], true, &mut changes);
        assert!(matches!(
            changes.as_slice(),
            [Change::LessonMoved { after, .. }] if after.starts_at == exact.starts_at
        ));
    }

    #[test]
    fn messages_use_possessions_and_fingerprints_not_read_state_or_counts() {
        let thread = |ids, unread, title, fingerprints: &[&str]| ThreadObservation {
            root: parse::discussions(&json!({"listeMessagerie": [{
                "N": "0", "objet": title, "nombreMessages": 2,
                "nbNonLus": unread, "listePossessionsMessages": ids
            }]}))
            .rows
            .remove(0),
            fingerprints: Some(
                fingerprints
                    .iter()
                    .map(|value| MessageFingerprint {
                        at: date(1).and_hms_opt(9, if *value == "first" { 0 } else { 1 }, 0),
                        content: (*value).to_owned(),
                    })
                    .collect(),
            ),
        };
        let previous = thread(
            json!([{"N": "first"}, {"N": "second"}]),
            0,
            "Original",
            &["first", "second"],
        );
        let renamed = thread(
            json!([{"N": "second"}, {"N": "first"}]),
            2,
            "Renamed",
            &["second", "first"],
        );
        let rotated = thread(
            json!([{"N": "rotated-first"}, {"N": "rotated-second"}]),
            2,
            "Renamed",
            &["first", "second"],
        );
        let replacement = thread(
            json!([{"N": "first"}, {"N": "third"}]),
            2,
            "Renamed",
            &["first", "third"],
        );
        let edited = thread(
            json!([{"N": "rotated-first"}, {"N": "rotated-second"}]),
            2,
            "Renamed",
            &["first", "updating a message does not send it again"],
        );
        let mut changes = Vec::new();
        discussion_changes(
            std::slice::from_ref(&previous),
            &[renamed],
            true,
            None,
            &mut changes,
        );
        discussion_changes(
            std::slice::from_ref(&previous),
            &[rotated],
            false,
            None,
            &mut changes,
        );
        discussion_changes(
            std::slice::from_ref(&previous),
            &[edited],
            false,
            None,
            &mut changes,
        );
        assert!(changes.is_empty());
        discussion_changes(
            std::slice::from_ref(&previous),
            &[replacement],
            true,
            None,
            &mut changes,
        );
        assert!(matches!(changes.as_slice(), [Change::NewMessage(_)]));

        let mut new_thread = thread(
            json!([{"N": "different"}, {"N": "fresh"}]),
            2,
            "Same subject",
            &["new message", "new reply"],
        );
        for message in new_thread.fingerprints.as_mut().unwrap() {
            message.at = date(3).and_hms_opt(9, 0, 0);
        }
        changes.clear();
        discussion_changes(
            std::slice::from_ref(&previous),
            std::slice::from_ref(&new_thread),
            false,
            Some(date(3)),
            &mut changes,
        );
        assert!(changes.is_empty());
        discussion_changes(
            &[previous],
            &[new_thread],
            false,
            Some(date(2)),
            &mut changes,
        );
        assert!(matches!(changes.as_slice(), [Change::NewDiscussion(_)]));
    }
}
