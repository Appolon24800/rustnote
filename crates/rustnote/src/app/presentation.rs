//! Projects provider records into Slint models, keeping formatting in Rust.

use chrono::{Datelike, Days, NaiveDate, Timelike};
use slint::{Color, ComponentHandle, ModelRc, SharedString, VecModel};

use crate::ui::{
    icon, App, Choice, Day, Detail, Entry, HomeData, PageData, Point, Session, Slot, WeekData,
};

use super::{mock, model::*, strings::*, theme, State};

pub const DESTINATIONS: [(&str, &str); 13] = [
    ("home", "home"),
    ("timetable", "calendar"),
    ("homework", "checklist"),
    ("grades", "grades"),
    ("skills", "skills"),
    ("reports", "report"),
    ("attendance", "attendance"),
    ("messages", "message"),
    ("news", "news"),
    ("menus", "food"),
    ("teachers", "people"),
    ("identity", "person"),
    ("settings", "settings"),
];

pub fn list<T: Clone + 'static>(items: impl IntoIterator<Item = T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items.into_iter().collect::<Vec<_>>()))
}

pub fn title(destination: &str) -> SharedString {
    t(&format!("tab-{destination}"))
}

pub fn tint() -> Color {
    theme::subject_tint(theme::SEEDS[0])
}

fn glyph(name: &str) -> Entry {
    Entry {
        icon: icon(name),
        tint: tint(),
        ..Default::default()
    }
}

pub fn entry(
    id: &str,
    icon: &str,
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
) -> Entry {
    Entry {
        id: id.into(),
        title: title.into(),
        subtitle: subtitle.into(),
        ..glyph(icon)
    }
}

pub fn detail(kind: &str, icon_name: &str, title: impl Into<SharedString>) -> Detail {
    Detail {
        kind: kind.into(),
        title: title.into(),
        symbol: icon(icon_name),
        tint: tint(),
        ..Default::default()
    }
}

fn unread(data: &SchoolData, destination: &str) -> u32 {
    match destination {
        "messages" => data.discussions.iter().map(|thread| thread.unread).sum(),
        "news" => data.information.iter().filter(|item| !item.read).count() as u32,
        _ => 0,
    }
}

pub fn nav(ui: &App, state: &State) {
    let session = ui.global::<Session>();
    let selected = state.destination.as_str();
    session.set_destination(selected.into());
    session.set_title(title(selected));
    session.set_active_tab(
        DESTINATIONS
            .iter()
            .take(4)
            .position(|(id, _)| *id == selected)
            .map_or(-1, |i| i as i32),
    );
    let choices = DESTINATIONS.iter().map(|(id, glyph)| {
        let badge = state.data.as_ref().map_or(0, |data| unread(data, id));
        Choice {
            key: (*id).into(),
            label: title(id),
            icon: icon(glyph),
            badge: if badge > 0 {
                badge.to_string().into()
            } else {
                SharedString::default()
            },
        }
    });
    session.set_tabs(list(choices.clone().take(4)));
    session.set_destinations(list(choices.skip(4)));
    if let Some((account, student)) = state.identity() {
        session.set_establishment(account.establishment.as_str().into());
        session.set_name(student.name.as_str().into());
        session.set_class_name(student.class_name.as_str().into());
        session.set_initials(
            student
                .name
                .split_whitespace()
                .filter_map(|name| name.chars().next())
                .take(2)
                .collect::<String>()
                .into(),
        );
    }
}

pub fn home(ui: &App, state: &State, data: &SchoolData) {
    let home = ui.global::<HomeData>();
    let name = state
        .identity()
        .and_then(|(_, student)| student.name.split_whitespace().next())
        .unwrap_or_default();
    home.set_greeting(args("greeting", &[("name", name)]));
    home.set_date(full_date(mock::today()).to_uppercase().into());
    home.set_lessons(list(
        data.timetable
            .iter()
            .filter(|lesson| lesson.starts.date() == mock::today())
            .map(|lesson| lesson_row(lesson, true)),
    ));
    home.set_homework(list(
        data.homework
            .iter()
            .filter(|item| !item.done && item.due >= mock::today())
            .take(3)
            .map(homework_row),
    ));
    let mut latest: Vec<_> = data
        .grades
        .iter()
        .filter(|grades| grades.period_id == "p1")
        .flat_map(|grades| {
            grades
                .subjects
                .iter()
                .map(move |subject| (subject, &grades.period_id))
        })
        .flat_map(|(subject, period)| {
            subject
                .grades
                .iter()
                .map(move |grade| (subject, period, grade))
        })
        .collect();
    latest.sort_by_key(|(_, _, grade)| std::cmp::Reverse(grade.date));
    home.set_grades(list(latest.into_iter().take(3).map(
        |(subject, period, grade)| Entry {
            value: mark(grade.score, grade.out_of),
            ..entry(
                &format!("{period}/{}", subject.subject.id),
                "grades",
                &grade.title,
                &subject.subject.name,
            )
        },
    )));
    home.set_updates(list([
        entry(
            "messages",
            "message",
            title("messages"),
            count("unread-messages", unread(data, "messages")),
        ),
        entry(
            "news",
            "news",
            title("news"),
            count("unread-news", unread(data, "news")),
        ),
        entry(
            "attendance",
            "attendance",
            title("attendance"),
            attendance_summary(&data.attendance),
        ),
    ]));
}

