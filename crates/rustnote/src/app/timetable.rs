//! School-local timetable geometry, independent of Slint and the demo.

use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, Timelike};

use super::model::{Lesson, Timetable};

pub(super) fn monday(date: NaiveDate) -> NaiveDate {
    date - Days::new(date.weekday().num_days_from_monday().into())
}

pub(super) fn week(date: NaiveDate, offset: i32) -> NaiveDate {
    monday(date) + chrono::Duration::weeks(i64::from(offset))
}

pub(super) fn lesson_end(lesson: &Lesson, timetable: &Timetable) -> Option<NaiveDateTime> {
    if let Some(end) = lesson.ends.filter(|end| *end > lesson.starts) {
        return Some(end);
    }
    let first = lesson.place?;
    let last = first.checked_add(lesson.duration_slots?.checked_sub(1)?)?;
    if timetable.slots.get(first)?.start != lesson.starts.time() {
        return None;
    }
    let end = lesson
        .starts
        .date()
        .and_time(timetable.slots.get(last)?.end);
    (end > lesson.starts).then_some(end)
}

pub(super) struct Positioned<'a> {
    pub lesson: &'a Lesson,
    pub column: usize,
    pub start: f32,
    pub duration: f32,
    pub lane: usize,
    pub lanes: usize,
}

pub(super) struct Grid<'a> {
    pub lessons: Vec<Positioned<'a>>,
    pub ticks: Vec<(NaiveTime, f32)>,
    pub now: Option<(usize, f32)>,
}

fn seconds(time: NaiveTime) -> u32 {
    time.num_seconds_from_midnight()
}

pub(super) fn grid(
    timetable: &Timetable,
    first: NaiveDate,
    last: NaiveDate,
    now: NaiveDateTime,
) -> Option<Grid<'_>> {
    let slots = &timetable.slots;
    if slots.iter().any(|slot| slot.start >= slot.end)
        || slots.windows(2).any(|pair| pair[0].end > pair[1].start)
    {
        return None;
    }
    let start = slots.first()?.start;
    let end = slots.last()?.end;
    let span = (seconds(end) - seconds(start)) as f32;
    let position = |time| (seconds(time) as f32 - seconds(start) as f32) / span;
    let days = first..=last;
    let mut lessons: Vec<_> = timetable
        .lessons
        .iter()
        .filter(|lesson| days.contains(&lesson.starts.date()))
        .collect();
    lessons.sort_by_key(|lesson| lesson.starts);

    let mut result: Vec<Positioned<'_>> = Vec::new();
    let mut lane_ends = Vec::new();
    let mut cluster_start = 0;
    for lesson in lessons {
        let finish = lesson_end(lesson, timetable)?;
        if finish.date() != lesson.starts.date()
            || lesson.starts.time() < start
            || finish.time() > end
        {
            return None;
        }
        if lane_ends.iter().all(|end| *end <= lesson.starts) {
            for placed in &mut result[cluster_start..] {
                placed.lanes = lane_ends.len();
            }
            cluster_start = result.len();
            lane_ends.clear();
        }
        let lane = lane_ends
            .iter()
            .position(|end| *end <= lesson.starts)
            .unwrap_or(lane_ends.len());
        if lane == lane_ends.len() {
            lane_ends.push(finish);
        } else {
            lane_ends[lane] = finish;
        }
        let offset = position(lesson.starts.time());
        result.push(Positioned {
            lesson,
            column: (lesson.starts.date() - first).num_days() as usize,
            start: offset,
            duration: position(finish.time()) - offset,
            lane,
            lanes: 1,
        });
    }
    for placed in &mut result[cluster_start..] {
        placed.lanes = lane_ends.len();
    }
    let now = (days.contains(&now.date()) && (start..=end).contains(&now.time())).then(|| {
        (
            (now.date() - first).num_days() as usize,
            position(now.time()),
        )
    });
    Some(Grid {
        lessons: result,
        ticks: slots
            .iter()
            .map(|slot| (slot.start, position(slot.start)))
            .collect(),
        now,
    })
}
