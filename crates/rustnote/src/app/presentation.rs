//! Projects provider records into Slint models, keeping formatting in Rust.

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime};
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::ui::{
    icon, App, Choice, Day, Detail, DetailKind, Entry, HomeData, LessonDisplayStatus, PageData,
    Point, Session, Slot, Tick, WeekData,
};

use super::{
    model::*, provider::*, strings::*, theme, timetable, Mode, State, NOTIFICATION_CATEGORIES,
};

pub const DESTINATIONS: [(&str, &str); 34] = [
    ("home", "home"),
    ("timetable", "calendar"),
    ("homework", "checklist"),
    ("grades", "grades"),
    ("messages", "message"),
    ("news", "news"),
    ("attendance", "attendance"),
    ("menus", "food"),
    ("agenda", "calendar"),
    ("teachers", "people"),
    ("skills", "skills"),
    ("reports", "report"),
    ("lesson-log", "checklist"),
    ("documents", "file"),
    ("identity", "person"),
    ("settings", "settings"),
    ("contents-resources", "file"),
    ("assignment", "checklist"),
    ("pedagogical-forums", "message"),
    ("digital-textbooks", "file"),
    ("notebook", "attendance"),
    ("my-grades", "grades"),
    ("gradebook", "grades"),
    ("report-card", "report"),
    ("class-report-card", "report"),
    ("old-report-cards", "report"),
    ("my-evaluations", "skills"),
    ("periodic-assessment", "skills"),
    ("prior-assessments", "skills"),
    ("discussions", "message"),
    ("information-surveys", "news"),
    ("my-meetings", "calendar"),
    ("menu", "food"),
    ("account", "person"),
];

/// Destinations that can be removed from the navigation controls.
pub const DRAWER_DESTINATIONS: [&str; 20] = [
    "timetable",
    "contents-resources",
    "assignment",
    "pedagogical-forums",
    "digital-textbooks",
    "notebook",
    "my-grades",
    "gradebook",
    "report-card",
    "class-report-card",
    "old-report-cards",
    "my-evaluations",
    "periodic-assessment",
    "prior-assessments",
    "discussions",
    "information-surveys",
    "my-meetings",
    "menu",
    "account",
    "documents",
];

pub const HIDEABLE_DESTINATIONS: [&str; 20] = DRAWER_DESTINATIONS;

pub fn canonical_destination(destination: &str) -> &str {
    match destination {
        "contents-resources" => "contents-resources",
        "assignment" => "homework",
        "pedagogical-forums" => "pedagogical-forums",
        "digital-textbooks" => "digital-textbooks",
        "notebook" => "attendance",
        "my-grades" | "gradebook" => "grades",
        "report-card" | "class-report-card" | "old-report-cards" => "reports",
        "my-evaluations" | "periodic-assessment" | "prior-assessments" => "skills",
        "discussions" => "messages",
        "information-surveys" => "news",
        "my-meetings" => "agenda",
        "menu" => "menus",
        "account" => "identity",
        other => other,
    }
}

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

pub fn detail(kind: DetailKind, icon_name: &str, title: impl Into<SharedString>) -> Detail {
    Detail {
        kind,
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

/// The given name of a student, for the greeting. PRONOTE writes
/// "SURNAME Given name", so a leading word in capitals is the surname. A name
/// in the other order, or written in capitals throughout, keeps its first word.
fn given_name(name: &str) -> Option<&str> {
    let words: Vec<&str> = name.split_whitespace().collect();
    let first = *words.first()?;
    let capitalized = |word: &str| word.chars().any(|character| character.is_lowercase());
    Some(if capitalized(first) {
        first
    } else {
        words
            .iter()
            .skip(1)
            .copied()
            .find(|word| capitalized(word))
            .unwrap_or(first)
    })
}

fn drawer_group(destination: &str) -> &'static str {
    match destination {
        "timetable" => "",
        "contents-resources" | "assignment" | "pedagogical-forums" | "digital-textbooks" => {
            "drawer-homework"
        }
        "notebook" => "drawer-student-administration",
        "my-grades" | "gradebook" | "report-card" | "class-report-card" | "old-report-cards" => {
            "drawer-grades"
        }
        "my-evaluations" | "periodic-assessment" | "prior-assessments" => "drawer-competencies",
        "discussions" | "information-surveys" | "my-meetings" | "menu" => "communication",
        "account" | "documents" | "settings" => "drawer-my-data",
        _ => "",
    }
}

const DRAWER_ORDER: [&str; 21] = [
    "timetable",
    "contents-resources",
    "assignment",
    "pedagogical-forums",
    "digital-textbooks",
    "notebook",
    "my-grades",
    "gradebook",
    "report-card",
    "class-report-card",
    "old-report-cards",
    "my-evaluations",
    "periodic-assessment",
    "prior-assessments",
    "discussions",
    "information-surveys",
    "my-meetings",
    "menu",
    "account",
    "documents",
    "settings",
];

fn urgent_homework_count(data: &SchoolData, today: NaiveDate) -> u32 {
    data.homework
        .iter()
        .filter(|item| !item.done && item.due <= today)
        .count() as u32
}

pub fn nav(ui: &App, state: &State) {
    let session = ui.global::<Session>();
    let selected = state.destination.as_str();
    let canonical = canonical_destination(selected);
    session.set_destination(selected.into());
    ui.global::<PageData>().set_search_hint(match canonical {
        "messages" => t("search-discussions"),
        "pedagogical-forums" => t("search-pedagogical-forums"),
        "homework" => t("search-homework"),
        "lesson-log" => t("search-lesson-log"),
        "contents-resources" => t("search-contents-resources"),
        "documents" => t("search-documents"),
        "digital-textbooks" => t("search-digital-textbooks"),
        "grades" => t("search-grades"),
        "skills" => t("search-evaluations"),
        "reports" => t("search-reports"),
        "attendance" => t("search-attendance"),
        "news" => t("search-news"),
        "menus" => t("search-menus"),
        "teachers" => t("search-teachers"),
        "agenda" => t("search-agenda"),
        _ => SharedString::default(),
    });
    session.set_title(title(selected));
    let today = state.today();
    let choices = DESTINATIONS
        .iter()
        .filter(|(id, _)| state.visible(id))
        .map(|(id, glyph)| {
            let badge = state.data.as_ref().map_or(0, |data| match *id {
                "homework" => urgent_homework_count(data, today),
                other => unread(data, other),
            });
            Choice {
                key: (*id).into(),
                route: (*id).into(),
                label: title(id),
                icon: icon(glyph),
                badge: if badge > 0 {
                    badge.to_string().into()
                } else {
                    SharedString::default()
                },
                group: SharedString::default(),
                section: false,
                expanded: false,
            }
        });
    let (main, _more): (Vec<_>, Vec<_>) = choices.partition(|choice| {
        matches!(
            choice.key.as_str(),
            "home" | "timetable" | "homework" | "grades"
        )
    });
    let mut drawer = Vec::new();
    let mut last_group = "";
    for destination in DRAWER_ORDER {
        let Some((_, glyph)) = DESTINATIONS.iter().find(|(id, _)| *id == destination) else {
            continue;
        };
        let base = canonical_destination(destination);
        if !state.allowed(base)
            || state.hidden_destinations.contains(destination)
            || state.hidden_destinations.contains(base)
        {
            continue;
        }
        let group = drawer_group(destination);
        let expanded = state.drawer_groups.get(group).copied().unwrap_or(true);
        if group != last_group && !group.is_empty() {
            drawer.push(Choice {
                key: format!("group:{group}").into(),
                route: String::new().into(),
                label: t(group),
                section: true,
                expanded,
                ..Default::default()
            });
            last_group = group;
        }
        if group.is_empty() || expanded {
            let badge = state.data.as_ref().map_or(0, |data| match base {
                "homework" => urgent_homework_count(data, state.today()),
                other => unread(data, other),
            });
            drawer.push(Choice {
                key: destination.into(),
                route: destination.into(),
                label: title(destination),
                icon: icon(glyph),
                badge: if badge > 0 {
                    badge.to_string().into()
                } else {
                    SharedString::default()
                },
                ..Default::default()
            });
        }
    }
    let drawer_unread = state.data.as_ref().map_or(0, |data| {
        let messages = if state.allowed("messages") {
            unread(data, "messages")
        } else {
            0
        };
        let news = if state.allowed("news") {
            unread(data, "news")
        } else {
            0
        };
        (messages + news) as i32
    });
    session.set_drawer_unread(drawer_unread);
    session.set_active_tab(
        main.iter()
            .position(|choice| choice.key == selected)
            .map_or(-1, |i| i as i32),
    );
    session.set_tabs(list(main));
    session.set_destinations(list(drawer));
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
    } else {
        session.set_establishment(SharedString::default());
        session.set_name(SharedString::default());
        session.set_class_name(SharedString::default());
        session.set_initials(SharedString::default());
    }
}

fn format_duration_minutes(total_minutes: i64) -> SharedString {
    let mins = total_minutes.max(1);
    let hours = mins / 60;
    let rem = mins % 60;
    if hours > 0 && rem > 0 {
        args(
            "duration-hours-minutes",
            &[
                ("hours", &hours.to_string()),
                ("minutes", &format!("{rem:02}")),
            ],
        )
    } else if hours > 0 {
        args("duration-hours", &[("hours", &hours.to_string())])
    } else {
        args("duration-minutes", &[("minutes", &mins.to_string())])
    }
}

/// Returns the earliest date strictly after `after` that has at least one
/// non-cancelled lesson in `timetable`.
pub(super) fn next_school_day(timetable: &Timetable, after: NaiveDate) -> Option<NaiveDate> {
    timetable
        .lessons
        .iter()
        .filter(|lesson| lesson.status != LessonStatus::Cancelled && lesson.starts.date() > after)
        .map(|lesson| lesson.starts.date())
        .min()
}

