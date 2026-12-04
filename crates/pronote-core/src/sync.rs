//! Refreshes account data and compares it with the last successful observations.

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Days, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    model::*,
    repository::{school_week, PeriodSelection, Repository, Result},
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
    /// A received news item appeared.
    NewNews(Box<NewsItem>),
    /// A discussion gained messages, with its latest inbox metadata.
    NewMessage(Box<Discussion>),
    /// A discussion appeared in the inbox.
    NewDiscussion(Box<Discussion>),
    /// A report became available for a period.
    ReportPublished(PeriodSelection),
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
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Snapshot {
    grades: Option<Vec<Grade>>,
    homework: Option<Vec<Homework>>,
    attendance: Option<Vec<SchoolEvent>>,
    lessons: BTreeMap<i64, Vec<Lesson>>,
    news: Option<Vec<NewsItem>>,
    discussions: Option<Vec<Discussion>>,
    reports: BTreeMap<usize, bool>,
    evaluations: Option<Vec<Evaluation>>,
}

impl Repository {
    /// Refreshes the main resources using one session and records changes since the last run.
    ///
    /// The first successful read of a resource establishes its baseline. A failed
    /// read keeps the previous baseline so a later successful read can be compared.
    pub async fn sync(&self, today: NaiveDate) -> Result<SyncResult> {
        let _guard = self.sync_lock.lock().await;
        let key = format!("{}sync/v1", self.prefix);
        let mut snapshot: Snapshot = self
            .cache
            .try_get(&key)?
            .map(|(data, _)| serde_json::from_str(&data))
            .transpose()?
            .unwrap_or_default();
        let mut changes = Vec::new();
        let mut failures = Vec::new();
        let week = school_week(&self.instance_params().await?, today)?;
        let homework_end = today
            .checked_add_days(Days::new(14))
            .ok_or(crate::repository::RepositoryError::Dates)?;

        macro_rules! refresh {
            ($name:expr, $call:expr) => {
                match $call.await {
                    Ok(result) => Some(result.data),
                    Err(error) => {
                        failures.push(SyncFailure {
                            resource: $name.into(),
                            message: error.to_string(),
                        });
                        None
                    }
                }
            };
        }

        refresh!("home", self.refresh_home());
        if let Some(timetable) = refresh!("timetable", self.refresh_timetable_week(week)) {
            if let Some(previous) = snapshot.lessons.insert(week, timetable.lessons.clone()) {
                lesson_changes(&previous, &timetable.lessons, &mut changes);
            }
            snapshot.lessons.retain(|number, _| {
                (week.saturating_sub(1)..=week.saturating_add(1)).contains(number)
            });
        }
        if let Some(items) = refresh!("homework", self.refresh_homework(today, homework_end)) {
            compare(
                &mut snapshot.homework,
                items,
                homework_key,
                &mut changes,
                |old, task| match old {
                    None => Some(Change::NewHomework(Box::new(task.clone()))),
                    Some(previous) if previous.done != task.done => Some(if task.done {
                        Change::HomeworkDone(Box::new(task.clone()))
                    } else {
                        Change::HomeworkUndone(Box::new(task.clone()))
                    }),
                    _ => None,
                },
            );
        }
        let default = PeriodSelection::Default;
        if let Some(grades) = refresh!("grades", self.refresh_grades(default)) {
            compare(
                &mut snapshot.grades,
                grades.assignments,
                grade_key,
                &mut changes,
                |old, grade| {
                    old.is_none()
                        .then(|| Change::NewGrade(Box::new(grade.clone())))
                },
            );
        }
        if let Some(items) = refresh!("evaluations", self.refresh_evaluations(default)) {
            compare(
                &mut snapshot.evaluations,
                items,
                evaluation_key,
                &mut changes,
                |old, evaluation| {
                    old.is_none()
                        .then(|| Change::EvaluationAdded(Box::new(evaluation.clone())))
                },
            );
        }
        if let Some(attendance) = refresh!("attendance", self.refresh_absences_for_year()) {
            compare(
                &mut snapshot.attendance,
                attendance.events,
                event_key,
                &mut changes,
                |old, event| {
                    if old.is_some() {
                        return None;
                    }
                    let event = Box::new(event.clone());
                    match event.kind {
                        SchoolEventKind::Absence => Some(Change::NewAbsence(event)),
                        SchoolEventKind::Delay => Some(Change::NewDelay(event)),
                        SchoolEventKind::Punishment | SchoolEventKind::Sanction => {
                            Some(Change::NewPunishment(event))
                        }
                        _ => None,
                    }
                },
            );
        }
        if let Some(news) = refresh!("news", self.refresh_news()) {
            let items = news
                .modes
                .into_iter()
                .filter(|mode| mode.kind.unwrap_or_default() == 0)
                .flat_map(|mode| mode.items)
                .collect();
            compare(
                &mut snapshot.news,
                items,
                news_key,
                &mut changes,
                |old, item| {
                    old.is_none()
                        .then(|| Change::NewNews(Box::new(item.clone())))
                },
            );
        }
        if let Some(discussions) = refresh!("discussions", self.refresh_discussions(false)) {
            let roots = discussions
                .rows
                .into_iter()
                .filter(|row| row.depth.unwrap_or_default() == 0)
                .collect();
            compare(
                &mut snapshot.discussions,
                roots,
                discussion_identity,
                &mut changes,
                |old, discussion| match old {
                    None => Some(Change::NewDiscussion(Box::new(discussion.clone()))),
                    Some(previous)
                        if discussion.message_count.unwrap_or_default()
                            > previous.message_count.unwrap_or_default()
                            || (discussion.unread_count.unwrap_or_default()
                                > previous.unread_count.unwrap_or_default()
                                && previous.date_label != discussion.date_label) =>
                    {
                        Some(Change::NewMessage(Box::new(discussion.clone())))
                    }
                    _ => None,
                },
            );
        }

        if let Some(user) = refresh!("user", self.refresh_user()) {
            let resource = if self.account().space == pronote_protocol::Space::Parent {
                user.children
                    .get(self.account().selected_child.unwrap_or_default())
            } else {
                user.account.as_ref()
            };
            if let Some(periods) =
                resource.and_then(|resource| resource.periods.iter().find(|map| map.tab == 13))
            {
                // Trimesters and semesters fit within this bound. A server may
                // also advertise special report periods.
                for (index, _) in periods
                    .periods
                    .iter()
                    .enumerate()
                    .filter(|(_, period)| period.reference.kind != Some(4))
                    .take(8)
                {
                    let period = PeriodSelection::Index(index);
                    let is_default = periods
                        .default_period
                        .as_ref()
                        .is_some_and(|default| default.id == periods.periods[index].reference.id);
                    let selection = if is_default {
                        PeriodSelection::Default
                    } else {
                        period
                    };
                    if let Some(report) = refresh!("report", self.refresh_report_card(selection)) {
                        let published = !report.rows.is_empty() || report.overall.student.is_some();
                        let previous = snapshot.reports.insert(index, published);
                        if published && previous == Some(false) {
                            changes.push(Change::ReportPublished(period));
                        }
                    }
                }
            }
        }
        refresh!("lesson log", self.refresh_lesson_log(today, homework_end));
        refresh!("menus", self.refresh_menus(today));
        refresh!("staff", self.refresh_teaching_staff());
        refresh!("personal information", self.refresh_user_information());
        refresh!("notifications", self.refresh_notification_centre());
        refresh!("agenda", self.refresh_agenda(week));
        refresh!("appointments", self.refresh_appointments(false));

        let finished_at = Utc::now();
        self.cache.put(
            &key,
            &serde_json::to_string(&snapshot)?,
            finished_at.timestamp(),
        )?;
        Ok(SyncResult {
            finished_at,
            changes,
            failures,
        })
    }
}