pub fn week(ui: &App, state: &State, data: &SchoolData) {
    let week = ui.global::<WeekData>();
    let monday = mock::today() - Days::new(3);
    let offset = i64::from(state.week) * 7;
    let first = if offset < 0 {
        monday - Days::new(offset.unsigned_abs())
    } else {
        monday + Days::new(offset.unsigned_abs())
    };
    let last = first + Days::new(4);
    let selected = first + Days::new(state.day as u64);
    week.set_title(args(
        "week-range",
        &[("first", &date(first)), ("last", &date(last))],
    ));
    week.set_days(list((0..5).map(|i| day(first + Days::new(i)))));
    week.set_hours(list(
        ["08:15", "10:15", "11:15", "13:30", "15:30"].map(SharedString::from),
    ));
    week.set_selected_day(state.day as i32);
    week.set_list_mode(state.day_list);
    week.set_selected_date(full_date(selected));
    week.set_lessons(list(
        data.timetable
            .iter()
            .filter(|item| item.starts.date() == selected)
            .map(|item| lesson_row(item, false)),
    ));
    week.set_slots(list(
        data.timetable
            .iter()
            .filter(|item| (first..=last).contains(&item.starts.date()))
            .map(|item| Slot {
                id: item.id.as_str().into(),
                title: item.subject.short_name.as_str().into(),
                room: item.room.as_str().into(),
                column: item.starts.weekday().num_days_from_monday() as i32,
                start: match item.starts.hour() {
                    8 => 0.0,
                    10 => 1.0,
                    11 => 2.0,
                    13 => 3.0,
                    _ => 4.0,
                },
                duration: 0.89,
                tint: theme::subject_tint(item.subject.color),
                state: lesson_state(item.status),
            }),
    ));
    week.set_now_at(if state.week == 0 { 1.2 } else { -1.0 });
}

fn day(date: NaiveDate) -> Day {
    Day {
        label: weekday(date, true),
        number: date.day().to_string().into(),
        today: date == mock::today(),
    }
}

fn lesson_state(status: LessonStatus) -> i32 {
    match status {
        LessonStatus::Scheduled => 0,
        LessonStatus::Modified => 1,
        LessonStatus::Cancelled => 2,
    }
}

fn lesson_key(status: LessonStatus) -> &'static str {
    match status {
        LessonStatus::Scheduled => "scheduled",
        LessonStatus::Modified => "modified",
        LessonStatus::Cancelled => "cancelled",
    }
}

fn times(item: &Lesson) -> String {
    format!(
        "{} · {}",
        item.starts.format("%H:%M"),
        item.ends.format("%H:%M")
    )
}

fn lesson_row(item: &Lesson, timeline: bool) -> Entry {
    let current = item.starts <= mock::now()
        && mock::now() < item.ends
        && item.status != LessonStatus::Cancelled;
    let tag = if current {
        t("in-progress")
    } else if item.status == LessonStatus::Scheduled {
        SharedString::default()
    } else {
        t(lesson_key(item.status))
    };
    Entry {
        value: if timeline {
            item.starts.format("%H:%M").to_string().into()
        } else {
            SharedString::default()
        },
        tag,
        state: if current {
            3
        } else {
            lesson_state(item.status)
        },
        tint: theme::subject_tint(item.subject.color),
        ..entry(
            &item.id,
            "calendar",
            &item.subject.name,
            if timeline {
                format!("{} · {}", item.room, item.teacher)
            } else {
                format!("{} · {} · {}", times(item), item.room, item.teacher)
            },
        )
    }
}

fn files(attachments: &[Attachment]) -> ModelRc<Entry> {
    list(
        attachments
            .iter()
            .map(|item| entry(&item.url, "file", &item.name, "")),
    )
}

