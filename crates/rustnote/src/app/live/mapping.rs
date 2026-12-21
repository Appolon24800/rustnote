use chrono::NaiveDate;
use pronote_core::{
    model as core, parse,
    repository::{MessageRecipient, PeriodIdentity, QuestionAnswer, SurveyAnswer},
};
use serde_json::Value;

use super::super::model::*;

pub(super) fn record_id<T: serde::Serialize>(identity: T) -> String {
    // These IDs can appear in saved routes. Keep the algorithm stable between builds.
    let bytes = serde_json::to_vec(&identity).expect("serializable record identity");
    let hash = bytes.iter().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016x}")
}

pub(super) fn period_id(period: &core::Period) -> String {
    let identity =
        serde_json::to_vec(&PeriodIdentity::from_period(period)).expect("serializable period");
    pronote_protocol::crypto::hex_lower(&identity)
}

pub(super) fn periods(table: core::TabPeriods) -> Vec<Period> {
    table
        .periods
        .iter()
        .filter(|row| row.reference.kind == Some(2))
        .map(|row| Period {
            id: period_id(row),
            starts: row.start,
            ends: row.end,
            name_key: String::new(),
            label: Some(row.reference.label.clone()),
            current: table.default_period.as_ref().map_or_else(
                || row.active == Some(true),
                |current| {
                    if current.id.is_empty() {
                        current.label == row.reference.label
                    } else {
                        current.id == row.reference.id
                    }
                },
            ),
        })
        .collect()
}

fn label(row: Option<&core::Reference>) -> String {
    row.map_or("", |row| row.label.trim()).to_owned()
}

fn color(value: Option<&str>) -> u32 {
    value
        .and_then(|value| u32::from_str_radix(value.trim_start_matches('#'), 16).ok())
        .map_or(0xff506080, |value| value | 0xff000000)
}

fn subject(row: Option<&core::Subject>, fallback: &str, tint: Option<&str>) -> Subject {
    let name = row
        .map_or(fallback, |row| row.reference.label.trim())
        .to_owned();
    Subject {
        id: record_id(&name),
        short_name: name.clone(),
        name,
        color: color(tint.or_else(|| row.and_then(|row| row.colour.as_deref()))),
    }
}

