//! Refreshes account data and compares it with the last successful observations.

use std::collections::BTreeMap;

use chrono::{DateTime, Days, NaiveDate, Utc};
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
    grades: BTreeMap<String, Vec<Grade>>,
    homework: Option<HomeworkObservation>,
    attendance: Option<Vec<SchoolEvent>>,
    seen_attendance: Vec<SchoolEvent>,
    lessons: BTreeMap<i64, Vec<Lesson>>,
    lesson_sessions: BTreeMap<i64, String>,
    news: Option<Vec<NewsItem>>,
    discussions: Option<Vec<ThreadObservation>>,
    inbox_session: String,
    reports: BTreeMap<String, bool>,
    reports_observed_on: Option<NaiveDate>,
    evaluations: BTreeMap<String, Vec<Evaluation>>,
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
struct ThreadObservation {
    root: Discussion,
    fingerprints: Option<Vec<String>>,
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
            news: None,
            discussions: None,
            inbox_session: String::new(),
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
        let year = self.school_year().await?;
        let key = self.snapshot_key()?;
        let previous = self.cache.try_get(&key)?;
        let mut snapshot = previous
            .as_ref()
            .and_then(|(raw, _)| serde_json::from_str::<Snapshot>(raw).ok())
            .unwrap_or_else(|| Snapshot::new(year));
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
            for number in (week - 1).max(1)..=week.saturating_add(1) {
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
            let same_session = shared.iter().all(|number| snapshot.lesson_sessions.get(number) == Some(&session));
            lesson_changes(&before, &after, same_session, &mut changes);
            snapshot.lesson_sessions.extend(observed.keys().map(|number| (*number, session.clone())));
            snapshot.lessons.extend(observed);
            snapshot.lessons.retain(|number, _| {
                (week.saturating_sub(1)..=week.saturating_add(1)).contains(number)
            });
            snapshot.lesson_sessions.retain(|number, _| snapshot.lessons.contains_key(number));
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
                    homework_changes(previous, &current, previous.session == session, &mut changes);
                }
                snapshot.homework = Some(current);
            }
        }
        if capabilities.allows(198) {
            for (key, selection, _) in self.period_choices(198).await? {
                if let Some(grades) = refresh!("grades", self.refresh_grades(selection)) {
                    use std::collections::btree_map::Entry;
                    match snapshot.grades.entry(key) {
                        Entry::Vacant(entry) => {
                            entry.insert(grades.assignments);
                        }
                        Entry::Occupied(mut entry) => observe_additions(
                            entry.get_mut(),
                            &grades.assignments,
                            grade_key,
                            |grade| {
                                changes.push(Change::NewGrade(Box::new(grade.clone())));
                            },
                        ),
                    }
                }
            }
        }
        if capabilities.allows(201) {
            for (key, selection, _) in self.period_choices(201).await? {
                if let Some(items) = refresh!("evaluations", self.refresh_evaluations(selection)) {
                    use std::collections::btree_map::Entry;
                    match snapshot.evaluations.entry(key) {
                        Entry::Vacant(entry) => {
                            entry.insert(items);
                        }
                        Entry::Occupied(mut entry) => observe_additions(
                            entry.get_mut(),
                            &items,
                            evaluation_key,
                            |evaluation| {
                                changes.push(Change::EvaluationAdded(Box::new(evaluation.clone())));
                            },
                        ),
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
                if let Some(previous) = &mut snapshot.news {
                    observe_additions(previous, &items, news_key, |item| {
                        changes.push(Change::NewNews(Box::new(item.clone())));
                    });
                } else {
                    snapshot.news = Some(items);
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
                            None => refresh!("message details", self.refresh_messages(&root)).map(
                                |messages| messages.items.iter().map(message_fingerprint).collect(),
                            ),
                        };
                        threads.push(ThreadObservation { root, fingerprints });
                    }
                    if let Some(previous) = snapshot.discussions.as_ref() {
                        discussion_changes(previous, &threads, same_session, &mut changes);
                    }
                    if threads.iter().all(|thread| thread.fingerprints.is_some()) {
                        snapshot.discussions = Some(threads);
                        snapshot.inbox_session.clone_from(&session);
                    }
                }
            }
        }

        if capabilities.allows(13) {
            let mut observed_report = false;
            for (key, selection, period) in self.period_choices(13).await? {
                if let Some(report) = refresh!("report", self.refresh_report_card(selection)) {
                    if let Some(published) = report.availability.published() {
                        let previous = snapshot.reports.insert(key, published);
                        let newly_advertised = previous.is_none() && snapshot.reports_observed_on.zip(period.publication_date)
                            .is_some_and(|(last, scheduled)| last < scheduled && scheduled <= today);
                        if published && (previous == Some(false) || newly_advertised) {
                            changes.push(Change::ReportPublished {
                                period: PeriodIdentity::from_period(&period),
                                label: period.reference.label,
                            });
                        }
                        observed_report = true;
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
        RepositoryError::UnavailableTab(_) | RepositoryError::Refused(_) => SyncFailureKind::Denied,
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
    !before.id.is_empty() && before.id != "0" && before.id == after.id && before.kind == after.kind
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
    for (old, new) in pair_unique(&mut old, &mut new, same_homework_subject) {
        homework_done_change(old, new, changes);
    }
    for task in &new {
        if task.due.is_some_and(|date| {
            (previous.from.max(current.from)..=previous.to.min(current.to)).contains(&date)
        }) && task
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
        item.reference.label.clone(),
        item.author.as_ref().map(|author| author.label.clone()),
    )
}

fn possessions(discussion: &Discussion) -> Vec<&str> {
    let mut ids = discussion
        .possessions
        .iter()
        .map(|row| row.id.as_str())
        .filter(|id| !id.is_empty())
        .collect::<Vec<_>>();
    ids.sort_unstable();
    ids
}

fn message_fingerprint(message: &Message) -> String {
    serde_json::json!([
        message.sent_at,
        message.sent_by_me,
        message.body,
        labels(message.attachments.iter().map(|file| &file.reference))
    ])
    .to_string()
}

fn discussion_changes(
    before: &[ThreadObservation],
    after: &[ThreadObservation],
    same_session: bool,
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
            let new_content = old
                .fingerprints
                .as_ref()
                .zip(thread.fingerprints.as_ref())
                .is_some_and(|(old, current)| {
                    current.iter().any(|fingerprint| !old.contains(fingerprint))
                });
            if new_possession || new_content {
                changes.push(Change::NewMessage(Box::new(thread.root.clone())));
            }
        } else if same_session
            && !possessions(&thread.root).is_empty()
            && before.iter().all(|old| {
                !possessions(&old.root).is_empty()
                    && !matching(old, thread)
                    && (old.root.subject != thread.root.subject
                        || old.root.initiator != thread.root.initiator)
            })
        {
            changes.push(Change::NewDiscussion(Box::new(thread.root.clone())));
        }
    }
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
    !old.subjects.is_empty()
        && labels(old.subjects.iter().map(|row| &row.reference))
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
        && old.modified == new.modified
        && old.cancelled == new.cancelled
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
    let (old, new) = unmatched(previous, current, |old, new| {
        same_class(old, new) && same_lesson_state(old, new)
    });
    let old: Vec<_> = old.into_iter().copied().collect();
    let new: Vec<_> = new.into_iter().copied().collect();
    for lesson in &new {
        let matching = |old: &Lesson, new: &Lesson| {
            (same_session
                && (same_reference(&old.reference, &new.reference)
                    || old
                        .log
                        .as_ref()
                        .zip(new.log.as_ref())
                        .is_some_and(|(old, new)| same_reference(old, new))))
                || (same_class(old, new)
                    && (old.starts_at == new.starts_at
                        || (!old.groups.is_empty()
                            && !old.teachers.is_empty()
                            && labels(old.teachers.iter().map(|row| &row.reference))
                                == labels(new.teachers.iter().map(|row| &row.reference)))))
        };
        let Some(old) = unique(&old, |old| matching(old, lesson))
            .filter(|old| unique(&new, |new| matching(old, new)).is_some())
        else {
            // A disappearance or an unmatched row is not evidence of cancellation or a move.
            continue;
        };
        if lesson.cancelled && !old.cancelled {
            output.push(Change::LessonCancelled(Box::new((*lesson).clone())));
        } else if !lesson.cancelled && old.starts_at != lesson.starts_at {
            output.push(Change::LessonMoved {
                before: Box::new(old.clone()),
                after: Box::new((*lesson).clone()),
            });
        } else if !lesson.cancelled && !same_lesson_state(old, lesson) {
            output.push(Change::LessonModified(Box::new((*lesson).clone())));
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
        let moved = lesson("new", "22/09/2026 10:00:00");
        let other = lesson("other", "23/09/2026 10:00:00");
        lesson_changes(&[&old], &[&moved, &other], false, &mut changes);
        assert!(changes.is_empty());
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
                    .map(|value| (*value).to_owned())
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
        let mut changes = Vec::new();
        discussion_changes(
            std::slice::from_ref(&previous),
            &[renamed],
            true,
            &mut changes,
        );
        discussion_changes(
            std::slice::from_ref(&previous),
            &[rotated],
            false,
            &mut changes,
        );
        assert!(changes.is_empty());
        discussion_changes(&[previous], &[replacement], true, &mut changes);
        assert!(matches!(changes.as_slice(), [Change::NewMessage(_)]));
    }
}