pub fn lesson_detail(lesson: &Lesson) -> Detail {
    Detail {
        subtitle: t(lesson_key(lesson.status)),
        summary: format!("{} · {}", full_date(lesson.starts.date()), times(lesson)).into(),
        body: lesson.content.as_str().into(),
        tint: theme::subject_tint(lesson.subject.color),
        rows: list([
            entry("", "pin", &lesson.room, t("room")),
            entry("", "people", &lesson.teacher, &lesson.group),
        ]),
        attachments: files(&lesson.attachments),
        ..detail("lesson", "calendar", &lesson.subject.name)
    }
}

fn due(item: &Homework) -> SharedString {
    if item.due < mock::today() {
        t("overdue")
    } else if item.due == mock::today() {
        t("today")
    } else if item.due == mock::today() + Days::new(1) {
        t("tomorrow")
    } else {
        full_date(item.due)
    }
}

fn homework_row(item: &Homework) -> Entry {
    Entry {
        checked: item.done,
        tag: if item.done {
            t("done")
        } else {
            SharedString::default()
        },
        tint: theme::subject_tint(item.subject.color),
        state: i32::from(!item.done && item.due < mock::today()) * 2,
        ..entry(&item.id, "checklist", &item.title, &item.subject.name)
    }
}

pub fn homework_detail(item: &Homework) -> Detail {
    Detail {
        subtitle: item.subject.name.as_str().into(),
        summary: full_date(item.due),
        body: item.description.as_str().into(),
        checked: item.done,
        action: t(if item.done {
            "mark-undone"
        } else {
            "mark-done"
        }),
        tint: theme::subject_tint(item.subject.color),
        attachments: files(&item.attachments),
        ..detail("homework", "checklist", &item.title)
    }
}

fn mark(score: f32, out_of: f32) -> SharedString {
    format!("{} / {}", number(score, 1), number(out_of, 0)).into()
}

fn class_mark(value: f32) -> SharedString {
    args("class-average", &[("value", &number(value, 1))])
}

fn stats(average: &Average, coefficient: f32) -> SharedString {
    args(
        "mark-stats",
        &[
            ("min", &number(average.min, 1)),
            ("max", &number(average.max, 1)),
            ("coef", &number(coefficient, 0)),
        ],
    )
}

fn delta(value: f32) -> SharedString {
    args(
        "change",
        &[(
            "value",
            &format!("{}{}", if value > 0.0 { "+" } else { "" }, number(value, 1)),
        )],
    )
}

pub fn grade_detail(item: &SubjectGrades) -> Detail {
    let count = item.grades.len().max(2) - 1;
    let points = item
        .grades
        .iter()
        .rev()
        .enumerate()
        .map(|(i, grade)| Point {
            x: 8.0 + 84.0 * i as f32 / count as f32,
            y: 96.0 - 84.0 * (grade.score / grade.out_of).clamp(0.0, 1.0),
            label: number(grade.score, 1),
        });
    Detail {
        subtitle: t("tab-grades"),
        summary: format!(
            "{} · {}",
            mark(item.average.student, 20.0),
            class_mark(item.average.class)
        )
        .into(),
        points: list(points),
        rows: list(item.grades.iter().map(|grade| Entry {
            meta: grade.comment.as_str().into(),
            value: mark(grade.score, grade.out_of),
            ..entry(
                "",
                "grades",
                &grade.title,
                format!("{} · {}", date(grade.date), class_mark(grade.class_average)),
            )
        })),
        ..detail("grade", "grades", &item.subject.name)
    }
}

const LEVELS: [&str; 4] = ["level-one", "level-two", "level-three", "level-four"];

pub fn skill_detail(data: &SchoolData, period: &str, id: &str) -> Option<Detail> {
    let items: Vec<_> = data
        .evaluations
        .iter()
        .filter(|e| e.period_id == period && e.subject.id == id)
        .collect();
    let first = items.first()?;
    Some(Detail {
        subtitle: t("tab-skills"),
        summary: first.teacher.as_str().into(),
        rows: list(items.iter().map(|item| Entry {
            tag: t(LEVELS[item.level.index()]),
            meta: item.description.as_str().into(),
            ..entry("", "skills", &item.title, date(item.date))
        })),
        ..detail("skill", "skills", &first.subject.name)
    })
}

fn attendance_summary(data: &Attendance) -> SharedString {
    args(
        "attendance-count",
        &[
            ("absences", &data.absences.len().to_string()),
            ("delays", &data.delays.len().to_string()),
            ("punishments", &data.punishments.len().to_string()),
        ],
    )
}