fn labels<'a>(rows: impl IntoIterator<Item = &'a core::Reference>) -> String {
    rows.into_iter()
        .map(|row| row.label.trim())
        .filter(|label| !label.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn lesson_id(row: &core::Lesson) -> String {
    record_id((
        row.starts_at,
        row.slot,
        labels(row.subjects.iter().map(|row| &row.reference)),
        labels(row.groups.iter().map(|row| &row.reference)),
        labels(row.teachers.iter().map(|row| &row.reference)),
    ))
}

pub(super) fn timetable(source: &str, table: core::Timetable) -> Timetable {
    Timetable {
        slots: table
            .slots
            .iter()
            .map(|row| {
                Some(GridSlot {
                    start: row.start?,
                    end: row.end?,
                })
            })
            .collect::<Option<Vec<_>>>()
            .unwrap_or_default(),
        lessons: table
            .lessons
            .iter()
            .filter_map(|row| {
                let mut subject = subject(
                    row.subjects.first(),
                    &row.reference.label,
                    row.colour.as_deref(),
                );
                if row.subjects.len() > 1 {
                    subject.name = labels(row.subjects.iter().map(|row| &row.reference));
                    subject.short_name.clone_from(&subject.name);
                }
                Some(Lesson {
                    id: format!("{source}/{}/{}", row.starts_at?.date(), lesson_id(row)),
                    subject,
                    starts: row.starts_at?,
                    ends: row.ends_at,
                    place: row.slot.and_then(|value| usize::try_from(value).ok()),
                    duration_slots: row.slot_count.and_then(|value| usize::try_from(value).ok()),
                    teacher: labels(row.teachers.iter().map(|row| &row.reference)),
                    room: labels(row.rooms.iter().map(|row| &row.reference)),
                    group: labels(row.groups.iter().map(|row| &row.reference)),
                    status_label: row.status_label.clone(),
                    status: match row.status {
                        core::LessonStatus::Normal | core::LessonStatus::Online => {
                            LessonStatus::Scheduled
                        }
                        core::LessonStatus::Cancelled => LessonStatus::Cancelled,
                        core::LessonStatus::Modified => LessonStatus::Modified,
                        core::LessonStatus::Notice(_) => LessonStatus::Scheduled,
                    },
                    content: String::new(),
                    attachments: Vec::new(),
                })
            })
            .collect(),
    }
}

pub(super) fn homework_id(row: &core::Homework) -> String {
    record_id((
        row.due,
        row.assigned,
        row.lesson_date,
        row.subject.as_ref().map(|row| &row.reference.label),
        row.description.plain_text(),
        labels(row.teachers.iter().map(|row| &row.reference)),
    ))
}

pub(super) fn attachment_id(file: &core::Attachment) -> String {
    record_id((&file.filename, &file.reference.label))
}

pub(super) fn attachments(owner: &str, rows: &[core::Attachment]) -> Vec<Attachment> {
    rows.iter()
        .filter_map(|file| {
            let name = file.filename.as_deref().unwrap_or(&file.reference.label);
            let url = file.url.as_deref().unwrap_or_default();
            if file.internal || url.is_empty() {
                return (super::ATTACHMENT_AVAILABLE && file.reference.kind == Some(1)).then(
                    || Attachment {
                        name: name.into(),
                        url: String::new(),
                        reference: Some(format!("{owner}/{}", attachment_id(file))),
                    },
                );
            }
            url::Url::parse(url).ok().filter(|url| {
                url.scheme() == "https"
                    && url.has_host()
                    && url.username().is_empty()
                    && url.password().is_none()
            })?;
            Some(Attachment {
                name: name.into(),
                url: url.into(),
                reference: None,
            })
        })
        .collect()
}

pub(super) fn homework(rows: Vec<core::Homework>) -> Vec<Homework> {
    rows.iter()
        .filter_map(|row| {
            let id = homework_id(row);
            Some(Homework {
                subject: subject(row.subject.as_ref(), "", row.colour.as_deref()),
                due: row.due?,
                title: row.theme_label.clone().unwrap_or_default(),
                description: row.description.plain_text(),
                done: row.done.unwrap_or_default(),
                // The repository changes the done state only where the
                // official client shows its switch: not for an online
                // submission and not for a quiz answered in PRONOTE.
                manual_switch: row.done.is_some()
                    && !matches!(row.submission_kind, Some(2 | 3))
                    && !row.is_quiz,
                attachments: attachments(&format!("homework/{id}"), &row.attachments),
                id,
            })
        })
        .collect()
}

fn number(value: Option<&core::GradeValue>) -> Option<f32> {
    match value?.value {
        core::GradeMark::Number(value) => Some(value as f32),
        _ => None,
    }
}

fn average(row: &core::Averages) -> Average {
    Average {
        student: number(row.student.as_ref()),
        class: number(row.class.as_ref()),
        min: number(row.minimum.as_ref()),
        max: number(row.maximum.as_ref()),
        change: None,
        scale: number(row.scale.as_ref().or(row.default_scale.as_ref())),
    }
}

pub(super) fn school_links(links: Vec<core::UsefulLink>) -> Vec<SchoolLink> {
    links
        .into_iter()
        .filter_map(|row| {
            let url = row
                .url
                .as_deref()
                .and_then(super::super::actions::safe_https);
            let label = row.label.trim();
            let comment = row.comment.plain_text();
            let label = if label.is_empty() {
                url.as_ref()
                    .and_then(url::Url::host_str)
                    .unwrap_or_default()
            } else {
                label
            };
            if label.is_empty() && comment.is_empty() {
                return None;
            }
            Some(SchoolLink {
                label: label.to_owned(),
                url: url.map(String::from).unwrap_or_default(),
                comment,
            })
        })
        .collect()
}

pub(super) fn grades(data: core::Grades, period_id: String) -> Grades {
    use std::collections::HashMap;
    // The same subject can have separate grading services. Join by the
    // service reference within this response, even when the names match.
    fn add_subject(
        rows: &mut Vec<SubjectGrades>,
        services: &mut HashMap<String, usize>,
        row: core::SubjectAverage,
    ) {
        let mut subject = subject(Some(&row.subject), "", None);
        let reference = row.subject.reference.id;
        if !reference.is_empty() {
            services.insert(reference.clone(), rows.len());
        }
        if rows.iter().any(|r| r.subject.id == subject.id) {
            subject.id = record_id((&subject.name, &reference, rows.len()));
        }
        rows.push(SubjectGrades {
            subject,
            average: average(&row.averages),
            coefficient: None,
            grades: Vec::new(),
        });
        for service in row.services {
            add_subject(rows, services, service);
        }
    }
    let mut subjects = Vec::new();
    let mut services = HashMap::new();
    for row in data.subjects {
        add_subject(&mut subjects, &mut services, row);
    }
    for row in data.assignments {
        let subject = subject(row.subject.as_ref(), "", None);
        let id = record_id((
            &subject.name,
            row.date,
            &row.reference.label,
            row.coefficient,
            &row.reference.id,
        ));
        let mark = match row.mark.as_ref().map(|mark| &mark.value) {
            Some(core::GradeMark::Number(value)) => GradeMark::Score(*value as f32),
            Some(core::GradeMark::Absent) => GradeMark::Absent,
            Some(core::GradeMark::AbsentZero) => GradeMark::AbsentZero,
            Some(core::GradeMark::Exempt) => GradeMark::Excused,
            Some(core::GradeMark::Unfit) => GradeMark::Unfit,
            Some(core::GradeMark::NotGraded) => GradeMark::Ungraded,
            Some(core::GradeMark::NotReturned) => GradeMark::NotReturned,
            Some(core::GradeMark::NotReturnedZero) => GradeMark::NotReturnedZero,
            Some(core::GradeMark::Congratulations) => GradeMark::Congratulations,
            Some(core::GradeMark::Code(_) | core::GradeMark::Other) => GradeMark::Ungraded,
            Some(core::GradeMark::Empty) | None => GradeMark::Missing,
        };
        let index = row
            .service
            .as_ref()
            .and_then(|service| services.get(&service.id).copied())
            .or_else(|| subjects.iter().position(|row| row.subject.id == subject.id))
            .unwrap_or_else(|| {
                subjects.push(SubjectGrades {
                    subject,
                    average: Average::default(),
                    coefficient: None,
                    grades: Vec::new(),
                });
                subjects.len() - 1
            });
        subjects[index].grades.push(Grade {
            id,
            date: row.date,
            title: row.reference.label,
            mark,
            out_of: number(row.scale.as_ref().or(row.default_scale.as_ref())),
            class_average: number(row.class_average.as_ref()),
            minimum: number(row.minimum.as_ref()),
            maximum: number(row.maximum.as_ref()),
            optional: row.optional,
            bonus: row.bonus,
            coefficient: row.coefficient.map(|value| value as f32),
            comment: row.comment.plain_text(),
        });
    }
    Grades {
        period_id,
        average: average(&data.overall),
        subjects,
    }
}

pub(super) fn skills(rows: Vec<core::Evaluation>, period: String) -> Vec<Evaluation> {
    rows.into_iter()
        .filter_map(|row| {
            let date = row.date?;
            let subject = subject(row.subject.as_ref(), "", None);
            let teacher = label(row.teacher.as_ref().map(|row| &row.reference));
            let description = row.description.plain_text();
            let levels: Vec<_> = row
                .levels
                .iter()
                .map(|level| {
                    level
                        .abbreviation
                        .as_deref()
                        .unwrap_or(&level.reference.label)
                })
                .collect();
            Some(Evaluation {
                id: record_id((&subject.name, date, &row.reference.label, &teacher)),
                period_id: period.clone(),
                subject,
                title: row.reference.label,
                date,
                teacher,
                description: [description, levels.join(", ")]
                    .into_iter()
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n"),
                level: None,
            })
        })
        .collect()
}

pub(super) fn report(
    row: core::ReportCard,
    period_id: String,
    date: Option<NaiveDate>,
    files: bool,
) -> Report {
    /// The comments of a row, one under the other. A comment that has a
    /// title keeps it in front, because a report names who signs each of
    /// its general comments. A comment that repeats an earlier one is left
    /// out: the demonstration account publishes the same comment twice
    /// for every subject.
    fn comments(rows: &[core::Appreciation]) -> String {
        let mut lines: Vec<String> = Vec::new();
        for row in rows {
            let text = row.text.plain_text();
            if text.is_empty() {
                continue;
            }
            let title = row.title.as_deref().map(str::trim).unwrap_or("");
            let line = if title.is_empty() {
                text
            } else {
                format!("{title} : {text}")
            };
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
        lines.join("\n")
    }
    fn add_rows(report: &mut Vec<ReportSubject>, rows: Vec<core::ReportRow>) {
        for row in rows {
            report.push(ReportSubject {
                subject: subject(
                    row.subject.as_ref(),
                    &row.reference.label,
                    row.colour.as_deref(),
                ),
                teacher: labels(row.teachers.iter().map(|row| &row.reference)),
                average: average(&row.averages),
                absent_hours: row
                    .absence
                    .absences
                    .as_deref()
                    .and_then(|value| value.parse().ok()),
                comment: comments(&row.appreciations),
            });
            add_rows(report, row.children);
        }
    }
    let published = row.availability.published() == Some(true);
    // Without the reference of its period, the report has nothing to download.
    let document = (published && files && !period_id.is_empty()).then(|| Attachment {
        name: "PDF".into(),
        url: String::new(),
        reference: Some(period_id.clone()),
    });
    let mut subjects = Vec::new();
    add_rows(&mut subjects, row.rows);
    let comment = row
        .message
        .or(row.publication_notice)
        .unwrap_or_else(|| comments(&row.comments));
    Report {
        document,
        period_id,
        published,
        published_on: date,
        subjects,
        comment,
    }
}

pub(super) fn attendance(rows: Vec<core::SchoolEvent>) -> Attendance {
    let mut data = Attendance::default();
    for row in rows {
        let Some(starts) = row.starts_at.or(row.requested_at) else {
            continue;
        };
        let reason = labels(&row.reasons);
        let reason = if reason.is_empty() {
            row.comment.plain_text()
        } else {
            reason
        };
        let id = record_id((row.reference.kind, starts, row.ends_at, &reason));
        let minutes = row
            .duration
            .and_then(|value| u32::try_from(value.round() as i64).ok())
            .unwrap_or_default();
        match row.kind {
            core::SchoolEventKind::Absence => data.absences.push(Absence {
                id,
                starts,
                ends: row.ends_at.unwrap_or(starts),
                reason,
                justified: row.justified == Some(true),
            }),
            core::SchoolEventKind::Delay => data.delays.push(Delay {
                id,
                at: starts,
                minutes,
                reason,
                justified: row.justified == Some(true),
            }),
            core::SchoolEventKind::Punishment
            | core::SchoolEventKind::Sanction
            | core::SchoolEventKind::Exclusion
            | core::SchoolEventKind::ProtectiveMeasure => data.punishments.push(Punishment {
                id,
                at: starts,
                name: label(row.nature.as_ref()),
                reason,
                given_by: label(row.decision_by.as_ref().or(row.requested_by.as_ref())),
                duration_minutes: minutes,
                assignment: row.circumstances.plain_text(),
            }),
            _ => {}
        }
    }
    data
}

pub(super) fn discussion_id(row: &core::Discussion) -> String {
    record_id((
        &row.subject,
        row.is_discussion,
        label(row.initiator.as_ref()),
        &row.audience,
    ))
}

pub(super) fn discussion(row: core::Discussion) -> Discussion {
    Discussion {
        id: discussion_id(&row),
        subject: row.subject,
        correspondent: row
            .audience
            .unwrap_or_else(|| label(row.initiator.as_ref())),
        unread: row
            .unread_count
            .and_then(|value| u32::try_from(value).ok())
            .unwrap_or(u32::from(!row.read)),
        closed: row.closed || !row.can_reply,
        messages: Vec::new(),
    }
}

pub(super) fn messages(owner: &str, rows: Vec<core::Message>) -> Vec<Message> {
    rows.into_iter()
        .map(|row| {
            let body = row.body.plain_text();
            let id = message_id(owner, &row);
            Message {
                author: row
                    .participants
                    .into_iter()
                    .flatten()
                    .next()
                    .or(row.participant_hint)
                    .unwrap_or_default(),
                sent_at: row.sent_at,
                date_label: row.date_label.unwrap_or_default(),
                body,
                outgoing: row.sent_by_me == Some(true),
                attachments: attachments(&format!("message/{owner}/{id}"), &row.attachments),
                id,
            }
        })
        .collect()
}

pub(super) fn news_id(row: &core::NewsItem) -> String {
    record_id((
        row.published_at,
        &row.reference.label,
        label(row.author.as_ref()),
    ))
}

/// The survey of a received item when the interface has a form for it: one
/// question that takes one choice. Several questions, a free-text question or
/// several allowed choices need a form the interface does not have, and such
/// a survey stays plain content. Returns the position of the question among
/// the components of the item, and the survey.
pub(super) fn survey(row: &core::NewsItem) -> Option<(usize, Survey)> {
    if !row.is_survey {
        return None;
    }
    let mut questions = row
        .details
        .as_ref()?
        .components
        .iter()
        .enumerate()
        .filter(|(_, component)| matches!(component.response_mode, Some(1..=3)));
    let (index, question) = questions.next()?;
    if questions.next().is_some()
        || question.response_mode != Some(2)
        || question.choices.is_empty()
    {
        return None;
    }
    // The instance may give a question a short title of its own; its text stands in otherwise.
    let title = question.title.plain_text();
    Some((
        index,
        Survey {
            question: if title.is_empty() {
                question.body.plain_text()
            } else {
                title
            },
            options: question
                .choices
                .iter()
                .map(|choice| choice.label.trim().to_owned())
                .collect(),
            response: chosen(&question.answer, question.choices.len()),
        },
    ))
}

/// The option a single-choice answer names, as a zero-based position among
/// `options`. The instance reports a choice answer as the ranks of the chosen
/// options, starting at one, in a set of numbers that may be typed or plain.
/// Anything else, and an unanswered question, give `None`.
fn chosen(answer: &Value, options: usize) -> Option<usize> {
    if parse::typed(&answer["avecReponse"]).as_bool() != Some(true) {
        return None;
    }
    let value = parse::typed(&answer["valeurReponse"]);
    let rank = match value {
        Value::Array(items) if items.len() == 1 => items[0].as_i64(),
        Value::String(text) => text
            .trim_matches(|character| character == '[' || character == ']')
            .parse()
            .ok(),
        Value::Number(_) => value.as_i64(),
        _ => None,
    }?;
    usize::try_from(rank.checked_sub(1)?)
        .ok()
        .filter(|index| *index < options)
}

/// The answer the interface sends for `option` of the survey of a received
/// item, in the shape the data layer takes: the question by its reference,
/// and the rank of the option as the instance numbers options, from one.
/// `None` for an item without a survey the interface can answer, or for an
/// option the survey does not list.
pub(super) fn answer(row: &core::NewsItem, option: usize) -> Option<QuestionAnswer> {
    let (index, survey) = survey(row)?;
    if option >= survey.options.len() {
        return None;
    }
    Some(QuestionAnswer {
        question: row.details.as_ref()?.components[index].reference.clone(),
        // The interface numbers the options from zero, the instance from one.
        answer: SurveyAnswer::Choice(vec![i64::try_from(option).ok()?.checked_add(1)?]),
    })
}

pub(super) fn news(rows: Vec<core::NewsItem>) -> Vec<Information> {
    rows.into_iter()
        .filter_map(|row| {
            let id = news_id(&row);
            // The question of a survey stands above its options. A question
            // without a title of its own shows its text there, which is then
            // left out of the paragraphs of the article.
            let answered = survey(&row);
            let question = answered.as_ref().map(|(index, _)| *index);
            let components = row
                .details
                .map_or_else(Vec::new, |details| details.components);
            let title = row.reference.label;
            let summary = row.preview.plain_text();
            Some(Information {
                id: id.clone(),
                title,
                author: label(row.author.as_ref()),
                published: row.published_at?.date(),
                category_key: "tab-news".into(),
                read: row.read,
                summary: summary.clone(),
                paragraphs: if components.is_empty() {
                    vec![summary]
                } else {
                    components
                        .iter()
                        .enumerate()
                        .filter(|(index, component)| {
                            Some(*index) != question || !component.title.plain_text().is_empty()
                        })
                        .map(|(_, component)| component.body.plain_text())
                        .collect()
                },
                attachments: components
                    .iter()
                    .flat_map(|row| attachments(&format!("news/{id}"), &row.attachments))
                    .collect(),
                is_survey: row.is_survey,
                survey: answered.map(|(_, survey)| survey),
            })
        })
        .collect()
}

pub(super) fn menus(rows: Vec<core::MenuDay>) -> Vec<Menu> {
    rows.into_iter()
        .filter_map(|row| {
            let meal = row
                .meals
                .iter()
                .find(|meal| meal.reference.kind == Some(0))
                .or_else(|| row.meals.first())?;
            let course = |kinds: &[i64]| {
                labels(
                    meal.courses
                        .iter()
                        .filter(|row| row.kind.is_some_and(|kind| kinds.contains(&kind)))
                        .flat_map(|row| row.foods.iter().map(|food| &food.reference)),
                )
            };
            Some(Menu {
                date: row.date?,
                starter: course(&[0]),
                main: course(&[1]),
                side: course(&[2, 3]),
                dessert: course(&[5, 4]),
                vegetarian: false,
            })
        })
        .collect()
}

/// Teaching staff, then the other people who accept messages from this
/// account. Only a recipient of the current session gets the message action;
/// an unverified list leaves it out.
pub(super) fn staff(
    rows: Vec<core::StaffMember>,
    recipients: &[MessageRecipient],
) -> Vec<TeachingStaff> {
    let accepts = |name: &str| {
        recipients
            .iter()
            .any(|row| row.reference.label.trim() == name)
    };
    let mut staff: Vec<TeachingStaff> = rows
        .into_iter()
        .map(|row| {
            let name = row.teacher.reference.label.trim().to_owned();
            TeachingStaff {
                id: record_id(&name),
                can_message: accepts(&name),
                name: row.teacher.reference.label,
                subjects: row
                    .subjects
                    .iter()
                    .map(|row| subject(Some(&row.subject), "", None))
                    .collect(),
                head_teacher: row.homeroom == Some(true),
            }
        })
        .collect();
    // The other staff of the school is not on the teaching list.
    for recipient in recipients {
        let name = recipient.reference.label.trim();
        if name.is_empty() || staff.iter().any(|row| row.name.trim() == name) {
            continue;
        }
        staff.push(TeachingStaff {
            id: record_id(name),
            name: name.to_owned(),
            subjects: Vec::new(),
            can_message: true,
            head_teacher: false,
        });
    }
    staff
}

pub(super) fn agenda(rows: Vec<core::AgendaItem>) -> Vec<AgendaEvent> {
    rows.into_iter()
        .filter_map(|row| {
            Some(AgendaEvent {
                id: record_id((row.starts_at, &row.reference.label)),
                starts: row.starts_at?,
                ends: row.ends_at,
                title: row.reference.label,
                location: String::new(),
                body: row.comment.plain_text(),
            })
        })
        .collect()
}

pub(super) fn log_id(row: &core::LessonContent) -> String {
    record_id((row.starts_at, &row.reference.label))
}

pub(super) fn message_id(thread: &str, row: &core::Message) -> String {
    record_id((
        thread,
        row.sent_at,
        &row.participants,
        row.body.plain_text(),
    ))
}

pub(super) fn forum_topic_id(row: &core::ForumTopic) -> String {
    record_id(("pedagogical-forum", &row.reference))
}

pub(super) fn forum_post_id(topic: &str, row: &core::ForumPost) -> String {
    record_id((topic, &row.reference))
}

pub(super) fn forum_conversation(conversation: core::ForumConversation) -> Discussion {
    let topic = conversation.topic;
    let id = forum_topic_id(&topic);
    Discussion {
        id: id.clone(),
        subject: topic.title.unwrap_or_default(),
        correspondent: topic.author.unwrap_or_default(),
        unread: topic.unread.unwrap_or_default(),
        closed: matches!(topic.publication_state.as_deref(), Some("EP_Ferme")),
        messages: conversation
            .posts
            .into_iter()
            .map(|post| {
                let post_id = forum_post_id(&id, &post);
                let body = post.body.plain_text();
                let body = match (post.source_author.as_deref(), post.source_body.as_deref()) {
                    (Some(author), Some(source))
                        if !author.trim().is_empty() || !source.trim().is_empty() =>
                    {
                        format!("> {}\n\n{body}", source.trim())
                    }
                    _ => body,
                };
                Message {
                    id: post_id.clone(),
                    author: post.author.unwrap_or_default(),
                    sent_at: post.sent_at,
                    date_label: post.date_label.unwrap_or_default(),
                    body,
                    outgoing: post.authored,
                    attachments: attachments(
                        &format!("pedagogical-forum/{}/{}", id, post_id),
                        &post.attachments,
                    ),
                }
            })
            .collect(),
    }
}

fn lesson_log_entries(rows: Vec<core::LessonContent>) -> Vec<LessonLogEntry> {
    rows.into_iter()
        .filter_map(|row| {
            let id = log_id(&row);
            let date = row.starts_at?.date();
            let owner = format!("log/{date}/{id}");
            Some(LessonLogEntry {
                date,
                subject: label(row.subject.as_ref().map(|row| &row.reference)),
                title: row.reference.label,
                body: row
                    .entries
                    .iter()
                    .map(|row| row.description.plain_text())
                    .collect::<Vec<_>>()
                    .join("\n"),
                attachments: row
                    .entries
                    .iter()
                    .flat_map(|row| attachments(&owner, &row.attachments))
                    .collect(),
                forum: false,
                id,
            })
        })
        .collect()
}

pub(super) fn lesson_log(log: core::LessonLog) -> Vec<LessonLogEntry> {
    lesson_log_entries(log.entries)
}

pub(super) fn contents_resources(log: core::LessonLog) -> Vec<LessonLogEntry> {
    let mut entries = lesson_log_entries(log.entries);
    entries.extend(log.resources.into_iter().filter_map(|resource| {
        let date = resource.date?.date();
        let title = resource.reference.label.trim();
        Some(LessonLogEntry {
            id: record_id(("resource", &resource.reference)),
            date,
            subject: label(resource.subject.as_ref().map(|subject| &subject.reference)),
            title: title.to_owned(),
            body: labels(resource.themes.iter().map(|theme| &theme.reference)),
            forum: resource.forum,
            attachments: Vec::new(),
        })
    }));
    entries
}

/// Projects the PRONOTE document inbox into the app's document list.
///
/// The instance may publish bound attachments with a Casier row. Those keep
/// their source-scoped reference so the live provider can resolve them again
/// before downloading.
pub(super) fn document_id(source: &str, document: &core::InboxDocument) -> String {
    record_id((source, &document.reference))
}

pub(super) fn document_request_id(source: &str, request: &core::DocumentRequest) -> String {
    record_id((source, &request.reference))
}

pub(super) fn document_inbox(inbox: core::DocumentInbox) -> Vec<SchoolDocument> {
    fn map_document(source: &str, document: &core::InboxDocument) -> SchoolDocument {
        let title = document.reference.label.trim();
        let title = if title.is_empty() { "Document" } else { title };
        let mut metadata = Vec::new();
        if let Some(period) = &document.period {
            if !period.label.trim().is_empty() {
                metadata.push(period.label.trim());
            }
        }
        if let Some(class) = &document.class {
            if !class.label.trim().is_empty() {
                metadata.push(class.label.trim());
            }
        }
        let id = document_id(source, document);
        SchoolDocument {
            id: id.clone(),
            published: None,
            title: title.to_owned(),
            body: metadata.join(" · "),
            unread: document.unread == Some(true),
            attachments: attachments(&format!("document/{source}/{id}"), &document.attachments),
            attachment: Attachment {
                name: String::new(),
                url: String::new(),
                reference: None,
            },
        }
    }

    let mut documents = Vec::new();
    documents.extend(
        inbox
            .reports
            .iter()
            .map(|document| map_document("reports", document)),
    );
    documents.extend(
        inbox
            .competencies
            .iter()
            .map(|document| map_document("competencies", document)),
    );
    if let Some(diploma) = inbox.diploma.as_ref() {
        documents.push(map_document("diploma", diploma));
    }
    documents.extend(
        inbox
            .school
            .iter()
            .map(|document| map_document("school", document)),
    );
    documents.extend(
        inbox
            .member
            .iter()
            .map(|document| map_document("member", document)),
    );
    documents.extend(
        inbox
            .inbox
            .iter()
            .map(|document| map_document("inbox", document)),
    );
    documents.extend(
        inbox
            .deposited
            .iter()
            .map(|document| map_document("deposited", document)),
    );
    documents.extend(
        inbox
            .pending_signatures
            .iter()
            .map(|document| map_document("pending-signatures", document)),
    );
    documents.extend(inbox.requested.iter().map(|request| {
        let id = document_request_id("requested", request);
        let title = request.reference.label.trim();
        SchoolDocument {
            id: id.clone(),
            published: None,
            title: if title.is_empty() {
                "Requested document".into()
            } else {
                title.into()
            },
            body: String::new(),
            unread: false,
            attachments: attachments(&format!("document/requested/{id}"), &request.attachments),
            attachment: Attachment {
                name: String::new(),
                url: String::new(),
                reference: None,
            },
        }
    }));
    documents
}

/// Projects the textbook catalogue into the app's document-shaped detail
/// records. Kiosk entries currently publish descriptive metadata, without a
/// session-bound file action.
pub(super) fn digital_textbooks(rows: Vec<core::KioskResource>) -> Vec<SchoolDocument> {
    rows.into_iter()
        .filter_map(|row| {
            let title = row
                .title
                .as_deref()
                .map(str::trim)
                .filter(|title| !title.is_empty())
                .unwrap_or(row.reference.label.trim());
            if title.is_empty() {
                return None;
            }
            let publisher = row.publisher.as_deref().map(str::trim).unwrap_or_default();
            let description = row.description.plain_text();
            let body = [publisher, description.as_str()]
                .into_iter()
                .filter(|value| !value.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            let link = row
                .link
                .as_deref()
                .and_then(super::super::actions::safe_https)
                .map(String::from)
                .unwrap_or_default();
            Some(SchoolDocument {
                id: record_id(("digital-textbook", &row.reference)),
                published: None,
                title: title.to_owned(),
                body,
                unread: false,
                attachments: Vec::new(),
                attachment: Attachment {
                    name: if link.is_empty() {
                        String::new()
                    } else {
                        title.to_owned()
                    },
                    url: link,
                    reference: None,
                },
            })
        })
        .collect()
}

/// Projects pedagogical forum topics into the common searchable record view.
pub(super) fn forum_topics(rows: Vec<core::ForumTopic>) -> Vec<SchoolDocument> {
    rows.into_iter()
        .filter_map(|row| {
            let title = row.title.as_deref().map(str::trim).unwrap_or_default();
            if title.is_empty() {
                return None;
            }
            let mut meta = Vec::new();
            if let Some(author) = row
                .author
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
            {
                meta.push(author.to_owned());
            }
            if let Some(subject) = row.subject.as_ref() {
                if !subject.reference.label.trim().is_empty() {
                    meta.push(subject.reference.label.trim().to_owned());
                }
            }
            let themes = labels(row.themes.iter());
            if !themes.is_empty() {
                meta.push(themes);
            }
            if let Some(state) = row
                .publication_state
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                meta.push(state.to_owned());
            }
            if let Some(members) = row.members {
                meta.push(members.to_string());
            }
            Some(SchoolDocument {
                id: record_id(("pedagogical-forum", &row.reference)),
                published: row.sorted_at.map(|date| date.date()),
                title: title.to_owned(),
                body: meta.join(" · "),
                unread: row.unread.unwrap_or_default() > 0,
                attachments: Vec::new(),
                attachment: Attachment {
                    name: String::new(),
                    url: String::new(),
                    reference: None,
                },
            })
        })
        .collect()
}