fn compare<T, K>(
    previous: &mut Option<Vec<T>>,
    current: Vec<T>,
    key: impl Fn(&T) -> K,
    output: &mut Vec<Change>,
    change: impl Fn(Option<&T>, &T) -> Option<Change>,
) where
    K: Eq + std::hash::Hash,
{
    if let Some(previous) = previous.as_ref() {
        let mut grouped: HashMap<K, Vec<&T>> = HashMap::new();
        for row in previous.iter().rev() {
            grouped.entry(key(row)).or_default().push(row);
        }
        for row in &current {
            let old = grouped.get_mut(&key(row)).and_then(Vec::pop);
            output.extend(change(old, row));
        }
    }
    *previous = Some(current);
}

// Opaque server references can change at login. Compare stable local values
// and count repeated rows instead of using those references as snapshot keys.
fn homework_key(task: &Homework) -> impl Eq + std::hash::Hash {
    (
        subject_label(&task.subject),
        task.due,
        task.assigned,
        task.description.plain_text(),
    )
}

fn grade_key(grade: &Grade) -> impl Eq + std::hash::Hash {
    (
        subject_label(&grade.subject),
        grade.date,
        grade.reference.label.clone(),
        grade.scale.as_ref().map(|scale| scale.raw.clone()),
    )
}