fn justified(value: bool) -> SharedString {
    t(if value { "justified" } else { "unjustified" })
}

fn attendance_entries(data: &Attendance, filter: usize) -> Vec<(NaiveDate, Entry, Detail)> {
    let mut entries = Vec::new();
    if filter == 0 || filter == 1 {
        entries.extend(data.absences.iter().map(|item| {
            let date = item.starts.date();
            let label = t("absence");
            let hours = format!(
                "{} · {}",
                item.starts.format("%H:%M"),
                item.ends.format("%H:%M")
            );
            (
                date,
                Entry {
                    tag: justified(item.justified),
                    state: if item.justified { 0 } else { 2 },
                    ..entry(&item.id, "attendance", label.clone(), &item.reason)
                },
                Detail {
                    subtitle: justified(item.justified),
                    summary: full_date(date),
                    body: format!("{hours}\n{}", item.reason).into(),
                    ..detail("attendance", "attendance", label)
                },
            )
        }));
    }
    if filter == 0 || filter == 2 {
        entries.extend(data.delays.iter().map(|item| {
            let date = item.at.date();
            let label = t("delay");
            (
                date,
                Entry {
                    tag: justified(item.justified),
                    state: if item.justified { 0 } else { 2 },
                    ..entry(&item.id, "attendance", label.clone(), &item.reason)
                },
                Detail {
                    subtitle: justified(item.justified),
                    summary: full_date(date),
                    body: format!("{}\n{}", count("minutes", item.minutes), item.reason).into(),
                    ..detail("attendance", "attendance", label)
                },
            )
        }));
    }
    if filter == 0 || filter == 3 {
        entries.extend(data.punishments.iter().map(|item| {
            let date = item.at.date();
            (
                date,
                entry(&item.id, "alert", &item.name, &item.reason),
                Detail {
                    subtitle: t("punishment"),
                    summary: full_date(date),
                    body: item.assignment.as_str().into(),
                    rows: list([entry(
                        "",
                        "people",
                        &item.given_by,
                        count("minutes", item.duration_minutes),
                    )]),
                    ..detail("attendance", "alert", &item.name)
                },
            )
        }));
    }
    entries.sort_by_key(|(date, _, _)| std::cmp::Reverse(*date));
    entries
}

pub fn attendance_detail(data: &Attendance, id: &str) -> Option<Detail> {
    attendance_entries(data, 0)
        .into_iter()
        .find(|(_, item, _)| item.id == id)
        .map(|(_, _, detail)| detail)
}

pub fn discussion_detail(item: &Discussion) -> Detail {
    let rows = item.messages.iter().flat_map(|message| {
        let sent = format!(
            "{} · {}",
            date(message.sent_at.date()),
            message.sent_at.format("%H:%M")
        );
        std::iter::once(Entry {
            title: message.author.as_str().into(),
            subtitle: message.body.as_str().into(),
            meta: sent.into(),
            state: if message.outgoing { 3 } else { 1 },
            ..Default::default()
        })
        .chain(
            message
                .attachments
                .iter()
                .map(|item| entry(&item.url, "file", &item.name, "")),
        )
    });
    Detail {
        subtitle: t("tab-messages"),
        summary: item.correspondent.as_str().into(),
        rows: list(rows),
        action: if item.closed {
            SharedString::default()
        } else {
            t("reply")
        },
        ..detail("thread", "message", &item.subject)
    }
}

pub fn article(item: &Information) -> Detail {
    let mut rows = Vec::new();
    if let Some(survey) = &item.survey {
        rows.push(Entry {
            group: t("survey"),
            title: survey.question.as_str().into(),
            subtitle: t("survey-hint"),
            ..glyph("poll")
        });
        rows.extend(survey.options.iter().enumerate().map(|(i, option)| Entry {
            tag: if survey.response == Some(i) {
                t("selected")
            } else {
                SharedString::default()
            },
            ..entry(&format!("vote-{i}"), "poll", option, "")
        }));
    }
    Detail {
        subtitle: t(&item.category_key),
        summary: format!("{} · {}", item.author, date(item.published)).into(),
        lead: item.summary.as_str().into(),
        body: item.paragraphs.join("\n\n").into(),
        attachments: files(&item.attachments),
        rows: list(rows),
        ..detail("article", "news", &item.title)
    }
}

