//! School records consumed by the UI. Dates are local to the establishment.

use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

/// A student or parent account and the children it can display.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClientInfo {
    pub id: String,
    pub name: String,
    pub establishment: String,
    pub login: Option<String>,
    pub parent: bool,
    pub children: Vec<Student>,
}

/// Identity and calendar feed for a student.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Student {
    pub id: String,
    pub name: String,
    pub class_name: String,
    pub birthday: NaiveDate,
    pub email: String,
    pub address: String,
    pub ical_url: String,
}

/// A taught subject and its timetable colour.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Subject {
    pub id: String,
    pub name: String,
    pub short_name: String,
    pub color: u32,
}

/// A file or link provided by the establishment.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Attachment {
    pub name: String,
    pub url: String,
}

/// A timetable entry and its lesson content.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Lesson {
    pub id: String,
    pub subject: Subject,
    pub starts: NaiveDateTime,
    pub ends: NaiveDateTime,
    pub teacher: String,
    pub room: String,
    pub group: String,
    pub status: LessonStatus,
    pub content: String,
    pub attachments: Vec<Attachment>,
}

/// The timetable state reported by the establishment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LessonStatus {
    Scheduled,
    Cancelled,
    Modified,
}

/// Assigned work and the student's completion state.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Homework {
    pub id: String,
    pub subject: Subject,
    pub due: NaiveDate,
    pub title: String,
    pub description: String,
    pub done: bool,
    pub attachments: Vec<Attachment>,
}

/// A term or other grading interval.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Period {
    pub id: String,
    pub starts: NaiveDate,
    pub ends: NaiveDate,
    pub name_key: String,
}

/// An average and its class statistics, normalised to a scale of 20.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Average {
    pub student: f32,
    pub class: f32,
    pub min: f32,
    pub max: f32,
    pub change: f32,
}

/// An individual mark on its original scale.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Grade {
    pub id: String,
    pub date: NaiveDate,
    pub title: String,
    pub score: f32,
    pub out_of: f32,
    pub class_average: f32,
    pub min: f32,
    pub max: f32,
    pub coefficient: f32,
    pub comment: String,
}

/// Marks and average for one subject in one term.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SubjectGrades {
    pub subject: Subject,
    pub average: Average,
    pub coefficient: f32,
    pub grades: Vec<Grade>,
}

/// All marks for a term.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Grades {
    pub period_id: String,
    pub average: Average,
    pub subjects: Vec<SubjectGrades>,
}

/// A school evaluation and the level achieved.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Evaluation {
    pub id: String,
    pub period_id: String,
    pub subject: Subject,
    pub title: String,
    pub date: NaiveDate,
    pub teacher: String,
    pub description: String,
    pub level: Level,
}

/// The four skill levels shown to students and parents.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Level {
    Insufficient,
    Developing,
    Satisfactory,
    Advanced,
}

impl Level {
    /// Returns the index into the UI's level scale.
    pub fn index(self) -> usize {
        self as usize
    }
}

/// A teacher's report entry for one subject.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReportSubject {
    pub subject: Subject,
    pub teacher: String,
    pub average: Average,
    pub absent_hours: u32,
    pub comment: String,
}

/// Publication state and grades for a school report.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub period_id: String,
    pub published: Option<NaiveDate>,
    pub subjects: Vec<ReportSubject>,
    pub comment: String,
    pub document: Option<Attachment>,
}

/// An absence reported by school staff.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Absence {
    pub id: String,
    pub starts: NaiveDateTime,
    pub ends: NaiveDateTime,
    pub reason: String,
    pub justified: bool,
}

/// A late arrival recorded by the school.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Delay {
    pub id: String,
    pub at: NaiveDateTime,
    pub minutes: u32,
    pub reason: String,
    pub justified: bool,
}

/// An assigned detention or other disciplinary action.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Punishment {
    pub id: String,
    pub at: NaiveDateTime,
    pub name: String,
    pub reason: String,
    pub given_by: String,
    pub duration_minutes: u32,
    pub assignment: String,
}

/// School attendance and discipline records.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Attendance {
    pub absences: Vec<Absence>,
    pub delays: Vec<Delay>,
    pub punishments: Vec<Punishment>,
}

/// A message within a discussion.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub author: String,
    pub sent_at: NaiveDateTime,
    pub body: String,
    pub outgoing: bool,
    pub attachments: Vec<Attachment>,
}

/// A discussion listed in the student's inbox.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Discussion {
    pub id: String,
    pub subject: String,
    pub correspondent: String,
    pub unread: u32,
    pub closed: bool,
    pub messages: Vec<Message>,
}

/// A school announcement with an optional survey.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Information {
    pub id: String,
    pub title: String,
    pub author: String,
    pub published: NaiveDate,
    pub category_key: String,
    pub read: bool,
    pub summary: String,
    pub paragraphs: Vec<String>,
    pub attachments: Vec<Attachment>,
    pub survey: Option<Survey>,
}

/// A single-choice survey.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Survey {
    pub question: String,
    pub options: Vec<String>,
    pub response: Option<usize>,
}

/// Lunch dishes organised by course.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Menu {
    pub date: NaiveDate,
    pub starter: String,
    pub main: String,
    pub side: String,
    pub dessert: String,
    pub vegetarian: bool,
}

/// A teacher, the subjects taught and the ability to receive messages.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TeachingStaff {
    pub id: String,
    pub name: String,
    pub subjects: Vec<Subject>,
    pub can_message: bool,
    pub head_teacher: bool,
}

/// An establishment returned by account setup search.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Establishment {
    pub name: String,
    pub town: String,
    pub distance_km: f32,
    pub url: String,
}

/// Account setup credentials held for the duration of a connection attempt.
#[derive(Clone, Debug)]
pub struct Credentials {
    pub address: String,
    pub username: String,
    pub password: String,
    pub parent: bool,
    pub remember: bool,
}

/// All school data displayed by the application.
#[derive(Debug, Serialize)]
pub struct SchoolData {
    pub accounts: Vec<ClientInfo>,
    pub timetable: Vec<Lesson>,
    pub homework: Vec<Homework>,
    pub periods: Vec<Period>,
    pub grades: Vec<Grades>,
    pub evaluations: Vec<Evaluation>,
    pub reports: Vec<Report>,
    pub attendance: Attendance,
    pub discussions: Vec<Discussion>,
    pub information: Vec<Information>,
    pub menus: Vec<Menu>,
    pub teachers: Vec<TeachingStaff>,
}