pub fn home(ui: &App, state: &State, data: &SchoolData) {
    let home = ui.global::<HomeData>();
    let mut notices = Vec::new();
    if data.outside_connection_hours {
        notices.push(t("school-restricted-hours"));
    }
    if data.documents_to_sign > 0 {
        notices.push(count("documents-to-sign", data.documents_to_sign));
    }
    home.set_notices(list(notices));
    home.set_school_links(list(data.school_links.iter().map(|link| {
        entry(
            &link.url,
            if link.url.is_empty() { "info" } else { "link" },
            &link.label,
            &link.comment,
        )
    })));
    let name = state
        .identity()
        .and_then(|(_, student)| given_name(&student.name))
        .unwrap_or_default();
    home.set_greeting(args("greeting", &[("name", name)]));
    let now = state.now();
    let today = data.home_date.unwrap_or_else(|| now.date());
    home.set_date(full_date(today).to_uppercase().into());
    let mut today_lessons = data
        .timetable
        .lessons
        .iter()
        .filter(|lesson| lesson.starts.date() == today)
        .collect::<Vec<_>>();
    today_lessons.sort_by_key(|lesson| lesson.starts);

    let active_lesson = today_lessons.iter().copied().find(|lesson| {
        lesson.status != LessonStatus::Cancelled
            && lesson.starts <= now
            && timetable::lesson_end(lesson, &data.timetable).is_some_and(|end| now < end)
    });
    let next_today = today_lessons
        .iter()
        .copied()
        .find(|lesson| lesson.status != LessonStatus::Cancelled && lesson.starts > now);

    let mut upcoming: Vec<_> = data.homework.iter().filter(|item| !item.done).collect();
    upcoming.sort_by_key(|item| item.due);
    let pending_homework_count = upcoming.len();

    let day_done = today == now.date() && active_lesson.is_none() && next_today.is_none();
    let next_day = if day_done {
        next_school_day(&data.timetable, today)
    } else {
        None
    };

    let (display_day, display_lessons, lessons_heading) = if let Some(day) = next_day {
        let mut next_lessons = data
            .timetable
            .lessons
            .iter()
            .filter(|lesson| lesson.starts.date() == day)
            .collect::<Vec<_>>();
        next_lessons.sort_by_key(|lesson| lesson.starts);
        let heading = if day == today + Days::new(1) {
            t("tomorrow-lessons")
        } else {
            args("next-lessons-on", &[("date", &full_date(day))])
        };
        (day, next_lessons, heading)
    } else {
        (today, today_lessons, t("today-lessons"))
    };

    if let Some(lesson) = active_lesson {
        let mins_left = timetable::lesson_end(lesson, &data.timetable)
            .map_or(0, |end| (end - now).num_minutes().max(1));
        home.set_spotlight_id(lesson.id.as_str().into());
        home.set_spotlight_kicker(t("in-progress").to_uppercase().into());
        home.set_spotlight_title(lesson.subject.name.as_str().into());
        home.set_spotlight_meta(joined([
            lesson.room.as_str().into(),
            lesson.teacher.as_str().into(),
            times(lesson, &data.timetable),
        ]));
        home.set_spotlight_countdown(args(
            "ends-in",
            &[("duration", &format_duration_minutes(mins_left))],
        ));
        home.set_spotlight_tint(theme::subject_tint(lesson.subject.color));
    } else if let Some(lesson) = next_today {
        let mins_until = (lesson.starts - now).num_minutes().max(1);
        home.set_spotlight_id(lesson.id.as_str().into());
        home.set_spotlight_kicker(t("next-up").to_uppercase().into());
        home.set_spotlight_title(lesson.subject.name.as_str().into());
        home.set_spotlight_meta(joined([
            lesson.room.as_str().into(),
            lesson.teacher.as_str().into(),
            times(lesson, &data.timetable),
        ]));
        home.set_spotlight_countdown(args(
            "starts-in",
            &[("duration", &format_duration_minutes(mins_until))],
        ));
        home.set_spotlight_tint(theme::subject_tint(lesson.subject.color));
    } else if let Some(day) = next_day {
        if let Some(first) = display_lessons
            .iter()
            .copied()
            .find(|lesson| lesson.status != LessonStatus::Cancelled)
        {
            let kicker = if day == today + Days::new(1) {
                t("tomorrow").to_uppercase()
            } else {
                full_date(day).to_uppercase()
            };
            home.set_spotlight_id(first.id.as_str().into());
            home.set_spotlight_kicker(kicker.into());
            home.set_spotlight_title(first.subject.name.as_str().into());
            home.set_spotlight_meta(joined([
                first.room.as_str().into(),
                first.teacher.as_str().into(),
                times(first, &data.timetable),
            ]));
            home.set_spotlight_countdown(day_schedule_summary(&display_lessons, &data.timetable));
            home.set_spotlight_tint(theme::subject_tint(first.subject.color));
        } else {
            home.set_spotlight_id(SharedString::default());
            home.set_spotlight_kicker(SharedString::default());
            home.set_spotlight_title(SharedString::default());
            home.set_spotlight_meta(SharedString::default());
            home.set_spotlight_countdown(SharedString::default());
            home.set_spotlight_tint(Color::default());
        }
    } else if state.allowed("timetable") {
        home.set_spotlight_id(SharedString::default());
        home.set_spotlight_kicker(t("today").to_uppercase().into());
        home.set_spotlight_title(t(if display_lessons.is_empty() {
            "no-lessons"
        } else {
            "day-finished"
        }));
        home.set_spotlight_meta(if state.allowed("homework") {
            count("homework-count", pending_homework_count)
        } else {
            SharedString::default()
        });
        home.set_spotlight_countdown(SharedString::default());
        home.set_spotlight_tint(Color::default());
    } else {
        home.set_spotlight_id(SharedString::default());
        home.set_spotlight_kicker(SharedString::default());
        home.set_spotlight_title(SharedString::default());
        home.set_spotlight_meta(SharedString::default());
        home.set_spotlight_countdown(SharedString::default());
        home.set_spotlight_tint(Color::default());
    }

    home.set_lessons_date(display_day.to_string().into());
    home.set_lessons_heading(lessons_heading);
    home.set_homework_first(day_done && !upcoming.is_empty());
    home.set_lessons(list(lesson_rows(&display_lessons, &data.timetable, now)));

    let show_today_lunch = display_day == today
        && chrono::NaiveTime::from_hms_opt(14, 30, 0).is_some_and(|cutoff| now.time() < cutoff);
    let lunch_day = if display_day > today || show_today_lunch {
        Some(display_day)
    } else {
        None
    };
    if let Some((day, menu)) = state
        .allowed("menus")
        .then(|| {
            lunch_day.and_then(|d| {
                data.home_menus
                    .iter()
                    .chain(&data.menus)
                    .find(|item| item.date == d && !item.main.is_empty())
                    .map(|m| (d, m))
            })
        })
        .flatten()
    {
        home.set_lunch_heading(if day == today {
            t("today-lunch")
        } else if day == today + Days::new(1) {
            t("tomorrow-lunch")
        } else {
            t("next-lunch")
        });
        home.set_lunch_title(menu.main.as_str().into());
        home.set_lunch_meta(joined([
            menu.starter.as_str().into(),
            menu.dessert.as_str().into(),
        ]));
        home.set_lunch_tag(if menu.vegetarian {
            t("vegetarian")
        } else {
            SharedString::default()
        });
    } else {
        home.set_lunch_heading(SharedString::default());
        home.set_lunch_title(SharedString::default());
        home.set_lunch_meta(SharedString::default());
        home.set_lunch_tag(SharedString::default());
    }
    home.set_homework(list(upcoming.into_iter().take(4).map(|item| {
        let mut row = homework_row(
            item,
            today,
            state.optimistic_homework.get(&item.id).copied(),
        );
        row.meta = joined([due(item, today), row.meta]);
        row
    })));
    // A dashboard can intentionally omit grades during restricted hours.
    // Never fill that empty list with marks from a previously viewed term.
    let latest_periods = data
        .home_grades
        .as_ref()
        .map_or(data.grades.as_slice(), std::slice::from_ref);
    let mut latest: Vec<_> = latest_periods
        .iter()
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
        .filter(|(_, _, grade)| grade.date.is_some_and(|date| date <= today))
        .collect();
    latest.sort_by_key(|(_, _, grade)| std::cmp::Reverse(grade.date));
    home.set_grades(list(latest.into_iter().take(4).map(
        |(subject, period, grade)| Entry {
            value: grade_mark(grade),
            accent_only: true,
            tint: theme::subject_tint(subject.subject.color),
            meta: joined([
                grade.date.map_or_else(SharedString::default, date),
                class_mark(grade.class_average, grade.out_of),
            ]),
            ..entry(
                &assessment_id(period, subject, grade),
                "grades",
                if grade.title.trim().is_empty() {
                    &subject.subject.name
                } else {
                    &grade.title
                },
                if grade.title.trim().is_empty() {
                    ""
                } else {
                    &subject.subject.name
                },
            )
        },
    )));
    let update_summary = |key, available: SharedString| {
        state
            .reads
            .get(&key)
            .filter(|status| status.freshness.is_none())
            .map_or(available, |status| {
                status
                    .error
                    .map_or_else(|| t("refreshing"), |error| t(super::error_key(error)))
            })
    };
    let unread_messages = unread(data, "messages");
    let unread_news = unread(data, "news");
    home.set_updates(list(
        [
            Entry {
                tag: if unread_messages > 0 {
                    unread_messages.to_string().into()
                } else {
                    SharedString::default()
                },
                ..entry(
                    "messages",
                    "message",
                    title("messages"),
                    update_summary(ReadKey::Messages, count("unread-messages", unread_messages)),
                )
            },
            Entry {
                tag: if unread_news > 0 {
                    unread_news.to_string().into()
                } else {
                    SharedString::default()
                },
                ..entry(
                    "news",
                    "news",
                    title("news"),
                    update_summary(ReadKey::News, count("unread-news", unread_news)),
                )
            },
            entry(
                "attendance",
                "attendance",
                title("attendance"),
                update_summary(ReadKey::Attendance, attendance_summary(&data.attendance)),
            ),
        ]
        .into_iter()
        .filter(|row| state.allowed(&row.id)),
    ));
    home.set_show_timetable(state.allowed("timetable"));
    home.set_show_homework(state.allowed("homework"));
    home.set_show_grades(state.allowed("grades"));
    let hint = |key, empty| {
        let key = if state.provider.reads_home() {
            ReadKey::Home
        } else {
            key
        };
        state.reads.get(&key).map_or_else(
            || t(empty),
            |status| {
                status
                    .error
                    .map(|error| t(super::error_key(error)))
                    .unwrap_or_else(|| {
                        t(if status.ticket.is_some() && status.freshness.is_none() {
                            "refreshing"
                        } else {
                            empty
                        })
                    })
            },
        )
    };
    home.set_lessons_hint(hint(state.week_key(0), "no-lessons"));
    home.set_homework_hint(hint(ReadKey::Homework { today }, "empty-homework"));
    home.set_grades_hint(hint(ReadKey::Grades(None), "empty-grades"));
}