pub fn report_detail(item: &Report) -> Detail {
    Detail {
        subtitle: t("tab-reports"),
        summary: item.published.map_or_else(
            || t("unpublished"),
            |day| args("published-on", &[("date", &date(day))]),
        ),
        body: item.comment.as_str().into(),
        rows: list(item.subjects.iter().map(|subject| Entry {
            group: subject.subject.name.as_str().into(),
            meta: subject.comment.as_str().into(),
            value: mark(subject.average.student, 20.0),
            ..entry(
                "",
                "report",
                &subject.teacher,
                format!(
                    "{} · {}",
                    class_mark(subject.average.class),
                    count("absent-hours", subject.absent_hours)
                ),
            )
        })),
        action: item
            .document
            .as_ref()
            .map_or_else(SharedString::default, |_| t("download-report")),
        ..detail(
            "report",
            "report",
            t(&format!(
                "term-{}",
                match item.period_id.as_str() {
                    "p0" => "one",
                    "p1" => "two",
                    _ => "three",
                }
            )),
        )
    }
}

fn group_dates(items: impl IntoIterator<Item = (NaiveDate, SharedString, Entry)>) -> Vec<Entry> {
    let mut previous = None;
    items
        .into_iter()
        .map(|(date, label, mut entry)| {
            if previous != Some(date) {
                entry.group = label;
                previous = Some(date);
            }
            entry
        })
        .collect()
}

fn group(item: Entry, group: &str) -> Entry {
    Entry {
        group: t(group),
        ..item
    }
}