fn evaluation_key(evaluation: &Evaluation) -> impl Eq + std::hash::Hash {
    (
        subject_label(&evaluation.subject),
        evaluation.date,
        evaluation.reference.label.clone(),
        evaluation.description.plain_text(),
    )
}

fn event_key(event: &SchoolEvent) -> impl Eq + std::hash::Hash {
    (
        event.kind.clone(),
        event.starts_at,
        subject_label(&event.subject),
        event.nature.as_ref().map(|nature| nature.label.clone()),
    )
}

fn news_key(item: &NewsItem) -> impl Eq + std::hash::Hash {
    (
        item.published_at,
        item.reference.label.clone(),
        item.author.as_ref().map(|author| author.label.clone()),
    )
}

fn discussion_identity(discussion: &Discussion) -> impl Eq + std::hash::Hash {
    (
        discussion.subject.clone(),
        discussion
            .initiator
            .as_ref()
            .map(|author| author.label.clone()),
        discussion.is_discussion,
    )
}

fn subject_label(subject: &Option<Subject>) -> Option<String> {
    subject
        .as_ref()
        .map(|subject| subject.reference.label.clone())
}

fn lesson_subjects(lesson: &Lesson) -> Vec<&str> {
    lesson
        .subjects
        .iter()
        .map(|subject| subject.reference.label.as_str())
        .collect()
}

fn lesson_changes(previous: &[Lesson], current: &[Lesson], output: &mut Vec<Change>) {
    let mut remaining = previous.iter().collect::<Vec<_>>();
    for lesson in current {
        let position = remaining
            .iter()
            .position(|old| {
                !lesson.reference.id.is_empty() && old.reference.id == lesson.reference.id
            })
            .or_else(|| {
                remaining.iter().position(|old| {
                    old.starts_at == lesson.starts_at
                        && lesson_subjects(old) == lesson_subjects(lesson)
                })
            })
            .or_else(|| {
                lesson
                    .modified
                    .then(|| {
                        remaining.iter().position(|old| {
                            old.starts_at.map(|date| date.date())
                                == lesson.starts_at.map(|date| date.date())
                                && lesson_subjects(old) == lesson_subjects(lesson)
                        })
                    })
                    .flatten()
            });
        let Some(old) = position.map(|position| remaining.remove(position)) else {
            if lesson.cancelled {
                output.push(Change::LessonCancelled(Box::new(lesson.clone())));
            } else if lesson.modified {
                output.push(Change::LessonModified(Box::new(lesson.clone())));
            }
            continue;
        };
        if lesson.cancelled && !old.cancelled {
            output.push(Change::LessonCancelled(Box::new(lesson.clone())));
        } else if !lesson.cancelled
            && (lesson.status != old.status
                || lesson.starts_at != old.starts_at
                || lesson.ends_at != old.ends_at
                || lesson.slot_count != old.slot_count
                || !lesson
                    .rooms
                    .iter()
                    .map(|room| &room.reference.label)
                    .eq(old.rooms.iter().map(|room| &room.reference.label))
                || !lesson
                    .teachers
                    .iter()
                    .map(|teacher| &teacher.reference.label)
                    .eq(old.teachers.iter().map(|teacher| &teacher.reference.label)))
        {
            output.push(Change::LessonModified(Box::new(lesson.clone())));
        }
    }
}