pub fn week(ui: &App, state: &State, data: &SchoolData) {
    let week = ui.global::<WeekData>();
    let now = state.now();
    let first = timetable::week(now.date(), state.week);
    let weekend = data.timetable.lessons.iter().any(|row| {
        row.starts.date() >= first + Days::new(5) && row.starts.date() <= first + Days::new(6)
    }) || state.day > 4;
    let day_count = if weekend { 7 } else { 5 };
    let last = first + Days::new(day_count - 1);
    let selected = first + Days::new(state.day as u64);
    week.set_title(args(
        "week-range",
        &[("first", &date(first)), ("last", &date(last))],
    ));
    week.set_days(list((0..day_count).map(|i| {
        let d = first + Days::new(i);
        let mut has_events = false;
        let mut has_alert = false;
        for lesson in data
            .timetable
            .lessons
            .iter()
            .filter(|row| row.starts.date() == d)
        {
            has_events = true;
            if lesson.status != LessonStatus::Scheduled {
                has_alert = true;
            }
        }
        Day {
            has_events,
            has_alert,
            ..day(d, now.date())
        }
    })));
    let geometry = timetable::grid(&data.timetable, first, last, now);
    week.set_grid_available(geometry.is_some());
    week.set_can_jump_today(state.week != 0 || selected != now.date());
    week.set_selected_day(state.day as i32);
    week.set_list_mode(state.day_list || geometry.is_none());
    week.set_selected_date(full_date(selected));
    let mut rows = data
        .timetable
        .lessons
        .iter()
        .filter(|item| item.starts.date() == selected)
        .collect::<Vec<_>>();
    rows.sort_by_key(|row| row.starts);
    week.set_day_summary(day_schedule_summary(&rows, &data.timetable));
    week.set_lessons(list(lesson_rows(&rows, &data.timetable, now)));
    if let Some(grid) = geometry {
        week.set_hours(list(grid.ticks.into_iter().map(|(at, offset)| Tick {
            label: time(at),
            offset,
        })));
        week.set_slots(list(grid.lessons.into_iter().map(|position| {
            Slot {
                id: position.lesson.id.as_str().into(),
                title: position.lesson.subject.short_name.as_str().into(),
                room: position.lesson.room.as_str().into(),
                label: format!(
                    "{} · {} · {} · {}",
                    position.lesson.subject.name,
                    times(position.lesson, &data.timetable),
                    position.lesson.room,
                    t(lesson_key(position.lesson.status))
                )
                .into(),
                column: position.column as i32,
                start: position.start,
                duration: position.duration,
                lane: position.lane as i32,
                lanes: position.lanes as i32,
                tint: theme::subject_tint(position.lesson.subject.color),
                status: lesson_display_status(position.lesson.status),
            }
        })));
        let (column, offset) = grid.now.unwrap_or((0, -1.0));
        week.set_now_at(offset);
        week.set_now_column(column as i32);
    } else {
        week.set_hours(ModelRc::default());
        week.set_slots(ModelRc::default());
        week.set_now_at(-1.0);
    }
}

fn day(date: NaiveDate, today: NaiveDate) -> Day {
    Day {
        label: weekday(date, true),
        number: date.day().to_string().into(),
        today: date == today,
        has_events: false,
        has_alert: false,
    }
}

fn lesson_display_status(status: LessonStatus) -> LessonDisplayStatus {
    match status {
        LessonStatus::Scheduled => LessonDisplayStatus::Scheduled,
        LessonStatus::Modified => LessonDisplayStatus::Modified,
        LessonStatus::Cancelled => LessonDisplayStatus::Cancelled,
    }
}

fn lesson_key(status: LessonStatus) -> &'static str {
    match status {
        LessonStatus::Scheduled => "scheduled",
        LessonStatus::Modified => "modified",
        LessonStatus::Cancelled => "cancelled",
    }
}

fn times(item: &Lesson, grid: &Timetable) -> SharedString {
    let start = time(item.starts.time());
    timetable::lesson_end(item, grid).map_or_else(
        || start.clone(),
        |end| {
            args(
                "lesson-time-range",
                &[("start", &start), ("end", &time(end.time()))],
            )
        },
    )
}

/// Summarises a day's effective schedule: real start-to-end span excluding
/// cancelled edge lessons, active lesson count, and cancelled count.
pub(super) fn day_schedule_summary(lessons: &[&Lesson], grid: &Timetable) -> SharedString {
    if lessons.is_empty() {
        return SharedString::default();
    }
    let active: Vec<_> = lessons
        .iter()
        .copied()
        .filter(|lesson| lesson.status != LessonStatus::Cancelled)
        .collect();
    let cancelled = lessons.len() - active.len();
    let span = match (active.first(), active.last()) {
        (Some(first), Some(last)) => {
            let start = time(first.starts.time());
            let finish = active
                .iter()
                .filter_map(|lesson| timetable::lesson_end(lesson, grid))
                .max()
                .or_else(|| timetable::lesson_end(last, grid));
            finish.map_or(start.clone(), |end| {
                args(
                    "lesson-time-range",
                    &[("start", &start), ("end", &time(end.time()))],
                )
            })
        }
        _ => SharedString::default(),
    };
    joined([
        span,
        if !active.is_empty() {
            count("lesson-count", active.len())
        } else {
            SharedString::default()
        },
        if cancelled > 0 {
            count("cancelled-count", cancelled)
        } else {
            SharedString::default()
        },
    ])
}

pub(super) fn lesson_rows(items: &[&Lesson], grid: &Timetable, now: NaiveDateTime) -> Vec<Entry> {
    let mut prev_end: Option<NaiveDateTime> = None;
    let mut result = Vec::with_capacity(items.len());
    for item in items {
        let end = timetable::lesson_end(item, grid);
        // A cancellation stays visible, but only the next active lesson ends the gap.
        let gap_label =
            if let Some(prev) = prev_end.filter(|_| item.status != LessonStatus::Cancelled) {
                let gap_mins = (item.starts - prev).num_minutes();
                if gap_mins >= 45 {
                    args(
                        "free-period",
                        &[("duration", &format_duration_minutes(gap_mins))],
                    )
                } else {
                    SharedString::default()
                }
            } else {
                SharedString::default()
            };
        if item.status != LessonStatus::Cancelled {
            prev_end = end.map(|finish| prev_end.map_or(finish, |existing| existing.max(finish)));
        }
        let current = item.starts <= now
            && end.is_some_and(|finish| now < finish)
            && item.status != LessonStatus::Cancelled;
        let past = item.starts.date() == now.date()
            && end.map_or(item.starts < now, |finish| finish <= now);
        let tag = if current {
            t("in-progress")
        } else if let Some(label) = &item.status_label {
            label.as_str().into()
        } else if item.status != LessonStatus::Scheduled {
            t(lesson_key(item.status))
        } else {
            SharedString::default()
        };
        result.push(Entry {
            value: time(item.starts.time()),
            secondary_value: end.map_or_else(SharedString::default, |finish| time(finish.time())),
            tag,
            gap_label,
            highlighted: current,
            critical: item.status == LessonStatus::Cancelled,
            dimmed: past && !current,
            tint: theme::subject_tint(item.subject.color),
            ..entry(
                &item.id,
                "calendar",
                &item.subject.name,
                joined([item.room.as_str().into(), item.teacher.as_str().into()]),
            )
        });
    }
    result
}

fn files(attachments: &[Attachment]) -> ModelRc<Entry> {
    list(attachments.iter().map(file_row))
}

fn file_row(item: &Attachment) -> Entry {
    let id = item.reference.as_ref().map(|id| format!("attachment/{id}"));
    entry(id.as_deref().unwrap_or(&item.url), "file", &item.name, "")
}

pub fn lesson_detail(lesson: &Lesson, grid: &Timetable, homework: &[Homework]) -> Detail {
    lesson_detail_with_content(lesson, grid, &lesson.content, &lesson.attachments, homework)
}

pub(super) fn agenda_detail(event: &AgendaEvent) -> Detail {
    let start = time(event.starts.time());
    let when = event.ends.map_or_else(
        || start.clone(),
        |end| {
            args(
                "lesson-time-range",
                &[("start", &start), ("end", &time(end.time()))],
            )
        },
    );
    Detail {
        subtitle: full_date(event.starts.date()),
        summary: joined([when, event.location.as_str().into()]),
        body: event.body.as_str().into(),
        ..detail(DetailKind::Agenda, "calendar", &event.title)
    }
}

pub(super) fn lesson_log_detail(item: &LessonLogEntry) -> Detail {
    let title = if item.title.trim().is_empty() {
        t("pedagogical-resource")
    } else {
        item.title.as_str().into()
    };
    Detail {
        subtitle: item.subject.as_str().into(),
        summary: full_date(item.date),
        body: item.body.as_str().into(),
        attachments: files(&item.attachments),
        ..detail(DetailKind::LessonLog, "checklist", title)
    }
}

fn lesson_log_title(item: &LessonLogEntry) -> SharedString {
    if item.title.trim().is_empty() {
        t("pedagogical-resource")
    } else {
        item.title.as_str().into()
    }
}