pub fn page(ui: &App, state: &State, data: &SchoolData) {
    let scene = ui.global::<PageData>();
    let dest = state.destination.as_str();
    scene.set_eyebrow(
        t(match dest {
            "homework" | "grades" | "skills" | "reports" => "learning",
            "messages" | "news" => "communication",
            "attendance" | "menus" | "teachers" => "school-life",
            _ => "my-account",
        })
        .to_uppercase()
        .into(),
    );
    scene.set_description(t(&format!("intro-{dest}")));
    scene.set_filter(state.filter as i32);
    scene.set_period(state.selected_period() as i32);
    scene.set_day(state.menu_day as i32);
    scene.set_summary(SharedString::default());
    scene.set_summary_meta(SharedString::default());
    scene.set_summary_tag(SharedString::default());
    scene.set_summary_value(SharedString::default());
    scene.set_days(ModelRc::default());
    scene.set_levels(ModelRc::default());
    scene.set_periods(if matches!(dest, "grades" | "skills" | "reports") {
        list(data.periods.iter().map(|period| Choice {
            key: period.id.as_str().into(),
            label: t(&period.name_key),
            ..Default::default()
        }))
    } else {
        ModelRc::default()
    });
    let filters: &[&str] = match dest {
        "homework" => &["all", "to-do", "done"],
        "attendance" => &["all", "tab-attendance", "delays", "punishments"],
        "messages" => &["all", "unread", "read"],
        "news" => &[
            "all",
            "category-school",
            "category-administration",
            "category-culture",
        ],
        _ => &[],
    };
    scene.set_filters(list(filters.iter().map(|key| Choice {
        label: t(key),
        ..Default::default()
    })));
    let period = data
        .periods
        .get(state.selected_period())
        .map_or("", |period| &period.id);
    let rows = match dest {
        "homework" => {
            let due_count = data.homework.iter().filter(|item| !item.done).count();
            scene.set_summary(count("homework-count", due_count));
            scene.set_summary_meta(count("completed-count", data.homework.len() - due_count));
            group_dates(
                data.homework
                    .iter()
                    .filter(|item| match state.filter {
                        1 => !item.done,
                        2 => item.done,
                        _ => true,
                    })
                    .map(|item| (item.due, due(item), homework_row(item))),
            )
        }
        "grades" => data
            .grades
            .iter()
            .find(|item| item.period_id == period)
            .map_or_else(Vec::new, |grades| {
                scene.set_summary(t("overall-average"));
                scene.set_summary_value(mark(grades.average.student, 20.0));
                scene.set_summary_meta(class_mark(grades.average.class));
                scene.set_summary_tag(delta(grades.average.change));
                grades
                    .subjects
                    .iter()
                    .map(|item| Entry {
                        value: number(item.average.student, 1),
                        tag: delta(item.average.change),
                        meta: stats(&item.average, item.coefficient),
                        tint: theme::subject_tint(item.subject.color),
                        ..entry(
                            &format!("{period}/{}", item.subject.id),
                            "grades",
                            &item.subject.name,
                            class_mark(item.average.class),
                        )
                    })
                    .collect()
            }),
        "skills" => {
            let mut distribution = [0; 4];
            let mut groups: Vec<(&Subject, [i32; 4])> = Vec::new();
            for evaluation in data
                .evaluations
                .iter()
                .filter(|item| item.period_id == period)
            {
                let level = evaluation.level.index();
                distribution[level] += 1;
                if let Some((_, counts)) = groups
                    .iter_mut()
                    .find(|(subject, _)| subject.id == evaluation.subject.id)
                {
                    counts[level] += 1;
                } else {
                    let mut counts = [0; 4];
                    counts[level] = 1;
                    groups.push((&evaluation.subject, counts));
                }
            }
            scene.set_summary(t("level-distribution"));
            scene.set_levels(list(distribution));
            scene.set_summary_meta(
                distribution
                    .into_iter()
                    .zip(LEVELS)
                    .map(|(value, key)| format!("{value} {}", t(key)))
                    .collect::<Vec<_>>()
                    .join("  ·  ")
                    .into(),
            );
            groups
                .into_iter()
                .map(|(subject, counts)| Entry {
                    value: counts.iter().sum::<i32>().to_string().into(),
                    tag: t("evaluations"),
                    levels: list(counts),
                    meta: counts
                        .into_iter()
                        .zip(LEVELS)
                        .filter(|(count, _)| *count > 0)
                        .map(|(count, key)| format!("{count} {}", t(key)))
                        .collect::<Vec<_>>()
                        .join(" · ")
                        .into(),
                    ..entry(&subject.id, "skills", &subject.name, "")
                })
                .collect()
        }
        "reports" => data
            .reports
            .iter()
            .find(|item| item.period_id == period)
            .map_or_else(Vec::new, |item| {
                scene.set_summary(t(if item.published.is_some() {
                    "published"
                } else {
                    "unpublished"
                }));
                if let Some(day) = item.published {
                    scene.set_summary_meta(args("published-on", &[("date", &date(day))]));
                    let mut rows = vec![entry(
                        "report",
                        "download",
                        t("view-report"),
                        t("download-hint"),
                    )];
                    rows.extend(item.subjects.iter().map(|subject| Entry {
                        value: number(subject.average.student, 1),
                        meta: subject.comment.as_str().into(),
                        ..entry(
                            "report",
                            "report",
                            &subject.subject.name,
                            format!(
                                "{} · {}",
                                class_mark(subject.average.class),
                                count("absent-hours", subject.absent_hours)
                            ),
                        )
                    }));
                    rows
                } else {
                    scene.set_summary_meta(t("unpublished-description"));
                    vec![]
                }
            }),
        "attendance" => {
            scene.set_summary(t("attendance-summary"));
            scene.set_summary_meta(attendance_summary(&data.attendance));
            group_dates(
                attendance_entries(&data.attendance, state.filter)
                    .into_iter()
                    .map(|(day, item, _)| (day, full_date(day), item)),
            )
        }
        "messages" => data
            .discussions
            .iter()
            .filter(|thread| {
                (state.filter == 0 || (thread.unread > 0) == (state.filter == 1))
                    && format!("{} {}", thread.subject, thread.correspondent)
                        .to_lowercase()
                        .contains(&state.query.to_lowercase())
            })
            .map(|thread| {
                let recent = thread.messages.last();
                Entry {
                    meta: recent
                        .map_or_else(SharedString::default, |item| item.body.as_str().into()),
                    tag: if thread.unread > 0 {
                        thread.unread.to_string().into()
                    } else {
                        SharedString::default()
                    },
                    state: if thread.unread > 0 { 3 } else { 0 },
                    ..entry(
                        &thread.id,
                        "message",
                        &thread.subject,
                        if let Some(message) = recent {
                            format!(
                                "{} · {}",
                                thread.correspondent,
                                date(message.sent_at.date())
                            )
                        } else {
                            thread.correspondent.clone()
                        },
                    )
                }
            })
            .collect(),
        "news" => data
            .information
            .iter()
            .filter(|item| {
                state.filter == 0
                    || item.category_key
                        == [
                            "",
                            "category-school",
                            "category-administration",
                            "category-culture",
                        ][state.filter]
            })
            .map(|item| Entry {
                meta: item.summary.as_str().into(),
                tag: if item.survey.is_some() {
                    t("survey")
                } else if !item.read {
                    t("unread")
                } else {
                    SharedString::default()
                },
                state: if item.read { 0 } else { 3 },
                ..entry(
                    &item.id,
                    if item.survey.is_some() {
                        "poll"
                    } else {
                        "news"
                    },
                    &item.title,
                    format!("{} · {}", t(&item.category_key), date(item.published)),
                )
            })
            .collect(),
        "menus" => {
            scene.set_days(list(data.menus.iter().map(|item| day(item.date))));
            data.menus
                .get(state.menu_day)
                .map_or_else(Vec::new, |item| {
                    scene.set_summary(t("lunch"));
                    scene.set_summary_meta(full_date(item.date));
                    if item.vegetarian {
                        scene.set_summary_tag(t("vegetarian"));
                    }
                    [
                        ("starter", &item.starter),
                        ("main-course", &item.main),
                        ("side-dish", &item.side),
                        ("dessert", &item.dessert),
                    ]
                    .into_iter()
                    .map(|(key, name)| {
                        group(
                            entry(
                                "",
                                if item.vegetarian && key == "main-course" {
                                    "leaf"
                                } else {
                                    "food"
                                },
                                name,
                                "",
                            ),
                            key,
                        )
                    })
                    .collect()
                })
        }
        "teachers" => data
            .teachers
            .iter()
            .flat_map(|teacher| {
                teacher.subjects.iter().map(|subject| Entry {
                    group: subject.name.as_str().into(),
                    tag: if teacher.can_message {
                        t("write-message")
                    } else {
                        SharedString::default()
                    },
                    ..entry(
                        &teacher.id,
                        "person",
                        &teacher.name,
                        if teacher.head_teacher {
                            t("head-teacher")
                        } else {
                            SharedString::default()
                        },
                    )
                })
            })
            .collect(),
        "identity" => state
            .identity()
            .map_or_else(Vec::new, |(account, student)| {
                scene.set_summary(student.name.as_str().into());
                scene.set_summary_meta(
                    format!("{} · {}", account.establishment, student.class_name).into(),
                );
                vec![
                    group(
                        entry(
                            "",
                            "person",
                            t("birthday"),
                            format!("{} {}", date(student.birthday), student.birthday.year()),
                        ),
                        "identity-card",
                    ),
                    entry("", "message", t("email"), &student.email),
                    entry(
                        "",
                        "pin",
                        t("postal-address"),
                        student.address.replace('\n', " · "),
                    ),
                    group(
                        Entry {
                            tag: t("copy"),
                            ..entry("copy", "calendar", t("ical"), &student.ical_url)
                        },
                        "calendar",
                    ),
                ]
            }),
        "settings" => settings(state),
        _ => vec![],
    };
    scene.set_rows(list(rows));
}