pub(super) fn school_document(item: &SchoolDocument) -> Detail {
    let attachments = if item.attachments.is_empty() {
        if item.attachment.name.is_empty()
            && item.attachment.url.is_empty()
            && item.attachment.reference.is_none()
        {
            Vec::new()
        } else {
            vec![file_row(&item.attachment)]
        }
    } else {
        item.attachments.iter().map(file_row).collect()
    };
    Detail {
        summary: item
            .published
            .map_or_else(SharedString::default, date_with_year),
        body: item.body.as_str().into(),
        attachments: list(attachments),
        ..detail(DetailKind::Documents, "file", &item.title)
    }
}

pub(super) fn lesson_detail_with_content(
    lesson: &Lesson,
    grid: &Timetable,
    content: &str,
    attachments: &[Attachment],
    homework: &[Homework],
) -> Detail {
    let mut rows = vec![
        entry("", "pin", &lesson.room, t("room")),
        entry("", "people", &lesson.teacher, &lesson.group),
    ];
    let lesson_day = lesson.starts.date();
    let linked_homework: Vec<_> = homework
        .iter()
        .filter(|item| {
            item.due == lesson_day
                && (item.subject.id == lesson.subject.id
                    || item.subject.name.eq_ignore_ascii_case(&lesson.subject.name))
        })
        .collect();
    for (idx, item) in linked_homework.into_iter().enumerate() {
        let (title, _) = homework_heading(item);
        let subtitle = assignment_line(item);
        rows.push(Entry {
            group: if idx == 0 {
                t("lesson-homework")
            } else {
                SharedString::default()
            },
            checked: item.done,
            tag: if item.done {
                t("done")
            } else {
                SharedString::default()
            },
            tint: theme::subject_tint(item.subject.color),
            ..entry(
                &format!("homework/{}", item.id),
                "checklist",
                title,
                subtitle,
            )
        });
    }
    Detail {
        subtitle: lesson
            .status_label
            .as_deref()
            .map_or_else(|| t(lesson_key(lesson.status)), Into::into),
        summary: format!(
            "{} · {}",
            full_date(lesson.starts.date()),
            times(lesson, grid)
        )
        .into(),
        body: content.into(),
        tint: theme::subject_tint(lesson.subject.color),
        rows: list(rows),
        attachments: files(attachments),
        ..detail(DetailKind::Lesson, "calendar", &lesson.subject.name)
    }
}

fn due(item: &Homework, today: NaiveDate) -> SharedString {
    if item.due < today {
        t("overdue")
    } else if item.due == today {
        t("today")
    } else if item.due == today + Days::new(1) {
        t("tomorrow")
    } else {
        full_date(item.due)
    }
}

/// Title and subtitle of an assignment. PRONOTE names a theme for some
/// assignments only; the others show their subject as the title.
fn homework_heading(item: &Homework) -> (SharedString, SharedString) {
    let subject = item.subject.name.as_str().into();
    if item.title.trim().is_empty() || item.title.trim() == item.subject.name.trim() {
        (subject, SharedString::default())
    } else {
        (item.title.as_str().into(), subject)
    }
}

/// The first line of the text of an assignment. An instance gives most
/// assignments no theme, and two of one subject differ only in their text.
fn assignment_line(item: &Homework) -> SharedString {
    item.description
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .into()
}

fn homework_row(item: &Homework, today: NaiveDate, pending: Option<bool>) -> Entry {
    let (title, subtitle) = homework_heading(item);
    let subtitle = if subtitle.is_empty() {
        assignment_line(item)
    } else {
        subtitle
    };
    let checked = pending.unwrap_or(item.done);
    let attachments = if !item.attachments.is_empty() {
        count("attachment-count", item.attachments.len())
    } else {
        SharedString::default()
    };
    Entry {
        checked,
        dimmed: checked,
        pending: pending.is_some(),
        locked: !item.manual_switch,
        meta: attachments,
        tag: if pending.is_some() {
            t("write-pending")
        } else {
            SharedString::default()
        },
        tint: theme::subject_tint(item.subject.color),
        critical: !item.done && item.due < today,
        ..entry(&item.id, "checklist", title, subtitle)
    }
}

pub(super) fn update_homework(ui: &App, state: &State, id: &str) {
    let Some(data) = &state.data else { return };
    let Some(item) = data.homework.iter().find(|row| row.id == id) else {
        return;
    };
    let today = state.today();
    let pending = state.optimistic_homework.get(id).copied();
    if state.destination == "homework" {
        let page = ui.global::<PageData>();
        let rows = page.get_rows();
        if let Some((index, old)) = rows.iter().enumerate().find(|(_, row)| row.id == id) {
            rows.set_row_data(
                index,
                Entry {
                    group: old.group,
                    ..homework_row(item, today, pending)
                },
            );
        }
    } else if state.destination == "home" {
        let home = ui.global::<HomeData>();
        let rows = home.get_homework();
        if let Some((index, _)) = rows.iter().enumerate().find(|(_, row)| row.id == id) {
            let mut updated = homework_row(item, today, pending);
            updated.meta = joined([due(item, today), updated.meta]);
            rows.set_row_data(index, updated);
        }
    }
}

pub fn homework_detail(item: &Homework, pending: Option<bool>, can_write: bool) -> Detail {
    let (title, subtitle) = homework_heading(item);
    Detail {
        subtitle,
        summary: full_date(item.due),
        body: item.description.as_str().into(),
        checked: pending.unwrap_or(item.done),
        pending: pending.is_some(),
        action: if !can_write || !item.manual_switch {
            SharedString::default()
        } else {
            t(if pending.is_some() {
                "write-pending"
            } else if item.done {
                "mark-undone"
            } else {
                "mark-done"
            })
        },
        tint: theme::subject_tint(item.subject.color),
        attachments: files(&item.attachments),
        ..detail(DetailKind::Homework, "checklist", title)
    }
}

fn average_number(value: f32) -> SharedString {
    number(value, 2)
}

fn mark(score: f32, scale: Option<f32>) -> SharedString {
    let score = decimal(score);
    scale
        .filter(|scale| scale.is_finite() && *scale > 0.0)
        .map_or_else(
            || score.clone(),
            |scale| {
                args(
                    "grade-mark",
                    &[("score", &score), ("scale", &decimal(scale))],
                )
            },
        )
}

fn average_mark(score: f32, scale: Option<f32>) -> SharedString {
    let score = average_number(score);
    scale
        .filter(|scale| scale.is_finite() && *scale > 0.0)
        .map_or_else(
            || score.clone(),
            |scale| {
                args(
                    "grade-mark",
                    &[("score", &score), ("scale", &decimal(scale))],
                )
            },
        )
}

fn assessment_id(period: &str, subject: &SubjectGrades, grade: &Grade) -> String {
    format!("assessment/{period}/{}/{}", subject.subject.id, grade.id)
}

fn assessment_title(grade: &Grade) -> SharedString {
    if grade.title.trim().is_empty() {
        t("grade-assessment")
    } else {
        grade.title.as_str().into()
    }
}

/// Show the selected assessment on its original scale, including only
/// statistics the school supplied.
pub(super) fn assessment_detail(data: &SchoolData, id: &str) -> Option<Detail> {
    let mut parts = id.strip_prefix("assessment/")?.splitn(3, '/');
    let (period, subject, grade) = (parts.next()?, parts.next()?, parts.next()?);
    let grades = data
        .home_grades
        .iter()
        .chain(&data.grades)
        .find(|row| row.period_id == period)?;
    let subject = grades
        .subjects
        .iter()
        .find(|row| row.subject.id == subject)?;
    let grade = subject.grades.iter().find(|row| row.id == grade)?;
    let mut rows = Vec::new();
    for (key, value) in [
        ("grade-class", grade.class_average),
        ("grade-lowest", grade.minimum),
        ("grade-highest", grade.maximum),
        ("grade-coefficient", grade.coefficient),
    ] {
        if let Some(value) = value.filter(|v| v.is_finite()) {
            rows.push(Entry {
                title: t(key),
                value: decimal(value),
                ..Default::default()
            });
        }
    }
    Some(Detail {
        subtitle: joined([
            subject.subject.name.as_str().into(),
            grade
                .date
                .map_or_else(SharedString::default, date_with_year),
        ]),
        summary: joined([
            grade_mark(grade),
            if grade.optional {
                t("grade-optional")
            } else {
                SharedString::default()
            },
            if grade.bonus {
                t("grade-bonus")
            } else {
                SharedString::default()
            },
        ]),
        body: grade.comment.as_str().into(),
        rows: list(rows),
        ..detail(DetailKind::Grade, "grades", assessment_title(grade))
    })
}

fn grade_mark(grade: &Grade) -> SharedString {
    match grade.mark {
        GradeMark::Score(score) if score.is_finite() => mark(score, grade.out_of),
        GradeMark::Missing => t("grade-missing"),
        GradeMark::Absent => t("grade-absent"),
        GradeMark::AbsentZero => t("grade-absent-zero"),
        GradeMark::Excused => t("grade-excused"),
        GradeMark::Unfit => t("grade-unfit"),
        GradeMark::NotReturned => t("grade-not-returned"),
        GradeMark::NotReturnedZero => t("grade-not-returned-zero"),
        GradeMark::Congratulations => t("grade-congratulations"),
        GradeMark::Ungraded | GradeMark::Score(_) => t("grade-ungraded"),
    }
}

fn class_mark(value: Option<f32>, scale: Option<f32>) -> SharedString {
    value
        .filter(|value| value.is_finite())
        .map_or_else(SharedString::default, |value| {
            args("class-average", &[("value", &average_mark(value, scale))])
        })
}

fn joined(parts: impl IntoIterator<Item = SharedString>) -> SharedString {
    parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(|part| part.to_string())
        .collect::<Vec<_>>()
        .join(" · ")
        .into()
}