fn settings(state: &State) -> Vec<Entry> {
    let switches = |key| t(if key { "enabled" } else { "disabled" });
    vec![
        group(
            entry("accounts", "people", t("accounts"), t("account-management")),
            "my-account",
        ),
        group(
            entry(
                "theme",
                "sun",
                t("theme"),
                t(["system", "light", "dark"][state.appearance.mode]),
            ),
            "appearance",
        ),
        entry(
            "seed",
            "sun",
            t("colour"),
            t(state.appearance.seed.map_or("wallpaper", |index| {
                ["seed-blue", "seed-green", "seed-purple", "seed-terracotta"][index]
            })),
        ),
        Entry {
            toggle: true,
            checked: state.appearance.reduced,
            ..entry(
                "motion",
                "settings",
                t("reduce-motion"),
                switches(state.appearance.reduced),
            )
        },
        group(
            entry(
                "language",
                "language",
                t("language"),
                pronote_i18n::locale().name,
            ),
            "preferences",
        ),
        entry(
            "notifications",
            "bell",
            t("notifications"),
            t("notifications-hint"),
        ),
        entry(
            "interval",
            "refresh",
            t("sync-interval"),
            count("minutes", state.sync_interval),
        ),
        group(
            Entry {
                toggle: true,
                checked: state.biometric,
                ..entry(
                    "biometric",
                    "lock",
                    t("biometric"),
                    switches(state.biometric),
                )
            },
            "privacy",
        ),
        group(
            entry(
                "cache",
                "bin",
                t("clear-cache"),
                args("cache-size", &[("value", &number(state.cache_size(), 0))]),
            ),
            "data",
        ),
        group(
            entry(
                "about",
                "info",
                t("about"),
                args("version", &[("value", &state.services.app_version())]),
            ),
            "about",
        ),
    ]
}

pub fn accounts(state: &State, manage: bool) -> Detail {
    let mut rows = Vec::new();
    if let Some(data) = &state.data {
        rows.extend(data.accounts.iter().map(|account| Entry {
            tag: if account.id == state.account {
                t("selected")
            } else {
                SharedString::default()
            },
            ..entry(
                &format!("account/{}", account.id),
                if account.parent { "people" } else { "person" },
                account.login.as_deref().map_or_else(
                    || account.name.clone(),
                    |login| format!("{} · {login}", account.name),
                ),
                format!(
                    "{} · {}",
                    account.establishment,
                    t(if account.parent { "parent" } else { "student" })
                ),
            )
        }));
    }
    if let Some((account, active_child)) = state.identity() {
        if account.parent {
            rows.extend(account.children.iter().enumerate().map(|(i, child)| Entry {
                group: if i == 0 {
                    t("children")
                } else {
                    SharedString::default()
                },
                tag: if child.id == active_child.id {
                    t("selected")
                } else {
                    SharedString::default()
                },
                ..entry(
                    &format!("child/{}", child.id),
                    "school",
                    &child.name,
                    &child.class_name,
                )
            }));
        }
        if manage {
            rows.push(group(
                entry(
                    "default-account",
                    "check",
                    t("default-account"),
                    if state.default_account == account.id {
                        t("selected")
                    } else {
                        t("current-account")
                    },
                ),
                "account-management",
            ));
            rows.push(entry(
                "remove-account",
                "bin",
                t("remove-account"),
                &account.name,
            ));
        }
    }
    Detail {
        rows: list(rows),
        action: t("add-account"),
        ..detail(
            "account",
            "people",
            t(if manage { "accounts" } else { "switch-account" }),
        )
    }
}

pub fn settings_detail(state: &State, key: &str) -> Option<Detail> {
    let options: &[&str] = match key {
        "theme" => &["system", "light", "dark"],
        "seed" => &[
            "wallpaper",
            "seed-blue",
            "seed-green",
            "seed-purple",
            "seed-terracotta",
        ],
        "interval" => &["15", "30", "60"],
        "notifications" => &[
            "tab-homework",
            "tab-grades",
            "tab-messages",
            "tab-news",
            "tab-attendance",
        ],
        "language" => &["fr", "it", "en", "es"],
        "about" => {
            return Some(Detail {
                subtitle: args("version", &[("value", &state.services.app_version())]),
                body: t("unofficial"),
                rows: list([
                    entry(
                        "https://www.gnu.org/licenses/gpl-3.0.html",
                        "file",
                        t("licences"),
                        "GPL-3.0-or-later",
                    ),
                    entry(
                        "https://github.com/google/fonts/blob/main/ofl/roboto/OFL.txt",
                        "file",
                        "Roboto",
                        "SIL Open Font License",
                    ),
                ]),
                ..detail("about", "info", t("app-name"))
            });
        }
        _ => return None,
    };
    let label = match key {
        "seed" => "colour",
        "interval" => "sync-interval",
        _ => key,
    };
    Some(Detail {
        rows: list(options.iter().enumerate().map(|(i, option)| {
            let active = match key {
                "theme" => state.appearance.mode == i,
                "seed" => state.appearance.seed.map_or(0, |i| i + 1) == i,
                "interval" => state.sync_interval.to_string() == *option,
                "notifications" => state.notifications[i],
                "language" => pronote_i18n::locale().id == *option,
                _ => false,
            };
            let text = match key {
                "interval" => count("minutes", option),
                "language" => pronote_i18n::LOCALES[i].name.into(),
                _ => t(option),
            };
            Entry {
                toggle: key == "notifications",
                checked: active,
                tag: if active && key != "notifications" {
                    t("selected")
                } else {
                    SharedString::default()
                },
                ..entry(&format!("{key}/{option}"), "settings", text, "")
            }
        })),
        ..detail("picker", "settings", t(label))
    })
}

pub fn document(data: &SchoolData, url: &str) -> Option<Detail> {
    let course_documents = data.timetable.iter().flat_map(|item| {
        item.attachments
            .iter()
            .map(move |file| (file, item.content.as_str()))
    });
    let homework_documents = data.homework.iter().flat_map(|item| {
        item.attachments
            .iter()
            .map(move |file| (file, item.description.as_str()))
    });
    let news_documents = data.information.iter().flat_map(|item| {
        item.attachments
            .iter()
            .map(move |file| (file, item.summary.as_str()))
    });
    let thread_documents = data.discussions.iter().flat_map(|item| {
        item.messages.iter().flat_map(|message| {
            message
                .attachments
                .iter()
                .map(move |file| (file, message.body.as_str()))
        })
    });
    let (file, body) = course_documents
        .chain(homework_documents)
        .chain(news_documents)
        .chain(thread_documents)
        .find(|(file, _)| file.url == url)?;
    Some(Detail {
        subtitle: t("mock-document"),
        body: body.into(),
        ..detail("document", "file", &file.name)
    })
}