fn statistic(key: &str, value: Option<f32>) -> SharedString {
    value
        .filter(|value| value.is_finite())
        .map_or_else(SharedString::default, |value| {
            args(key, &[("value", &decimal(value))])
        })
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

fn signed_delta(value: f32) -> SharedString {
    if value.abs() < 0.005 {
        number(0.0, 2)
    } else {
        format!("{}{}", if value > 0.0 { "+" } else { "" }, number(value, 2)).into()
    }
}

fn vs_class(average: &Average) -> SharedString {
    match (average.student, average.class) {
        (Some(student), Some(class)) if student.is_finite() && class.is_finite() => {
            let diff = student - class;
            let formatted = format!("{}{}", if diff > 0.0 { "+" } else { "" }, number(diff, 1));
            args("vs-class", &[("value", &formatted)])
        }
        _ => SharedString::default(),
    }
}

fn parse_locale_decimal(input: &str) -> Option<f32> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = trimmed.replace(',', ".");
    let value = normalized.parse::<f32>().ok()?;
    value.is_finite().then_some(value)
}

fn weighted_mark(grade: &Grade, target_scale: f32) -> Option<(f32, f32)> {
    let weight = grade.coefficient.unwrap_or(1.0);
    if !weight.is_finite() || weight <= 0.0 || grade.optional || grade.bonus {
        return None;
    }
    let score = match (grade.mark, grade.out_of) {
        (GradeMark::Score(score), Some(scale)) if scale.is_finite() && scale > 0.0 => {
            score / scale * target_scale
        }
        (GradeMark::AbsentZero | GradeMark::NotReturnedZero, _) => 0.0,
        _ => return None,
    };
    score.is_finite().then_some((score * weight, weight))
}

/// Computes the simulated subject average and overall term average when adding
/// a hypothetical grade (`score_str` out of `out_of_str` with `weight_str`).
pub(super) fn simulate_grades(
    item: &SubjectGrades,
    period_grades: &Grades,
    score_str: &str,
    out_of_str: &str,
    weight_str: &str,
) -> (SharedString, SharedString) {
    let Some(score) = parse_locale_decimal(score_str).filter(|v| *v >= 0.0) else {
        return (SharedString::default(), SharedString::default());
    };
    let target_scale = item
        .average
        .scale
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or(20.0);
    let (Some(out_of), Some(weight)) = (
        parse_locale_decimal(out_of_str).filter(|v| *v > 0.0),
        parse_locale_decimal(weight_str).filter(|v| *v > 0.0),
    ) else {
        return Default::default();
    };
    if score > out_of * 2.0 {
        return Default::default();
    }

    let mut weighted_sum = 0.0f32;
    let mut total_weight = 0.0f32;
    for (points, weight) in item
        .grades
        .iter()
        .filter_map(|grade| weighted_mark(grade, target_scale))
    {
        weighted_sum += points;
        total_weight += weight;
    }
    let sim_normalized = (score / out_of) * target_scale;
    let new_subject_avg = (weighted_sum + sim_normalized * weight) / (total_weight + weight);
    if !new_subject_avg.is_finite() || total_weight == 0.0 {
        return Default::default();
    }
    let old_subject_avg = item
        .average
        .student
        .filter(|v| v.is_finite())
        .unwrap_or(weighted_sum / total_weight);
    let subject_delta = new_subject_avg - old_subject_avg;
    let sim_subject = args(
        "sim-subject-result",
        &[
            ("value", &average_mark(new_subject_avg, Some(target_scale))),
            ("delta", &signed_delta(subject_delta)),
        ],
    );

    let overall_scale = period_grades
        .average
        .scale
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or(target_scale);
    let mut old_overall_sum = 0.0f32;
    let mut old_overall_weight = 0.0f32;
    let mut new_overall_sum = 0.0f32;
    let mut new_overall_weight = 0.0f32;
    for subject in &period_grades.subjects {
        let w = subject.coefficient.unwrap_or(1.0);
        if !w.is_finite() || w <= 0.0 {
            continue;
        }
        let s_scale = subject
            .average
            .scale
            .filter(|s| s.is_finite() && *s > 0.0)
            .unwrap_or(overall_scale);
        if let Some(avg) = subject.average.student.filter(|v| v.is_finite()) {
            old_overall_sum += (avg / s_scale) * overall_scale * w;
            old_overall_weight += w;
        }
        if subject.subject.id == item.subject.id {
            new_overall_sum += (new_subject_avg / target_scale) * overall_scale * w;
            new_overall_weight += w;
        } else if let Some(avg) = subject.average.student.filter(|v| v.is_finite()) {
            new_overall_sum += (avg / s_scale) * overall_scale * w;
            new_overall_weight += w;
        }
    }
    let sim_overall = if new_overall_weight > 0.0 && period_grades.subjects.len() > 1 {
        let new_overall = new_overall_sum / new_overall_weight;
        let old_overall = period_grades
            .average
            .student
            .filter(|v| v.is_finite())
            .unwrap_or_else(|| {
                if old_overall_weight > 0.0 {
                    old_overall_sum / old_overall_weight
                } else {
                    new_overall
                }
            });
        args(
            "sim-overall-result",
            &[
                ("value", &average_mark(new_overall, Some(overall_scale))),
                ("delta", &signed_delta(new_overall - old_overall)),
            ],
        )
    } else {
        SharedString::default()
    };
    (sim_subject, sim_overall)
}

pub fn grade_detail(
    item: &SubjectGrades,
    period_grades: &Grades,
    sim_open: bool,
    sim_score: &str,
    sim_out_of: &str,
    sim_weight: &str,
) -> Detail {
    let mut grades = item.grades.iter().collect::<Vec<_>>();
    grades.sort_by_key(|row| std::cmp::Reverse(row.date));
    let mut chart = grades
        .iter()
        .filter(|grade| grade.date.is_some())
        .filter_map(|grade| match (grade.mark, grade.out_of) {
            (GradeMark::Score(score), Some(scale)) if scale.is_finite() && scale > 0.0 => {
                let fraction = score / scale;
                fraction.is_finite().then_some(fraction)
            }
            _ => None,
        })
        .take(12)
        .collect::<Vec<_>>();
    chart.reverse();
    let has_chart = chart.len() > 1;
    let count = chart.len().max(2) - 1;
    // The line fills the height of the chart: the range of the grades,
    // widened to a third of the scale. On the whole scale, grades around
    // 16 out of 20 drew a line flat along the top.
    let low = chart.iter().copied().reduce(f32::min).unwrap_or_default();
    let high = chart.iter().copied().reduce(f32::max).unwrap_or_default();
    let span = (high - low).max(0.3);
    let base = ((low + high - span) / 2.0)
        .min(high.max(1.0) - span)
        .max(low.min(0.0));
    let chart_scale = item
        .average
        .scale
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or(20.0);
    let (chart_max, chart_mid, chart_min) = if has_chart {
        (
            decimal((base + span) * chart_scale),
            decimal((base + span / 2.0) * chart_scale),
            decimal(base * chart_scale),
        )
    } else {
        (
            SharedString::default(),
            SharedString::default(),
            SharedString::default(),
        )
    };
    let points = chart.into_iter().enumerate().map(|(i, fraction)| Point {
        x: 8.0 + 84.0 * i as f32 / count as f32,
        y: 100.0 - 100.0 * (fraction - base) / span,
        label: decimal(fraction * chart_scale),
    });
    let sim_enabled = item
        .grades
        .iter()
        .any(|grade| weighted_mark(grade, chart_scale).is_some());
    let (sim_subject, sim_overall) = if sim_enabled {
        simulate_grades(item, period_grades, sim_score, sim_out_of, sim_weight)
    } else {
        (SharedString::default(), SharedString::default())
    };
    Detail {
        subtitle: t("tab-grades"),
        summary: joined([
            item.average
                .student
                .map_or_else(SharedString::default, |score| {
                    average_mark(score, item.average.scale)
                }),
            class_mark(item.average.class, item.average.scale),
            statistic("mark-minimum", item.average.min),
            statistic("mark-maximum", item.average.max),
        ]),
        points: list(points),
        chart_max,
        chart_mid,
        chart_min,
        sim_enabled,
        sim_open,
        sim_score: sim_score.into(),
        sim_out_of: sim_out_of.into(),
        sim_weight: sim_weight.into(),
        sim_subject,
        sim_overall,
        // No icon on a grade: the page names the subject above.
        rows: list(grades.into_iter().map(|grade| Entry {
            id: assessment_id(&period_grades.period_id, item, grade).into(),
            meta: joined([
                grade.comment.as_str().into(),
                statistic("grade-weight", grade.coefficient),
            ]),
            value: grade_mark(grade),
            title: assessment_title(grade),
            subtitle: joined([
                grade.date.map_or_else(SharedString::default, date),
                class_mark(grade.class_average, grade.out_of),
            ]),
            ..Default::default()
        })),
        ..detail(DetailKind::Grade, "grades", &item.subject.name)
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
        rows: list(items.iter().map(|item| {
            Entry {
                tag: item
                    .level
                    .map_or_else(SharedString::default, |level| t(LEVELS[level.index()])),
                meta: item.description.as_str().into(),
                ..entry("", "skills", &item.title, date(item.date))
            }
        })),
        ..detail(DetailKind::Skill, "skills", &first.subject.name)
    })
}

fn attendance_summary(data: &Attendance) -> SharedString {
    args(
        "attendance-count",
        &[
            ("absences", &count("absence-count", data.absences.len())),
            ("delays", &count("delay-count", data.delays.len())),
            (
                "punishments",
                &count("punishment-count", data.punishments.len()),
            ),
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
            let hours = args(
                "lesson-time-range",
                &[
                    ("start", &time(item.starts.time())),
                    ("end", &time(item.ends.time())),
                ],
            );
            (
                date,
                Entry {
                    tag: justified(item.justified),
                    critical: !item.justified,
                    ..entry(&item.id, "attendance", label.clone(), &item.reason)
                },
                Detail {
                    subtitle: justified(item.justified),
                    summary: full_date(date),
                    body: format!("{hours}\n{}", item.reason).into(),
                    ..detail(DetailKind::Attendance, "attendance", label)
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
                    critical: !item.justified,
                    ..entry(&item.id, "attendance", label.clone(), &item.reason)
                },
                Detail {
                    subtitle: justified(item.justified),
                    summary: full_date(date),
                    body: format!("{}\n{}", count("minutes", item.minutes), item.reason).into(),
                    ..detail(DetailKind::Attendance, "attendance", label)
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
                    ..detail(DetailKind::Attendance, "alert", &item.name)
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

pub fn discussion_detail(item: &Discussion, can_reply: bool, show_files: bool) -> Detail {
    let rows = item.messages.iter().flat_map(|message| {
        let sent = message.sent_at.map_or_else(
            || message.date_label.clone(),
            |sent| format!("{} · {}", date(sent.date()), time(sent.time())),
        );
        std::iter::once(Entry {
            title: message.author.as_str().into(),
            subtitle: message.body.as_str().into(),
            meta: sent.into(),
            bubble: true,
            outgoing: message.outgoing,
            ..Default::default()
        })
        .chain(
            message
                .attachments
                .iter()
                .filter(move |_| show_files)
                .map(file_row),
        )
    });
    Detail {
        subtitle: t("tab-messages"),
        summary: item.correspondent.as_str().into(),
        rows: list(rows),
        action: if item.closed || !can_reply {
            SharedString::default()
        } else {
            t("reply")
        },
        ..detail(DetailKind::Thread, "message", &item.subject)
    }
}

pub fn forum_detail(item: &Discussion, show_files: bool) -> Detail {
    let mut detail = discussion_detail(item, false, show_files);
    detail.subtitle = t("tab-pedagogical-forums");
    detail
}

pub fn article(item: &Information, can_vote: bool, pending: bool) -> Detail {
    let mut rows = Vec::new();
    if let Some(survey) = &item.survey {
        rows.push(Entry {
            group: t("survey"),
            title: survey.question.as_str().into(),
            subtitle: if pending {
                t("write-pending")
            } else if can_vote {
                t("survey-hint")
            } else {
                SharedString::default()
            },
            ..glyph("poll")
        });
        rows.extend(survey.options.iter().enumerate().map(|(i, option)| Entry {
            tag: if survey.response == Some(i) {
                t("selected")
            } else {
                SharedString::default()
            },
            ..entry(
                &if can_vote && !pending {
                    format!("vote-{i}")
                } else {
                    String::new()
                },
                "poll",
                option,
                "",
            )
        }));
    }
    Detail {
        subtitle: t(&item.category_key),
        summary: format!("{} · {}", item.author, date(item.published)).into(),
        lead: item.summary.as_str().into(),
        body: item.paragraphs.join("\n\n").into(),
        attachments: files(&item.attachments),
        rows: list(rows),
        ..detail(DetailKind::Article, "news", &item.title)
    }
}

fn period_label(item: &Period) -> SharedString {
    item.label
        .as_deref()
        .map_or_else(|| t(&item.name_key), SharedString::from)
}

pub fn report_detail(item: &Report, period: Option<&Period>, files_allowed: bool) -> Detail {
    Detail {
        subtitle: t("tab-reports"),
        summary: item.published_on.map_or_else(
            || t("published"),
            |day| args("published-on", &[("date", &date(day))]),
        ),
        body: item.comment.as_str().into(),
        // No icon on a subject of a report: the group above names it.
        rows: list(item.subjects.iter().map(|subject| {
            Entry {
                group: subject.subject.name.as_str().into(),
                meta: subject.comment.as_str().into(),
                value: subject
                    .average
                    .student
                    .map_or_else(SharedString::default, |score| {
                        average_mark(score, subject.average.scale)
                    }),
                title: subject.teacher.as_str().into(),
                subtitle: joined([
                    class_mark(subject.average.class, subject.average.scale),
                    subject
                        .absent_hours
                        .map_or_else(SharedString::default, |hours| count("absent-hours", hours)),
                ]),
                ..Default::default()
            }
        })),
        action: if files_allowed && item.document.is_some() {
            t("download-report")
        } else {
            SharedString::default()
        },
        ..detail(
            DetailKind::Report,
            "report",
            period.map_or_else(|| t("tab-reports"), period_label),
        )
    }
}

fn group_dates<K: PartialEq>(
    items: impl IntoIterator<Item = (K, SharedString, Entry)>,
) -> Vec<Entry> {
    let mut previous = None;
    items
        .into_iter()
        .map(|(key, label, mut entry)| {
            if previous.as_ref() != Some(&key) {
                entry.group = label;
                previous = Some(key);
            }
            entry
        })
        .collect()
}

/// Projects assignments in chronological due-date order, merging same-day and
/// overdue headings so no date group repeats.
pub(super) fn homework_rows(
    items: &[Homework],
    filter: usize,
    today: NaiveDate,
    pending: &std::collections::HashMap<String, bool>,
) -> Vec<Entry> {
    let mut filtered: Vec<_> = items
        .iter()
        .filter(|item| match filter {
            1 => !item.done,
            2 => item.done,
            _ => true,
        })
        .collect();
    filtered.sort_by_key(|item| item.due);
    group_dates(filtered.into_iter().map(|item| {
        let key = (item.due >= today).then_some(item.due);
        (
            key,
            due(item, today),
            homework_row(item, today, pending.get(&item.id).copied()),
        )
    }))
}

fn group(item: Entry, group: &str) -> Entry {
    Entry {
        group: t(group),
        ..item
    }
}

/// Keeps the rows whose own text matches. A heading sits on the first row of
/// its group, so it moves to the first match of that group.
pub(super) fn filter_entries(rows: Vec<Entry>, query: &str) -> Vec<Entry> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return rows;
    }
    let mut heading = SharedString::default();
    rows.into_iter()
        .filter_map(|mut row| {
            if !row.group.is_empty() {
                heading = std::mem::take(&mut row.group);
            }
            let matches = [
                row.title.as_str(),
                row.subtitle.as_str(),
                row.meta.as_str(),
                row.value.as_str(),
            ]
            .into_iter()
            .any(|value| value.to_lowercase().contains(&query));
            matches.then(|| {
                row.group = std::mem::take(&mut heading);
                row
            })
        })
        .collect()
}

pub fn page(ui: &App, state: &State, data: &SchoolData) {
    let scene = ui.global::<PageData>();
    let dest = canonical_destination(state.destination.as_str());
    scene.set_eyebrow(
        t(match dest {
            "homework" | "grades" | "skills" | "reports" | "lesson-log" | "contents-resources" => {
                "learning"
            }
            "messages" | "news" | "pedagogical-forums" => "communication",
            "attendance" | "menus" | "teachers" | "agenda" | "documents" | "digital-textbooks" => {
                "school-life"
            }
            _ => "my-account",
        })
        .to_uppercase()
        .into(),
    );
    scene.set_description(if matches!(dest, "settings" | "identity") {
        t(&format!("intro-{dest}"))
    } else {
        SharedString::default()
    });
    scene.set_week_range(
        if matches!(dest, "agenda" | "lesson-log" | "contents-resources") {
            let (first, last) = state.week_range(state.week);
            args(
                "week-range",
                &[("first", &date(first)), ("last", &date(last))],
            )
        } else {
            SharedString::default()
        },
    );
    scene.set_filter(state.filter as i32);
    let selected_tab = state.period_tab();
    let selected_period = selected_tab.and_then(|tab| state.period(tab));
    let period_options = selected_tab.map_or(&[] as &[Period], |tab| state.period_options(tab));
    scene.set_period(
        selected_period
            .and_then(|p| period_options.iter().position(|row| row.id == p.id))
            .map_or(-1, |index| index as i32),
    );
    scene.set_day(state.menu_day as i32);
    scene.set_summary(SharedString::default());
    scene.set_summary_meta(SharedString::default());
    scene.set_summary_tag(SharedString::default());
    scene.set_summary_value(SharedString::default());
    scene.set_progress(-1.0);
    scene.set_days(ModelRc::default());
    scene.set_levels(ModelRc::default());
    scene.set_periods(list(period_options.iter().map(|period| Choice {
        key: period.id.as_str().into(),
        label: period_label(period),
        ..Default::default()
    })));
    let filters: &[&str] = match dest {
        "homework" => &["all", "to-do", "done"],
        "grades" => &["by-subject", "recent-grades"],
        "attendance" => &["all", "absences", "delays", "punishments"],
        "messages" => &["all", "unread", "read"],
        "news" => &[
            "all",
            "category-school",
            "category-administration",
            "category-culture",
        ],
        _ => &[],
    };
    let filter_counts: Option<Vec<usize>> = match dest {
        "homework" => {
            let total = data.homework.len();
            let todo = data.homework.iter().filter(|item| !item.done).count();
            Some(vec![total, todo, total - todo])
        }
        "attendance" => {
            let a = data.attendance.absences.len();
            let d = data.attendance.delays.len();
            let p = data.attendance.punishments.len();
            Some(vec![a + d + p, a, d, p])
        }
        "messages" => {
            let total = data.discussions.len();
            let unread_threads = data.discussions.iter().filter(|t| t.unread > 0).count();
            Some(vec![total, unread_threads, total - unread_threads])
        }
        "news" => {
            let total = data.information.len();
            let school = data
                .information
                .iter()
                .filter(|i| i.category_key == "category-school")
                .count();
            let admin = data
                .information
                .iter()
                .filter(|i| i.category_key == "category-administration")
                .count();
            let culture = data
                .information
                .iter()
                .filter(|i| i.category_key == "category-culture")
                .count();
            Some(vec![total, school, admin, culture])
        }
        _ => None,
    };
    if let Some(counts) = filter_counts {
        scene.set_filters(list(filters.iter().zip(counts).map(|(key, n)| Choice {
            label: args(
                "filter-with-count",
                &[("label", &t(key)), ("count", &n.to_string())],
            ),
            ..Default::default()
        })));
    } else {
        scene.set_filters(list(filters.iter().map(|key| Choice {
            label: t(key),
            ..Default::default()
        })));
    }
    let period = selected_period.map_or("", |period| &period.id);
    let rows = match dest {
        "homework" => {
            let total = data.homework.len();
            let due_count = data.homework.iter().filter(|item| !item.done).count();
            let done_count = total - due_count;
            scene.set_summary(count("homework-count", due_count));
            scene.set_summary_meta(count("completed-count", done_count));
            if total > 0 {
                scene.set_progress(done_count as f32 / total as f32);
            }
            let query = state.query.trim().to_lowercase();
            if query.is_empty() {
                homework_rows(
                    &data.homework,
                    state.filter,
                    state.today(),
                    &state.optimistic_homework,
                )
            } else {
                let matching: Vec<_> = data
                    .homework
                    .iter()
                    .filter(|item| {
                        item.subject.name.to_lowercase().contains(&query)
                            || item.title.to_lowercase().contains(&query)
                            || item.description.to_lowercase().contains(&query)
                    })
                    .cloned()
                    .collect();
                homework_rows(
                    &matching,
                    state.filter,
                    state.today(),
                    &state.optimistic_homework,
                )
            }
        }
        "grades" => data
            .grades
            .iter()
            .find(|item| item.period_id == period)
            .map_or_else(Vec::new, |grades| {
                scene.set_summary(t("overall-average"));
                scene.set_summary_value(
                    grades
                        .average
                        .student
                        .map_or_else(SharedString::default, |score| {
                            average_mark(score, grades.average.scale)
                        }),
                );
                scene.set_summary_meta(class_mark(grades.average.class, grades.average.scale));
                scene.set_summary_tag(
                    grades
                        .average
                        .change
                        .map_or_else(|| vs_class(&grades.average), delta),
                );
                if state.filter == 1 {
                    let mut all_grades: Vec<_> = grades
                        .subjects
                        .iter()
                        .flat_map(|subject| {
                            subject.grades.iter().map(move |grade| (subject, grade))
                        })
                        .collect();
                    all_grades.sort_by_key(|(_, grade)| std::cmp::Reverse(grade.date));
                    group_dates(all_grades.into_iter().map(|(subject, grade)| {
                        let key = grade.date;
                        let label = grade.date.map_or_else(SharedString::default, full_date);
                        (
                            key,
                            label,
                            Entry {
                                value: grade_mark(grade),
                                accent_only: true,
                                meta: joined([
                                    class_mark(grade.class_average, grade.out_of),
                                    statistic("grade-weight", grade.coefficient),
                                ]),
                                tint: theme::subject_tint(subject.subject.color),
                                ..entry(
                                    &assessment_id(period, subject, grade),
                                    "grades",
                                    if grade.title.trim().is_empty() {
                                        &subject.subject.name
                                    } else {
                                        &grade.title
                                    },
                                    if grade.title.trim().is_empty() {
                                        ""
                                    } else {
                                        &subject.subject.name
                                    },
                                )
                            },
                        )
                    }))
                } else {
                    grades
                        .subjects
                        .iter()
                        .map(|item| Entry {
                            value: item
                                .average
                                .student
                                .map_or_else(SharedString::default, average_number),
                            tag: item
                                .average
                                .change
                                .map_or_else(|| vs_class(&item.average), delta),
                            accent_only: true,
                            tint: theme::subject_tint(item.subject.color),
                            ..entry(
                                &format!("{period}/{}", item.subject.id),
                                "grades",
                                &item.subject.name,
                                joined([
                                    class_mark(item.average.class, item.average.scale),
                                    if !item.grades.is_empty() {
                                        count("grade-count", item.grades.len())
                                    } else {
                                        SharedString::default()
                                    },
                                ]),
                            )
                        })
                        .collect()
                }
            }),
        "skills" => {
            let mut distribution = [0; 4];
            let mut groups: Vec<(&Subject, usize, [i32; 4])> = Vec::new();
            let mut indices = std::collections::HashMap::new();
            for evaluation in data
                .evaluations
                .iter()
                .filter(|item| item.period_id == period)
            {
                let index = *indices.entry(&evaluation.subject.id).or_insert_with(|| {
                    groups.push((&evaluation.subject, 0, [0; 4]));
                    groups.len() - 1
                });
                groups[index].1 += 1;
                if let Some(level) = evaluation.level {
                    distribution[level.index()] += 1;
                    groups[index].2[level.index()] += 1;
                }
            }
            if distribution.iter().any(|count| *count > 0) {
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
            }
            groups
                .into_iter()
                .map(|(subject, total, counts)| Entry {
                    value: total.to_string().into(),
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
                    ..entry(
                        &format!("{period}/{}", subject.id),
                        "skills",
                        &subject.name,
                        "",
                    )
                })
                .collect()
        }
        "reports" => data
            .reports
            .iter()
            .find(|item| item.period_id == period)
            .map_or_else(Vec::new, |item| {
                scene.set_summary(t(if item.published {
                    "published"
                } else {
                    "unpublished"
                }));
                if item.published {
                    if let Some(day) = item.published_on {
                        scene.set_summary_meta(args("published-on", &[("date", &date(day))]));
                    }
                    let mut rows =
                        vec![entry(period, "report", t("view-report"), t("tab-reports"))];
                    rows.extend(item.subjects.iter().map(|subject| {
                        Entry {
                            value: subject
                                .average
                                .student
                                .map_or_else(SharedString::default, average_number),
                            meta: subject.comment.as_str().into(),
                            ..entry(
                                period,
                                "report",
                                &subject.subject.name,
                                joined([
                                    class_mark(subject.average.class, subject.average.scale),
                                    subject
                                        .absent_hours
                                        .map_or_else(SharedString::default, |hours| {
                                            count("absent-hours", hours)
                                        }),
                                ]),
                            )
                        }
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
            let unjustified = data
                .attendance
                .absences
                .iter()
                .filter(|item| !item.justified)
                .count()
                + data
                    .attendance
                    .delays
                    .iter()
                    .filter(|item| !item.justified)
                    .count();
            if unjustified > 0 {
                scene.set_summary_tag(count("unjustified-count", unjustified));
            }
            group_dates(
                attendance_entries(&data.attendance, state.filter)
                    .into_iter()
                    .map(|(day, item, _)| (day, full_date(day), item)),
            )
        }
        "messages" => {
            let query = state.query.to_lowercase();
            data.discussions
                .iter()
                .filter(|thread| {
                    (state.filter == 0 || (thread.unread > 0) == (state.filter == 1))
                        && (query.is_empty()
                            || state
                                .discussion_search
                                .get(&thread.id)
                                .is_some_and(|index| index.searchable.contains(&query)))
                })
                .map(|thread| {
                    let recent = thread.messages.last();
                    Entry {
                        meta: state.discussion_search.get(&thread.id).map_or_else(
                            || {
                                recent.map_or_else(SharedString::default, |item| {
                                    item.body.lines().next().unwrap_or_default().into()
                                })
                            },
                            |index| index.preview.as_str().into(),
                        ),
                        tag: if thread.unread > 0 {
                            thread.unread.to_string().into()
                        } else {
                            SharedString::default()
                        },
                        highlighted: thread.unread > 0,
                        ..entry(
                            &thread.id,
                            "message",
                            &thread.subject,
                            if let Some(sent) = recent.and_then(|message| message.sent_at) {
                                format!("{} · {}", thread.correspondent, date(sent.date()))
                            } else {
                                thread.correspondent.clone()
                            },
                        )
                    }
                })
                .collect()
        }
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
                highlighted: !item.read,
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
            scene.set_days(list(
                data.menus.iter().map(|item| day(item.date, state.today())),
            ));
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
                    .filter(|(_, name)| !name.is_empty())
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
                    tag: if teacher.can_message && state.can_write(WriteKind::Send) {
                        t("write-message")
                    } else {
                        SharedString::default()
                    },
                    ..entry(
                        if teacher.can_message && state.can_write(WriteKind::Send) {
                            &teacher.id
                        } else {
                            ""
                        },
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
        "agenda" => {
            let mut events = data.agenda.iter().collect::<Vec<_>>();
            events.sort_by_key(|event| event.starts);
            group_dates(events.into_iter().map(|event| {
                let day = event.starts.date();
                (
                    day,
                    full_date(day),
                    entry(
                        &event.id,
                        "calendar",
                        &event.title,
                        joined([time(event.starts.time()), event.location.as_str().into()]),
                    ),
                )
            }))
        }
        "lesson-log" => {
            let query = state.query.trim().to_lowercase();
            let mut lessons = data
                .lesson_log
                .iter()
                .filter(|item| {
                    query.is_empty()
                        || item.subject.to_lowercase().contains(&query)
                        || item.title.to_lowercase().contains(&query)
                        || item.body.to_lowercase().contains(&query)
                })
                .collect::<Vec<_>>();
            lessons.sort_by_key(|item| item.date);
            group_dates(lessons.into_iter().map(|item| {
                (
                    item.date,
                    full_date(item.date),
                    entry(
                        &item.id,
                        if item.forum { "message" } else { "checklist" },
                        lesson_log_title(item),
                        &item.subject,
                    ),
                )
            }))
        }
        "contents-resources" => {
            let query = state.query.trim().to_lowercase();
            let mut lessons = data
                .contents_resources
                .iter()
                .filter(|item| {
                    query.is_empty()
                        || item.subject.to_lowercase().contains(&query)
                        || item.title.to_lowercase().contains(&query)
                        || item.body.to_lowercase().contains(&query)
                })
                .collect::<Vec<_>>();
            lessons.sort_by_key(|item| item.date);
            group_dates(lessons.into_iter().map(|item| {
                (
                    item.date,
                    full_date(item.date),
                    entry(
                        &item.id,
                        if item.forum { "message" } else { "checklist" },
                        lesson_log_title(item),
                        &item.subject,
                    ),
                )
            }))
        }
        "documents" => {
            let query = state.query.trim().to_lowercase();
            data.documents
                .iter()
                .filter(|item| {
                    query.is_empty()
                        || item.title.to_lowercase().contains(&query)
                        || item.body.to_lowercase().contains(&query)
                        || item
                            .attachments
                            .iter()
                            .chain([&item.attachment])
                            .any(|file| file.name.to_lowercase().contains(&query))
                })
                .map(|item| Entry {
                    tag: if item.unread {
                        t("unread")
                    } else {
                        SharedString::default()
                    },
                    highlighted: item.unread,
                    ..entry(
                        &item.id,
                        "file",
                        &item.title,
                        item.published
                            .map_or_else(SharedString::default, date_with_year),
                    )
                })
                .collect()
        }
        "digital-textbooks" => {
            let query = state.query.trim().to_lowercase();
            data.digital_textbooks
                .iter()
                .filter(|item| {
                    query.is_empty()
                        || item.title.to_lowercase().contains(&query)
                        || item.body.to_lowercase().contains(&query)
                })
                .map(|item| {
                    entry(
                        &item.id,
                        "file",
                        &item.title,
                        item.body.lines().next().unwrap_or_default(),
                    )
                })
                .collect()
        }
        "pedagogical-forums" => {
            let query = state.query.trim().to_lowercase();
            data.pedagogical_forums
                .iter()
                .filter(|item| {
                    query.is_empty()
                        || item.title.to_lowercase().contains(&query)
                        || item.body.to_lowercase().contains(&query)
                })
                .map(|item| Entry {
                    tag: if item.unread {
                        t("unread")
                    } else {
                        SharedString::default()
                    },
                    highlighted: item.unread,
                    ..entry(
                        &item.id,
                        "message",
                        &item.title,
                        item.published
                            .map_or_else(SharedString::default, date_with_year),
                    )
                })
                .collect()
        }
        "identity" => state
            .identity()
            .map_or_else(Vec::new, |(account, student)| {
                scene.set_summary(student.name.as_str().into());
                scene.set_summary_meta(
                    format!("{} · {}", account.establishment, student.class_name).into(),
                );
                let email = if student.email.is_empty() {
                    &data.identity.email
                } else {
                    &student.email
                };
                let address = if student.address.is_empty() {
                    &data.identity.address
                } else {
                    &student.address
                };
                let mut rows = Vec::new();
                if let Some(birthday) = student.birthday {
                    rows.push(group(
                        entry("", "person", t("birthday"), date_with_year(birthday)),
                        "identity-card",
                    ));
                }
                if !email.is_empty() {
                    rows.push(Entry {
                        tag: t("copy"),
                        ..entry(&format!("copy-text:{email}"), "message", t("email"), email)
                    });
                }
                if !address.is_empty() {
                    rows.push(Entry {
                        tag: t("copy"),
                        ..entry(
                            &format!("copy-text:{address}"),
                            "pin",
                            t("postal-address"),
                            address.replace('\n', " · "),
                        )
                    });
                }
                if !student.ical_url.is_empty() {
                    rows.push(group(
                        Entry {
                            tag: t("copy"),
                            ..entry("copy", "calendar", t("ical"), &student.ical_url)
                        },
                        "calendar",
                    ));
                }
                rows
            }),
        "settings" => settings(state),
        _ => vec![],
    };
    // These pages searched their records above, on more text than a row shows.
    let rows = if matches!(
        dest,
        "homework"
            | "messages"
            | "lesson-log"
            | "contents-resources"
            | "documents"
            | "digital-textbooks"
            | "pedagogical-forums"
    ) {
        rows
    } else {
        filter_entries(rows, &state.query)
    };
    scene.set_empty_description(t(if dest == "reports" {
        "unpublished-description"
    } else if state.filter != 0 || !state.query.is_empty() {
        "empty-description"
    } else {
        match dest {
            "homework" => "empty-homework",
            "grades" => "empty-grades",
            "skills" => "empty-skills",
            "attendance" => "empty-attendance",
            "messages" => "empty-messages",
            "news" => "empty-news",
            "menus" => "empty-menus",
            "teachers" => "empty-teachers",
            "agenda" => "empty-agenda",
            "lesson-log" => "empty-lesson-log",
            "contents-resources" => "empty-contents-resources",
            "documents" => "empty-documents",
            "digital-textbooks" => "empty-digital-textbooks",
            "pedagogical-forums" => "empty-pedagogical-forums",
            _ => "empty-records",
        }
    }));
    // An empty page keeps the symbol of its destination, as the navigation shows it.
    scene.set_empty_icon(icon(
        DESTINATIONS
            .iter()
            .find(|(id, _)| *id == dest)
            .map_or("", |(_, glyph)| *glyph),
    ));
    scene.set_can_reset(state.filter != 0 || !state.query.is_empty());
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
            t(state.appearance.seed.map_or_else(
                || wallpaper_label(state),
                |index| ["seed-blue", "seed-green", "seed-purple", "seed-terracotta"][index],
            )),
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
            "notification-categories",
            "bell",
            t("notification-categories"),
            "",
        ),
        entry(
            "navigation",
            "settings",
            t("navigation"),
            t("navigation-description"),
        ),
        entry(
            "sync-interval",
            "refresh",
            t("sync-interval"),
            count("sync-minutes", state.sync_minutes.unwrap_or(60) as i64),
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

fn wallpaper_label(state: &State) -> &'static str {
    if state.services.accent_color_argb().is_some() {
        "wallpaper"
    } else {
        "wallpaper-unavailable"
    }
}

pub fn accounts(state: &State, manage: bool) -> Detail {
    let mut rows = Vec::new();
    rows.extend(state.roster.iter().map(|account| Entry {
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
    if let Some(account) = state.account_info() {
        if account.parent || state.scope.is_none() {
            rows.extend(account.children.iter().enumerate().map(|(i, child)| Entry {
                group: if i == 0 {
                    t("children")
                } else {
                    SharedString::default()
                },
                tag: if child.id == state.child {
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
        if manage && state.mode == Mode::Production {
            rows.push(entry(
                "remove-account",
                "bin",
                t("remove-account"),
                &account.name,
            ));
        }
        if manage && state.mode != Mode::Production {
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
        summary: if state.scope.is_none() && state.account_info().is_some() {
            t("select-child")
        } else {
            SharedString::default()
        },
        action: if state.provider.can_connect() {
            t("add-account")
        } else {
            SharedString::default()
        },
        ..detail(
            DetailKind::Account,
            "people",
            t(if manage { "accounts" } else { "switch-account" }),
        )
    }
}

pub fn settings_detail(state: &State, key: &str) -> Option<Detail> {
    if key == "navigation" {
        let rows = HIDEABLE_DESTINATIONS
            .iter()
            .filter(|id| {
                state.identity().is_some_and(|(_, student)| {
                    student.access.tabs.contains(canonical_destination(id))
                })
            })
            .map(|id| Entry {
                toggle: true,
                checked: !state.hidden_destinations.contains(*id),
                tag: t(if state.hidden_destinations.contains(*id) {
                    "disabled"
                } else {
                    "enabled"
                }),
                ..entry(
                    &format!("navigation/{id}"),
                    DESTINATIONS
                        .iter()
                        .find(|(destination, _)| destination == id)
                        .map_or("settings", |(_, icon_name)| *icon_name),
                    title(id),
                    "",
                )
            });
        return Some(Detail {
            rows: list(rows),
            ..detail(DetailKind::Picker, "settings", t("navigation"))
        });
    }
    let options: &[&str] = match key {
        "theme" => &["system", "light", "dark"],
        "seed" => &[
            "wallpaper",
            "seed-blue",
            "seed-green",
            "seed-purple",
            "seed-terracotta",
        ],
        "language" => &["fr", "it", "en", "es"],
        "sync-interval" => &["15", "30", "60", "180", "1440"],
        "notification-categories" => {
            return Some(Detail {
                rows: list(NOTIFICATION_CATEGORIES.iter().map(|(id, key)| {
                    let active = state
                        .notifications
                        .as_ref()
                        .is_none_or(|rows| rows.contains(*id));
                    Entry {
                        tag: t(if active { "enabled" } else { "disabled" }),
                        ..entry(&format!("notification/{id}"), "bell", t(key), "")
                    }
                })),
                ..detail(DetailKind::Picker, "bell", t("notification-categories"))
            });
        }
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
                ..detail(DetailKind::About, "info", t("app-name"))
            });
        }
        _ => return None,
    };
    let label = match key {
        "seed" => "colour",
        _ => key,
    };
    Some(Detail {
        rows: list(options.iter().enumerate().map(|(i, option)| {
            let active = match key {
                "theme" => state.appearance.mode == i,
                "seed" => state.appearance.seed.map_or(0, |i| i + 1) == i,
                "language" => pronote_i18n::locale().id == *option,
                "sync-interval" => state.sync_minutes.unwrap_or(60).to_string() == *option,
                _ => false,
            };
            let text = match key {
                "language" => pronote_i18n::LOCALES[i].name.into(),
                "sync-interval" => count(
                    "sync-minutes",
                    option.parse::<u64>().expect("interval in minutes"),
                ),
                "seed" if *option == "wallpaper" => t(wallpaper_label(state)),
                _ => t(option),
            };
            Entry {
                checked: active,
                tag: if active {
                    t("selected")
                } else {
                    SharedString::default()
                },
                ..entry(&format!("{key}/{option}"), "settings", text, "")
            }
        })),
        ..detail(DetailKind::Picker, "settings", t(label))
    })
}

pub fn document(data: &SchoolData, url: &str) -> Option<Detail> {
    let course_documents = data.timetable.lessons.iter().flat_map(|item| {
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
    let lesson_log_documents = data.lesson_log.iter().flat_map(|item| {
        item.attachments
            .iter()
            .map(move |file| (file, item.body.as_str()))
    });
    let published_documents = data
        .documents
        .iter()
        .map(|item| (&item.attachment, item.body.as_str()));
    let (file, body) = course_documents
        .chain(homework_documents)
        .chain(news_documents)
        .chain(thread_documents)
        .chain(lesson_log_documents)
        .chain(published_documents)
        .find(|(file, _)| file.url == url)?;
    Some(Detail {
        subtitle: t("mock-document"),
        body: body.into(),
        ..detail(DetailKind::Document, "file", &file.name)
    })
}
